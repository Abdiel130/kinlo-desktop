// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Supervisor de un celular vinculado: lo busca, conecta, mantiene la sesión y reintenta con
//! espera creciente. Cada celular tiene el suyo y corren a la vez.

use std::net::SocketAddr;
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::{Instant, sleep};

use super::connection::Connection;
use super::session::{self, Control, Order, PresenceGate, SessionEnd, SessionEvent};
use super::{Internal, PhoneStatus, SearchHint};
use crate::discovery::{self, LocalNet};
use crate::identity::Fingerprint;
use crate::media::MediaUpdate;
use crate::notify::NotifUpdate;
use crate::presence::{PresenceBoard, now_window};
use crate::protocol::message::Welcome;
use crate::protocol::reason;
use crate::store::{PairedPhone, PhoneSettings, PresenceMode};
use crate::transport::{ConnectError, Transport};

/// Plazo para conectar a una dirección concreta (última conocida o respuesta al sondeo).
const DIRECT_TIMEOUT: Duration = Duration::from_millis(1500);
/// Plazo para verificar con TLS un equipo encontrado en el barrido.
const SWEEP_VERIFY_TIMEOUT: Duration = Duration::from_secs(2);
/// Cuánto se esperan respuestas al sondeo UDP.
const PROBE_WAIT: Duration = Duration::from_millis(1200);
/// Barrido como mucho cada tanto.
const SWEEP_EVERY: Duration = Duration::from_secs(180);
/// Si el celular dice que la red no está permitida, no tiene caso insistir seguido.
const NOT_ALLOWED_WAIT: Duration = Duration::from_secs(60);
/// Una sesión que duró esto se considera sana: el siguiente reintento empieza de cero.
const HEALTHY_SESSION: Duration = Duration::from_secs(60);
/// Desvincular sin sesión: un intento breve de avisarle al celular.
const REVOKE_NOTICE_BUDGET: Duration = Duration::from_secs(4);

/// Órdenes del administrador para el supervisor.
pub enum SupervisorCommand {
    /// Reintentar ya (botón «Reintentar» o tras volver a vincular).
    Retry,
    /// Desvincular: avisar al celular si se puede y terminar.
    Revoke,
    Settings(PhoneSettings),
    /// Una sesión ya abierta por el emparejamiento.
    Adopt(Box<(Connection, Welcome)>),
    /// Una orden para el celular. Sin sesión se suelta sin respuesta (= sin conexión).
    Order(Order),
    Stop,
}

/// Espera creciente con variación: 1, 2, 4, 8, 16 y 30 s como máximo.
struct Backoff {
    step: u32,
}

impl Backoff {
    const MAX: Duration = Duration::from_secs(30);

    fn next(&mut self) -> Duration {
        let base = Duration::from_secs(1u64 << self.step.min(5)).min(Self::MAX);
        self.step = self.step.saturating_add(1);
        // ±20 % para que varias PCs no reintenten al mismo tiempo.
        let mut byte = [0u8; 1];
        let jitter = match crate::pairing::fill_random(&mut byte) {
            Ok(()) => f64::from(byte[0]) / 255.0 * 0.4 - 0.2,
            Err(_) => 0.0,
        };
        base.mul_f64(1.0 + jitter)
    }

    fn reset(&mut self) {
        self.step = 0;
    }
}

/// Qué despertó una espera.
enum Wake {
    Timer,
    Network,
    Nearby,
    Command(SupervisorCommand),
}

/// Cuánto esperar antes de seguir: con plazo o hasta un aviso, y si cuenta ver al celular cerca.
enum Pause {
    Until(Option<Duration>, bool),
}

/// Lo que ocurrió con un intento o una sesión, para decidir qué sigue.
enum After {
    /// Esperar y volver a intentar.
    Pause(Pause),
    /// Detenerse hasta que llegue una orden.
    Halt(PhoneStatus),
    /// El celular ya no está vinculado: terminar.
    Gone,
}

