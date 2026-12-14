// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Enlace con los celulares: todo lo de red corre aquí, en un solo hilo con un runtime `tokio`
//! de un hilo, separado de la UI.
//!
//! La UI manda [`Command`] y recibe [`Event`]. Por dentro, un administrador guarda los
//! celulares vinculados y lanza un supervisor por cada uno; los supervisores corren a la vez.

mod connection;
mod pairing;
mod session;
mod supervisor;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{MissedTickBehavior, interval};

use crate::discovery;
use crate::identity::{Fingerprint, Identity, IdentityError};
use crate::media::MediaUpdate;
use crate::notify::NotifUpdate;
use crate::presence::{self, PresenceBoard};
use crate::protocol::ORDER_TIMEOUT;
use crate::protocol::message::{BatteryState, Message, Welcome};
use crate::store::{self, PairedPhone, PhoneSettings, Phones, StoreError};
use crate::transport::{ConnectError, Transport};
use connection::Connection;
pub use session::{OrderError, OrderResult};
use supervisor::{Supervisor, SupervisorCommand};

/// Cada cuánto se revisa si cambiaron las redes de esta PC.
const NETWORK_POLL: Duration = Duration::from_secs(5);
/// Órdenes en cola por supervisor.
const SUPERVISOR_QUEUE: usize = 8;

/// Pista de por qué no se encuentra al celular. El orden importa: gana la más útil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SearchHint {
    /// Nadie respondió en esta red.
    NotFound,
    /// El equipo de la última dirección existe, pero Kinlo no escucha ahí.
    NotListening,
    /// El celular dijo que esta red no está permitida para esta PC.
    NetworkNotAllowed,
    /// El celular respondió al sondeo, pero la conexión no pasa: la red o un firewall la
    /// bloquea.
    FilteredAfterReply,
    /// Un firewall de esta PC bloquea a Kinlo.
    Blocked,
    /// El celular ya no reconoce esta PC.
    Rejected,
}

impl SearchHint {
    /// Qué dice un fallo en la última dirección conocida.
    fn from_cached(error: &ConnectError) -> Self {
        match error {
            ConnectError::Refused => Self::NotListening,
            ConnectError::Blocked => Self::Blocked,
            ConnectError::Rejected => Self::Rejected,
            _ => Self::NotFound,
        }
    }

    /// Qué dice un fallo justo después de que el celular respondió al sondeo.
    fn after_reply(error: &ConnectError) -> Self {
        match error {
            ConnectError::Blocked => Self::Blocked,
            ConnectError::Rejected => Self::Rejected,
            ConnectError::Refused => Self::NotListening,
            _ => Self::FilteredAfterReply,
        }
    }
}

/// Estado de un celular tal como lo muestra la UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneStatus {
    /// Esta PC no tiene red local.
    NoNetwork,
    Searching(SearchHint),
    Connecting,
    Connected,
    /// Modo Bluetooth: esperando ver al celular cerca.
    WaitingNearby,
    /// El celular pide escanear el QR en cada sesión.
    ScanRequired,
    /// El celular ya no reconoce esta PC.
    Rejected,
    /// El celular habla otra versión del protocolo.
    Incompatible,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PhoneView {
    pub fingerprint: String,
    pub name: String,
    pub status: PhoneStatus,
    pub battery: Option<BatteryState>,
    /// El celular emite su token BLE.
    pub ble: bool,
    pub auto_reconnect: bool,
    pub settings: PhoneSettings,
}