pub struct Supervisor {
    phone: PairedPhone,
    fingerprint: Fingerprint,
    transport: Transport,
    board: PresenceBoard,
    internal: mpsc::UnboundedSender<Internal>,
    commands: mpsc::Receiver<SupervisorCommand>,
    network: watch::Receiver<u64>,
    nearby: broadcast::Receiver<String>,
    backoff: Backoff,
    last_sweep: Option<Instant>,
    attempts: u32,
}

impl Supervisor {
    pub fn new(
        phone: PairedPhone,
        fingerprint: Fingerprint,
        transport: Transport,
        board: PresenceBoard,
        internal: mpsc::UnboundedSender<Internal>,
        commands: mpsc::Receiver<SupervisorCommand>,
        network: watch::Receiver<u64>,
    ) -> Self {
        let nearby = board.subscribe();
        Self {
            phone,
            fingerprint,
            transport,
            board,
            internal,
            commands,
            network,
            nearby,
            backoff: Backoff { step: 0 },
            last_sweep: None,
            attempts: 0,
        }
    }

    fn key(&self) -> &str {
        &self.phone.fingerprint
    }

    fn status(&self, status: PhoneStatus) {
        let _ = self
            .internal
            .send(Internal::Status(self.key().to_owned(), status));
    }

    /// Bucle de vida del celular.
    pub async fn run(mut self, mut adopted: Option<(Connection, Welcome)>) {
        // Un celular que pide QR en cada sesión ni siquiera abre su puerto para esta PC: buscarlo
        // sería gastar batería de los dos.
        let mut halted =
            (adopted.is_none() && !self.phone.auto_reconnect).then_some(PhoneStatus::ScanRequired);
        loop {
            let next = if let Some((conn, welcome)) = adopted.take() {
                self.live(conn, welcome).await
            } else if let Some(status) = halted.clone() {
                // Rechazado, QR requerido o versión incompatible: solo una orden lo destraba.
                self.status(status);
                After::Pause(Pause::Until(None, false))
            } else {
                self.attempt(&mut adopted).await
            };
            let pause = match next {
                After::Gone => return,
                After::Halt(status) => {
                    halted = Some(status);
                    continue;
                }
                After::Pause(pause) => pause,
            };
            let Pause::Until(delay, want_nearby) = pause;
            match self.wait(delay, want_nearby).await {
                Wake::Command(command) => {
                    if self.apply(command, &mut adopted, &mut halted).await {
                        return;
                    }
                }
                Wake::Network | Wake::Nearby => self.backoff.reset(),
                Wake::Timer => {}
            }
        }
    }

    /// Un intento de encontrar y saludar al celular.
    async fn attempt(&mut self, adopted: &mut Option<(Connection, Welcome)>) -> After {
        let nets = discovery::local_networks();
        if nets.is_empty() {
            self.status(PhoneStatus::NoNetwork);
            return After::Pause(Pause::Until(None, false));
        }
        if self.needs_ble() && !self.nearby_now() {
            self.status(PhoneStatus::WaitingNearby);
            return After::Pause(Pause::Until(None, true));
        }
        self.attempts = self.attempts.saturating_add(1);
        let found = match self.connect(&nets).await {
            Ok(found) => found,
            Err(SearchHint::Rejected) => return After::Halt(PhoneStatus::Rejected),
            Err(hint) => {
                self.status(PhoneStatus::Searching(hint));
                return self.retry_later();
            }
        };
        match self.greet(found).await {
            Ok(session) => {
                *adopted = Some(session);
                After::Pause(Pause::Until(Some(Duration::ZERO), false))
            }
            Err(end) => {
                log::info!("{}: el saludo falló: {end}", self.phone.name);
                self.after(&end)
            }
        }
    }

    fn retry_later(&mut self) -> After {
        After::Pause(Pause::Until(Some(self.backoff.next()), self.needs_ble()))
    }