/// Momento del emparejamiento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairingStep {
    /// Mostrando este código.
    Code(String),
    /// El celular leyó el código y se están presentando.
    Linking {
        phone: String,
    },
    Linked {
        fingerprint: String,
        phone: String,
    },
    /// Falló a la mitad; se vuelve a esperar con el código siguiente.
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Phones {
        phones: Vec<PhoneView>,
        active: Option<String>,
    },
    Pairing(PairingStep),
    /// No se pudo guardar algo en disco; la sesión sigue, pero no se recordará.
    StorageFailed,
    /// Cambiaron las notificaciones de un celular.
    Notifications(String, NotifUpdate),
    /// Cambió la música de un celular.
    Media(String, MediaUpdate),
    /// Respondió (o no) la orden que la UI mandó con este número.
    OrderDone {
        ticket: u64,
        result: OrderResult,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    StartPairing,
    StopPairing,
    Unpair(String),
    SetActive(String),
    Retry(String),
    UpdateSettings(String, PhoneSettings),
    /// Una orden para un celular. La respuesta llega como [`Event::OrderDone`] con el mismo
    /// `ticket`, siempre: con el resultado, sin conexión o vencido el plazo.
    Order {
        fingerprint: String,
        message: Message,
        ticket: u64,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Identity(#[from] IdentityError),
    #[error("no se pudo iniciar la red: {0}")]
    Runtime(#[from] std::io::Error),
}

/// Para mandar órdenes al enlace desde la UI.
#[derive(Clone)]
pub struct LinkHandle {
    commands: mpsc::UnboundedSender<Command>,
}

impl LinkHandle {
    pub fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            log::error!("el enlace ya no está corriendo");
        }
    }
}

/// Un emparejamiento que terminó bien, con su sesión abierta.
pub(crate) struct Paired {
    fingerprint: Fingerprint,
    welcome: Welcome,
    addr: SocketAddr,
    conn: Connection,
}

/// Avisos internos de supervisores y emparejamiento al administrador.
pub(crate) enum Internal {
    Status(String, PhoneStatus),
    Battery(String, Option<BatteryState>),
    Ble(String, bool),
    Welcome(String, Welcome),
    Endpoint(String, SocketAddr),
    Notifications(String, NotifUpdate),
    Media(String, MediaUpdate),
    OrderDone(u64, OrderResult),
    /// El celular desvinculó esta PC.
    Revoked(String),
    PairingCode(String),
    PairingLinking(String),
    PairingDone(Box<Paired>),
    PairingFailed,
}

/// Arranca el enlace en su propio hilo. `on_event` se llama desde ese hilo.
pub fn start(on_event: impl Fn(Event) + Send + 'static) -> Result<LinkHandle, StartError> {
    let dir = store::config_dir()?;
    start_in(dir, on_event)
}

pub fn start_in(
    dir: PathBuf,
    on_event: impl Fn(Event) + Send + 'static,
) -> Result<LinkHandle, StartError> {
    let identity = Arc::new(Identity::load_or_create(&dir)?);
    let phones = store::load_phones(&dir).unwrap_or_else(|error| {
        // Un archivo dañado no debe impedir abrir la app: se empieza de cero y se avisa.
        log::error!("{error}");
        Phones::default()
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (commands, rx) = mpsc::unbounded_channel();
    std::thread::Builder::new()
        .name("kinlo-net".into())
        .spawn(move || {
            runtime.block_on(async move {
                let manager = Manager::new(dir, identity, phones, Box::new(on_event));
                manager.run(rx).await;
            });
        })?;
    Ok(LinkHandle { commands })
}

#[derive(Default)]
struct Live {
    status: Option<PhoneStatus>,
    battery: Option<BatteryState>,
    ble: bool,
}

struct Running {
    commands: mpsc::Sender<SupervisorCommand>,
    task: JoinHandle<()>,
}

struct Manager {
    dir: PathBuf,
    transport: Transport,
    board: PresenceBoard,
    phones: Phones,
    live: HashMap<String, Live>,
    supervisors: HashMap<String, Running>,
    pairing: Option<JoinHandle<()>>,
    internal_tx: mpsc::UnboundedSender<Internal>,
    internal_rx: mpsc::UnboundedReceiver<Internal>,
    network: watch::Sender<u64>,
    emit: Box<dyn Fn(Event) + Send>,
}

impl Manager {
    fn new(
        dir: PathBuf,
        identity: Arc<Identity>,
        phones: Phones,
        emit: Box<dyn Fn(Event) + Send>,
    ) -> Self {
        let (internal_tx, internal_rx) = mpsc::unbounded_channel();
        let board = PresenceBoard::new();
        for phone in &phones.phones {
            board.set_key(
                &phone.fingerprint,
                phone.presence_key.as_deref().and_then(presence::decode_key),
            );
        }
        let (network, _) = watch::channel(0);
        Self {
            dir,
            transport: Transport::new(identity),
            board,
            phones,
            live: HashMap::new(),
            supervisors: HashMap::new(),
            pairing: None,
            internal_tx,
            internal_rx,
            network,
            emit,
        }
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        tokio::spawn(presence::run_scanner(self.board.clone()));
        let fingerprints: Vec<String> = self
            .phones
            .phones
            .iter()
            .map(|p| p.fingerprint.clone())
            .collect();
        for fingerprint in fingerprints {
            self.spawn_supervisor(&fingerprint, None);
        }
        self.publish();

        let mut poll = interval(NETWORK_POLL);
        poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut signature = discovery::networks_signature(&discovery::local_networks());
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(command) => self.handle_command(command).await,
                    // La UI se cerró: se despiden todas las sesiones.
                    None => break,
                },
                Some(internal) = self.internal_rx.recv() => self.handle_internal(internal),
                _ = poll.tick() => {
                    let now = discovery::networks_signature(&discovery::local_networks());
                    if now != signature {
                        signature = now;
                        log::info!("cambió la red de esta PC: se reintenta de inmediato");
                        self.network.send_modify(|generation| *generation += 1);
                    }
                }
            }
        }
        self.shutdown().await;
    }

    async fn shutdown(&mut self) {
        for running in self.supervisors.values() {
            let _ = running.commands.send(SupervisorCommand::Stop).await;
        }
        for (_, running) in self.supervisors.drain() {
            let _ = tokio::time::timeout(Duration::from_secs(2), running.task).await;
        }
    }

    fn spawn_supervisor(&mut self, fingerprint: &str, adopted: Option<(Connection, Welcome)>) {
        let Some(phone) = self.phones.get(fingerprint).cloned() else {
            return;
        };
        let Some(fp) = phone.fp() else {
            log::error!("huella inválida guardada: {fingerprint}");
            return;
        };
        if let Some(old) = self.supervisors.remove(fingerprint) {
            old.task.abort();
        }
        let (tx, rx) = mpsc::channel(SUPERVISOR_QUEUE);
        let supervisor = Supervisor::new(
            phone,
            fp,
            self.transport.clone(),
            self.board.clone(),
            self.internal_tx.clone(),
            rx,
            self.network.subscribe(),
        );
        let task = tokio::spawn(supervisor.run(adopted));
        self.supervisors
            .insert(fingerprint.to_owned(), Running { commands: tx, task });
    }

    async fn tell(&self, fingerprint: &str, command: SupervisorCommand) {
        if let Some(running) = self.supervisors.get(fingerprint) {
            let _ = running.commands.send(command).await;
        }
    }

    async fn handle_command(&mut self, command: Command) {
        match command {
            Command::StartPairing => {
                if let Some(old) = self.pairing.take() {
                    old.abort();
                }
                let task = pairing::run(self.transport.clone(), self.internal_tx.clone());
                self.pairing = Some(tokio::spawn(task));
            }
            Command::StopPairing => {
                if let Some(task) = self.pairing.take() {
                    task.abort();
                }
            }
            Command::Unpair(fingerprint) => {
                (self.emit)(Event::Notifications(fingerprint.clone(), NotifUpdate::Gone));
                (self.emit)(Event::Media(fingerprint.clone(), MediaUpdate::Gone));
                if let Some(running) = self.supervisors.remove(&fingerprint) {
                    // El supervisor avisa al celular si puede y termina solo.
                    let _ = running.commands.send(SupervisorCommand::Revoke).await;
                }
                self.forget(&fingerprint);
            }
            Command::SetActive(fingerprint) => {
                if self.phones.get(&fingerprint).is_some() {
                    self.phones.active = Some(fingerprint);
                    self.save();
                    self.publish();
                }
            }
            Command::Retry(fingerprint) => self.tell(&fingerprint, SupervisorCommand::Retry).await,
            Command::Order {
                fingerprint,
                message,
                ticket,
            } => self.order(&fingerprint, message, ticket).await,
            Command::UpdateSettings(fingerprint, settings) => {
                if let Some(phone) = self.phones.get_mut(&fingerprint) {
                    phone.settings = settings.clone();
                    self.save();
                    self.tell(&fingerprint, SupervisorCommand::Settings(settings))
                        .await;
                    self.publish();
                }
            }
        }
    }

    fn handle_internal(&mut self, internal: Internal) {
        match internal {
            Internal::Status(fingerprint, status) => {
                self.live.entry(fingerprint).or_default().status = Some(status);
                self.publish();
            }
            Internal::Battery(fingerprint, battery) => {
                let live = self.live.entry(fingerprint).or_default();
                live.battery = battery;
                if battery.is_none() {
                    live.ble = false;
                }
                self.publish();
            }
            Internal::Ble(fingerprint, ble) => {
                self.live.entry(fingerprint).or_default().ble = ble;
                self.publish();
            }
            Internal::Welcome(fingerprint, welcome) => self.learn(&fingerprint, &welcome),
            Internal::Endpoint(fingerprint, addr) => {
                if let Some(phone) = self.phones.get_mut(&fingerprint) {
                    phone.last_endpoint = Some(addr);
                    self.save();
                }
            }
            Internal::Notifications(fingerprint, update) => {
                (self.emit)(Event::Notifications(fingerprint, update));
            }
            Internal::Media(fingerprint, update) => {
                (self.emit)(Event::Media(fingerprint, update));
            }
            Internal::OrderDone(ticket, result) => {
                (self.emit)(Event::OrderDone { ticket, result });
            }
            Internal::Revoked(fingerprint) => {
                log::info!("el celular desvinculó esta PC");
                self.supervisors.remove(&fingerprint);
                self.forget(&fingerprint);
            }
            Internal::PairingCode(payload) => {
                (self.emit)(Event::Pairing(PairingStep::Code(payload)))
            }
            Internal::PairingLinking(phone) => {
                (self.emit)(Event::Pairing(PairingStep::Linking { phone }));
            }
            Internal::PairingFailed => (self.emit)(Event::Pairing(PairingStep::Failed)),
            Internal::PairingDone(paired) => self.adopt(*paired),
        }
    }

    /// Manda una orden al supervisor del celular y espera su respuesta aparte, sin detener al
    /// administrador.
    async fn order(&self, fingerprint: &str, message: Message, ticket: u64) {
        let (reply, answer) = tokio::sync::oneshot::channel();
        let order = session::Order { message, reply };
        let sent = match self.supervisors.get(fingerprint) {
            Some(running) => running
                .commands
                .send(SupervisorCommand::Order(order))
                .await
                .is_ok(),
            None => false,
        };
        let internal = self.internal_tx.clone();
        if !sent {
            let _ = internal.send(Internal::OrderDone(ticket, Err(OrderError::Disconnected)));
            return;
        }
        tokio::spawn(async move {
            let result = match tokio::time::timeout(ORDER_TIMEOUT, answer).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) => Err(OrderError::Disconnected),
                Err(_) => Err(OrderError::Timeout),
            };
            let _ = internal.send(Internal::OrderDone(ticket, result));
        });
    }

    /// Termina un emparejamiento: guarda al celular y le entrega la sesión a su supervisor.
    fn adopt(&mut self, paired: Paired) {
        self.pairing = None;
        let Paired {
            fingerprint,
            welcome,
            addr,
            conn,
        } = paired;
        let key = fingerprint.hex();
        let mut phone = self
            .phones
            .get(&key)
            .cloned()
            .unwrap_or_else(|| PairedPhone::new(fingerprint, welcome.name.clone()));
        phone.last_endpoint = Some(addr);
        self.phones.upsert(phone);
        self.phones.active = Some(key.clone());
        self.learn(&key, &welcome);
        (self.emit)(Event::Pairing(PairingStep::Linked {
            fingerprint: key.clone(),
            phone: welcome.name.clone(),
        }));
        match self.supervisors.get(&key) {
            Some(running) => {
                let command = SupervisorCommand::Adopt(Box::new((conn, welcome)));
                if let Err(error) = running.commands.try_send(command) {
                    log::error!("no se pudo entregar la sesión al supervisor: {error}");
                }
            }
            None => self.spawn_supervisor(&key, Some((conn, welcome))),
        }
        self.publish();
    }

    /// Anota lo que el celular contó de sí en `sys.welcome`.
    fn learn(&mut self, fingerprint: &str, welcome: &Welcome) {
        let Some(phone) = self.phones.get_mut(fingerprint) else {
            return;
        };
        phone.name = welcome.name.clone();
        phone.auto_reconnect = welcome.auto_reconnect;
        phone.ble_capable = welcome.presence.ble;
        if let Some(key) = &welcome.presence_key {
            phone.presence_key = Some(key.clone());
            self.board.set_key(fingerprint, presence::decode_key(key));
        }
        self.live.entry(fingerprint.to_owned()).or_default().ble = welcome.presence.ble;
        self.save();
        self.publish();
    }

    fn forget(&mut self, fingerprint: &str) {
        self.phones.remove(fingerprint);
        self.live.remove(fingerprint);
        self.board.set_key(fingerprint, None);
        self.save();
        self.publish();
    }

    fn save(&self) {
        if let Err(error) = store::save_phones(&self.dir, &self.phones) {
            log::error!("{error}");
            (self.emit)(Event::StorageFailed);
        }
    }

    fn publish(&self) {
        let phones = self
            .phones
            .phones
            .iter()
            .map(|phone| {
                let live = self.live.get(&phone.fingerprint);
                PhoneView {
                    fingerprint: phone.fingerprint.clone(),
                    name: phone.name.clone(),
                    status: live
                        .and_then(|l| l.status.clone())
                        .unwrap_or(PhoneStatus::Searching(SearchHint::NotFound)),
                    battery: live.and_then(|l| l.battery),
                    ble: live.is_some_and(|l| l.ble),
                    auto_reconnect: phone.auto_reconnect,
                    settings: phone.settings.clone(),
                }
            })
            .collect();
        let active = self
            .phones
            .active
            .clone()
            .or_else(|| self.phones.phones.first().map(|p| p.fingerprint.clone()));
        (self.emit)(Event::Phones { phones, active });
    }
}

#[cfg(test)]
mod tests;