    /// Aplica una orden. Devuelve `true` si el supervisor debe terminar.
    async fn apply(
        &mut self,
        command: SupervisorCommand,
        adopted: &mut Option<(Connection, Welcome)>,
        halted: &mut Option<PhoneStatus>,
    ) -> bool {
        match command {
            SupervisorCommand::Retry => {
                *halted = None;
                self.backoff.reset();
                self.last_sweep = None;
                false
            }
            SupervisorCommand::Settings(settings) => {
                self.phone.settings = settings;
                false
            }
            SupervisorCommand::Adopt(session) => {
                *halted = None;
                *adopted = Some(*session);
                false
            }
            SupervisorCommand::Revoke => {
                self.notify_revoke().await;
                true
            }
            // Sin sesión no hay a quién mandarla: soltarla avisa que no hay conexión.
            SupervisorCommand::Order(_) => false,
            SupervisorCommand::Stop => true,
        }
    }

    /// Modo de presencia efectivo de este celular ahora mismo.
    fn needs_ble(&self) -> bool {
        let has_key = self.board.has_key(self.key());
        match self.phone.settings.presence {
            PresenceMode::Wifi => false,
            // Hasta la primera sesión no hay llave con qué reconocerlo.
            PresenceMode::WifiBle => has_key,
            PresenceMode::Auto => {
                has_key && self.phone.ble_capable && self.board.adapter_available()
            }
        }
    }

    fn nearby_now(&self) -> bool {
        self.board
            .view(self.key(), now_window(), std::time::Instant::now())
            .recognized
    }

    async fn wait(&mut self, delay: Option<Duration>, want_nearby: bool) -> Wake {
        let timer = async {
            match delay {
                Some(delay) => sleep(delay).await,
                None => std::future::pending().await,
            }
        };
        let key = self.phone.fingerprint.clone();
        let nearby = async {
            loop {
                match self.nearby.recv().await {
                    Ok(fingerprint) if fingerprint == key => return,
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
                }
            }
        };
        tokio::select! {
            _ = timer => Wake::Timer,
            changed = self.network.changed() => match changed {
                Ok(()) => Wake::Network,
                // El administrador se fue: no habrá más órdenes.
                Err(_) => Wake::Command(SupervisorCommand::Stop),
            },
            _ = nearby, if want_nearby => Wake::Nearby,
            command = self.commands.recv() => Wake::Command(command.unwrap_or(SupervisorCommand::Stop)),
        }
    }

    /// Busca al celular: última dirección, sondeo UDP y, como último recurso, barrido.
    async fn connect(
        &mut self,
        nets: &[LocalNet],
    ) -> Result<(crate::transport::Stream, SocketAddr), SearchHint> {
        let expected = Some(self.fingerprint);
        let mut hint = SearchHint::NotFound;
        let mut tried: Vec<SocketAddr> = Vec::new();

        if let Some(endpoint) = self.phone.last_endpoint {
            self.status(PhoneStatus::Connecting);
            match self
                .transport
                .connect(endpoint, expected, DIRECT_TIMEOUT)
                .await
            {
                Ok((stream, _)) => return Ok((stream, endpoint)),
                Err(error) => hint = hint.max(SearchHint::from_cached(&error)),
            }
            tried.push(endpoint);
        }
        if hint == SearchHint::Rejected || hint == SearchHint::Blocked {
            return Err(hint);
        }

        let short = self.fingerprint.short_id();
        let answers = discovery::probe(&short, nets, PROBE_WAIT).await;
        for answer in answers.into_iter().filter(|a| a.id == short) {
            if tried.contains(&answer.addr) {
                // Respondió al sondeo en la misma dirección que acaba de fallar por TCP.
                hint = hint.max(SearchHint::FilteredAfterReply);
                continue;
            }
            self.status(PhoneStatus::Connecting);
            match self
                .transport
                .connect(answer.addr, expected, DIRECT_TIMEOUT)
                .await
            {
                Ok((stream, _)) => return Ok((stream, answer.addr)),
                Err(error) => hint = hint.max(SearchHint::after_reply(&error)),
            }
            tried.push(answer.addr);
        }

        let sweep_due = self.last_sweep.is_none_or(|at| at.elapsed() >= SWEEP_EVERY);
        if self.phone.settings.subnet_sweep && self.attempts >= 2 && sweep_due {
            self.last_sweep = Some(Instant::now());
            log::info!("barriendo la subred en busca de {}", self.phone.name);
            for addr in discovery::sweep(nets).await {
                if tried.contains(&addr) {
                    continue;
                }
                match self
                    .transport
                    .connect(addr, expected, SWEEP_VERIFY_TIMEOUT)
                    .await
                {
                    Ok((stream, _)) => return Ok((stream, addr)),
                    Err(ConnectError::Rejected) => return Err(SearchHint::Rejected),
                    Err(_) => {}
                }
            }
        }
        Err(hint)
    }

    /// Saludo con un celular recién conectado.
    async fn greet(
        &mut self,
        (stream, addr): (crate::transport::Stream, SocketAddr),
    ) -> Result<(Connection, Welcome), SessionEnd> {
        let mut conn = Connection::new(stream);
        let welcome = session::greet(&mut conn, &session::our_hello()).await?;
        if !welcome.paired {
            // Aceptó el certificado sin tenernos vinculados: es un emparejamiento a medias.
            conn.close_with(reason::PROTOCOL_ERROR).await;
            return Err(SessionEnd::Protocol(
                "el celular no tiene vinculada esta PC".into(),
            ));
        }
        if self.phone.last_endpoint != Some(addr) {
            self.phone.last_endpoint = Some(addr);
            let _ = self
                .internal
                .send(Internal::Endpoint(self.key().to_owned(), addr));
        }
        Ok((conn, welcome))
    }

    /// Qué sigue tras una sesión (o un saludo) que terminó.
    fn after(&mut self, end: &SessionEnd) -> After {
        match end {
            SessionEnd::LocalRevoke | SessionEnd::Stopped => After::Gone,
            SessionEnd::Revoked => {
                let _ = self.internal.send(Internal::Revoked(self.key().to_owned()));
                After::Gone
            }
            SessionEnd::PeerBye(why) if why == reason::UNPAIRED => {
                let _ = self.internal.send(Internal::Revoked(self.key().to_owned()));
                After::Gone
            }
            SessionEnd::PeerBye(why) if why == reason::SCAN_REQUIRED => {
                After::Halt(PhoneStatus::ScanRequired)
            }
            SessionEnd::PeerBye(why) if why == reason::UNSUPPORTED_VERSION => {
                After::Halt(PhoneStatus::Incompatible)
            }
            SessionEnd::Incompatible(_) => After::Halt(PhoneStatus::Incompatible),
            SessionEnd::Network(ConnectError::Rejected) => After::Halt(PhoneStatus::Rejected),
            SessionEnd::PeerBye(why) if why == reason::NETWORK_NOT_ALLOWED => {
                // El celular no deja conectar desde aquí: no tiene caso insistir seguido.
                self.status(PhoneStatus::Searching(SearchHint::NetworkNotAllowed));
                After::Pause(Pause::Until(Some(NOT_ALLOWED_WAIT), false))
            }
            // Cualquier otro corte: volver exige escanear de nuevo.
            _ if !self.phone.auto_reconnect => After::Halt(PhoneStatus::ScanRequired),
            SessionEnd::PresenceLost => {
                self.status(PhoneStatus::WaitingNearby);
                After::Pause(Pause::Until(Some(Duration::ZERO), false))
            }
            _ => {
                self.status(PhoneStatus::Searching(SearchHint::NotFound));
                self.retry_later()
            }
        }
    }

    /// Corre una sesión ya saludada.
    async fn live(&mut self, conn: Connection, welcome: Welcome) -> After {
        self.learn(&welcome);
        self.status(PhoneStatus::Connected);
        self.backoff.reset();
        self.attempts = 0;
        log::info!("{}: conectado", self.phone.name);

        let gate = self.needs_ble().then(|| PresenceGate {
            board: self.board.clone(),
            fingerprint: self.key().to_owned(),
        });
        let (control_tx, mut control_rx) = mpsc::channel(4);
        let internal = self.internal.clone();
        let key = self.key().to_owned();
        let emit = move |event: SessionEvent| {
            let message = match event {
                SessionEvent::Battery(state) => Internal::Battery(key.clone(), Some(state)),
                SessionEvent::Ble(ble) => Internal::Ble(key.clone(), ble),
                SessionEvent::Welcome(welcome) => Internal::Welcome(key.clone(), welcome),
                SessionEvent::Notifications(update) => Internal::Notifications(key.clone(), update),
                SessionEvent::Media(update) => Internal::Media(key.clone(), update),
            };
            let _ = internal.send(message);
        };
        let started = Instant::now();
        let running = session::run(conn, &mut control_rx, gate, emit);
        tokio::pin!(running);
        let mut pending: Option<(Connection, Welcome)> = None;
        let mut revoke = false;
        let end = loop {
            tokio::select! {
                end = &mut running => break end,
                command = self.commands.recv() => match command {
                    Some(SupervisorCommand::Settings(settings)) => self.phone.settings = settings,
                    Some(SupervisorCommand::Retry) => {}
                    Some(SupervisorCommand::Order(order)) => {
                        let _ = control_tx.send(Control::Order(order)).await;
                    }
                    Some(SupervisorCommand::Adopt(session)) => {
                        pending = Some(*session);
                        let _ = control_tx.send(Control::Stop).await;
                    }
                    Some(SupervisorCommand::Revoke) => {
                        revoke = true;
                        let _ = control_tx.send(Control::Revoke).await;
                    }
                    Some(SupervisorCommand::Stop) | None => {
                        let _ = control_tx.send(Control::Stop).await;
                    }
                },
            }
        };
        let _ = self
            .internal
            .send(Internal::Battery(self.key().to_owned(), None));
        // Sin sesión no queda ninguna notificación del celular en esta PC.
        let _ = self.internal.send(Internal::Notifications(
            self.key().to_owned(),
            NotifUpdate::Gone,
        ));
        // Ni su música: el reproductor deja de contar el tiempo y se esconde.
        let _ = self
            .internal
            .send(Internal::Media(self.key().to_owned(), MediaUpdate::Gone));
        log::info!("{}: sesión terminada: {end}", self.phone.name);

        if let Some(session) = pending {
            return Box::pin(self.live(session.0, session.1)).await;
        }
        if revoke {
            return After::Gone;
        }
        if started.elapsed() >= HEALTHY_SESSION {
            self.backoff.reset();
        }
        self.after(&end)
    }

    /// Anota lo que el celular contó en su `sys.welcome`.
    fn learn(&mut self, welcome: &Welcome) {
        self.phone.ble_capable = welcome.presence.ble;
        self.phone.auto_reconnect = welcome.auto_reconnect;
        if welcome.presence_key.is_some() {
            self.phone.presence_key = welcome.presence_key.clone();
        }
        let _ = self
            .internal
            .send(Internal::Welcome(self.key().to_owned(), welcome.clone()));
    }

    /// Desvincular sin sesión abierta: intento breve de avisarle al celular. Si no se puede,
    /// el celular la verá como una PC que nunca vuelve.
    async fn notify_revoke(&mut self) {
        let nets = discovery::local_networks();
        let attempt = async {
            let Ok((stream, _)) = self.connect_quick(&nets).await else {
                return;
            };
            let mut conn = Connection::new(stream);
            if session::greet(&mut conn, &session::our_hello())
                .await
                .is_ok()
            {
                let _ = conn
                    .send(&crate::protocol::message::Message::PairRevoke, None)
                    .await;
                conn.close_with(reason::UNPAIRED).await;
            }
        };
        let _ = tokio::time::timeout(REVOKE_NOTICE_BUDGET, attempt).await;
    }

    async fn connect_quick(
        &self,
        nets: &[LocalNet],
    ) -> Result<(crate::transport::Stream, SocketAddr), ()> {
        let expected = Some(self.fingerprint);
        let mut candidates: Vec<SocketAddr> = self.phone.last_endpoint.into_iter().collect();
        if !nets.is_empty() {
            let short = self.fingerprint.short_id();
            candidates.extend(
                discovery::probe(&short, nets, Duration::from_millis(800))
                    .await
                    .into_iter()
                    .filter(|a| a.id == short)
                    .map(|a| a.addr),
            );
        }
        for addr in candidates {
            if let Ok(found) = self.transport.connect(addr, expected, DIRECT_TIMEOUT).await {
                return Ok((found.0, addr));
            }
        }
        Err(())
    }
}
