// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Una sesión con un celular: saludo, emparejamiento, latidos y mensajes.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until};

use super::connection::{Connection, ReadEnd};
use crate::identity::Fingerprint;
use crate::media::{ActionIcon, Artwork, MediaUpdate};
use crate::notify::{AppMeta, Notice, NotifUpdate};
use crate::pairing;
use crate::presence::{PresenceBoard, now_window};
use crate::protocol::message::{BatteryState, Hello, Message, Proof, Welcome};
use crate::protocol::{
    HANDSHAKE_TIMEOUT, PEER_SILENCE_LIMIT, PING_INTERVAL, PROTOCOL_VERSION, reason,
};
use crate::transport::ConnectError;

/// Tiempo que se da al celular para emitir un token fresco al abrir la sesión.
pub const PRESENCE_GRACE: Duration = Duration::from_secs(20);
/// Cada cuánto se revisa la presencia BLE durante la sesión.
const PRESENCE_CHECK: Duration = Duration::from_secs(5);

/// Por qué terminó (o no empezó) una sesión.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SessionEnd {
    #[error("el celular se despidió: {0}")]
    PeerBye(String),
    #[error("el celular desvinculó esta PC")]
    Revoked,
    #[error("el celular dejó de responder")]
    Silence,
    #[error("el celular ya no está cerca (Bluetooth)")]
    PresenceLost,
    #[error("{0}")]
    Network(ConnectError),
    #[error("el celular cerró la conexión")]
    Closed,
    #[error("error de protocolo: {0}")]
    Protocol(String),
    #[error("el celular no respondió a tiempo")]
    Timeout,
    #[error("la prueba del emparejamiento no coincide")]
    BadProof,
    #[error("el celular habla la versión {0} del protocolo")]
    Incompatible(u32),
    #[error("sesión detenida")]
    Stopped,
    #[error("esta PC desvinculó al celular")]
    LocalRevoke,
}

impl From<ReadEnd> for SessionEnd {
    fn from(end: ReadEnd) -> Self {
        match end {
            ReadEnd::Closed => Self::Closed,
            ReadEnd::Network(error) => Self::Network(error),
            ReadEnd::Protocol(detail) => Self::Protocol(detail),
        }
    }
}

/// Lo que la sesión cuenta mientras corre.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    Battery(BatteryState),
    Ble(bool),
    /// El celular mandó otro `sys.welcome` (llave de presencia renovada, ajustes…).
    Welcome(Welcome),
    Notifications(NotifUpdate),
    Media(MediaUpdate),
}

/// Por qué una orden al celular no se cumplió.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OrderError {
    #[error("no hay sesión con el celular")]
    Disconnected,
    #[error("el celular no respondió a tiempo")]
    Timeout,
    /// El celular respondió con un error del protocolo (`no_access`, `failed`…).
    #[error("el celular respondió {0}")]
    Refused(String),
}

/// La respuesta a una orden: el cuerpo de su `sys.result`.
pub type OrderResult = Result<Value, OrderError>;

/// Una orden para el celular y por dónde avisar su respuesta. Si la sesión termina antes, el
/// aviso se suelta sin respuesta: eso es [`OrderError::Disconnected`].
#[derive(Debug)]
pub struct Order {
    pub message: Message,
    pub reply: oneshot::Sender<OrderResult>,
}

/// Órdenes para una sesión viva.
#[derive(Debug)]
pub enum Control {
    /// Desvincular: avisar al celular y cerrar.
    Revoke,
    /// Cerrar sin desvincular.
    Stop,
    Order(Order),
}

/// Un `sys.result` como respuesta a una orden.
fn order_result(body: Value) -> OrderResult {
    let ok = body.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if ok {
        return Ok(body);
    }
    let code = body
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("failed")
        .to_owned();
    Err(OrderError::Refused(code))
}

/// Un mensaje de notificaciones, ya decodificado (con sus imágenes) para la UI.
fn notification_update(message: Message) -> Option<NotifUpdate> {
    let now = std::time::Instant::now();
    Some(match message {
        Message::NotifState(state) => NotifUpdate::snapshot(state, now),
        Message::NotifPosted(posted) => {
            let posted = *posted;
            NotifUpdate::Posted {
                item: Box::new(Notice::from_protocol(posted.item, now)),
                alert: posted.alert,
            }
        }
        Message::NotifRemoved(keys) => NotifUpdate::Removed(keys.keys),
        Message::NotifApp(app) => NotifUpdate::App(AppMeta::from_protocol(app)),
        _ => return None,
    })
}

/// Saludo de esta PC.
pub fn our_hello() -> Hello {
    Hello {
        protocol: PROTOCOL_VERSION,
        name: crate::system::host_name(),
        os: crate::system::os_id().to_owned(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

/// `sys.hello` → `sys.welcome`.
pub async fn greet(conn: &mut Connection, hello: &Hello) -> Result<Welcome, SessionEnd> {
    conn.send(&Message::Hello(hello.clone()), None).await?;
    match expect(conn).await? {
        (Message::Welcome(welcome), _) if welcome.protocol != PROTOCOL_VERSION => {
            Err(SessionEnd::Incompatible(welcome.protocol))
        }
        (Message::Welcome(welcome), _) => Ok(welcome),
        (Message::Bye(bye), _) => Err(SessionEnd::PeerBye(bye.reason)),
        (other, _) => Err(SessionEnd::Protocol(format!(
            "se esperaba sys.welcome y llegó {}",
            other.kind()
        ))),
    }
}

/// Emparejamiento tras un `sys.welcome { paired: false }`. Devuelve el segundo `sys.welcome`.
pub async fn pair(
    conn: &mut Connection,
    secret: &[u8],
    pc: Fingerprint,
    phone: Fingerprint,
) -> Result<Welcome, SessionEnd> {
    let proof = pairing::pc_proof(secret, pc, phone);
    let request = conn
        .send(&Message::PairRequest(Proof { proof }), None)
        .await?;
    match expect(conn).await? {
        (Message::PairAccept(accept), Some(re)) if re == request => {
            if !pairing::verify_phone_proof(secret, phone, pc, &accept.proof) {
                return Err(SessionEnd::BadProof);
            }
        }
        (Message::Result(result), _) if !result.ok => return Err(SessionEnd::BadProof),
        (Message::Bye(bye), _) => return Err(SessionEnd::PeerBye(bye.reason)),
        (other, _) => {
            return Err(SessionEnd::Protocol(format!(
                "se esperaba pair.accept y llegó {}",
                other.kind()
            )));
        }
    }
    match expect(conn).await? {
        (Message::Welcome(welcome), _) if welcome.paired => Ok(welcome),
        (other, _) => Err(SessionEnd::Protocol(format!(
            "se esperaba sys.welcome vinculado y llegó {}",
            other.kind()
        ))),
    }
}

/// Siguiente mensaje dentro del plazo del saludo.
async fn expect(conn: &mut Connection) -> Result<(Message, Option<u64>), SessionEnd> {
    let envelope = conn
        .recv_within(HANDSHAKE_TIMEOUT)
        .await
        .ok_or(SessionEnd::Timeout)??;
    let message = Message::parse(&envelope).map_err(|e| SessionEnd::Protocol(e.to_string()))?;
    Ok((message, envelope.re))
}

/// Presencia BLE exigida durante la sesión.
pub struct PresenceGate {
    pub board: PresenceBoard,
    pub fingerprint: String,
}

/// Corre la sesión hasta que termine. Ya hubo saludo (y emparejamiento si hacía falta).
pub async fn run(
    mut conn: Connection,
    control: &mut mpsc::Receiver<Control>,
    presence: Option<PresenceGate>,
    mut emit: impl FnMut(SessionEvent),
) -> SessionEnd {
    let started = Instant::now();
    let mut last_rx = Instant::now();
    let mut ping = interval(PING_INTERVAL);
    ping.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut presence_check = interval(PRESENCE_CHECK);
    presence_check.set_missed_tick_behavior(MissedTickBehavior::Delay);
    // Órdenes enviadas que esperan su `sys.result`, por id del mensaje.
    let mut pending: HashMap<u64, oneshot::Sender<OrderResult>> = HashMap::new();

    loop {
        tokio::select! {
            received = conn.recv() => {
                let envelope = match received {
                    Ok(envelope) => envelope,
                    Err(end) => return end.into(),
                };
                last_rx = Instant::now();
                let message = match Message::parse(&envelope) {
                    Ok(message) => message,
                    Err(error) => {
                        conn.close_with(reason::PROTOCOL_ERROR).await;
                        return SessionEnd::Protocol(error.to_string());
                    }
                };
                match message {
                    Message::Ping => {
                        if let Err(end) = conn.send(&Message::Pong, Some(envelope.id)).await {
                            return end.into();
                        }
                    }
                    Message::BatteryState(state) => emit(SessionEvent::Battery(state)),
                    Message::PresenceState(state) => emit(SessionEvent::Ble(state.ble)),
                    Message::Welcome(welcome) => emit(SessionEvent::Welcome(welcome)),
                    Message::Bye(bye) => return SessionEnd::PeerBye(bye.reason),
                    Message::PairRevoke => {
                        conn.close_with(reason::UNPAIRED).await;
                        return SessionEnd::Revoked;
                    }
                    Message::Result(_) => {
                        if let Some(reply) = envelope.re.and_then(|re| pending.remove(&re)) {
                            let _ = reply.send(order_result(envelope.body));
                        }
                    }
                    // La música, ya decodificada (la portada con sus colores) para la UI. Una
                    // portada dañada se descarta sin cortar la sesión.
                    Message::MediaState(state) => {
                        emit(SessionEvent::Media(MediaUpdate::state(*state)));
                    }
                    Message::MediaCover(cover) => {
                        if let Some(art) = Artwork::from_protocol(cover) {
                            emit(SessionEvent::Media(MediaUpdate::Cover(Box::new(art))));
                        }
                    }
                    Message::MediaActionIcon(icon) => {
                        if let Some(icon) = ActionIcon::from_protocol(icon) {
                            emit(SessionEvent::Media(MediaUpdate::Icon(Box::new(icon))));
                        }
                    }
                    other => {
                        if let Some(update) = notification_update(other) {
                            emit(SessionEvent::Notifications(update));
                        }
                        // Lo demás son eventos que esta versión no conoce.
                    }
                }
            }
            _ = ping.tick() => {
                if let Err(end) = conn.send(&Message::Ping, None).await {
                    return end.into();
                }
            }
            _ = sleep_until(last_rx + PEER_SILENCE_LIMIT) => {
                conn.close_with(reason::TIMEOUT).await;
                return SessionEnd::Silence;
            }
            _ = presence_check.tick(), if presence.is_some() => {
                if let Some(gate) = &presence {
                    let view = gate.board.view(&gate.fingerprint, now_window(), std::time::Instant::now());
                    if !view.fresh && started.elapsed() >= PRESENCE_GRACE {
                        conn.close_with(reason::PRESENCE_LOST).await;
                        return SessionEnd::PresenceLost;
                    }
                }
            }
            order = control.recv() => {
                return match order {
                    Some(Control::Order(order)) => {
                        // Las que ya nadie espera (se venció su plazo) no ocupan memoria.
                        pending.retain(|_, reply| !reply.is_closed());
                        match conn.send(&order.message, None).await {
                            Ok(id) => {
                                pending.insert(id, order.reply);
                                continue;
                            }
                            Err(end) => end.into(),
                        }
                    }
                    Some(Control::Revoke) => {
                        let _ = conn.send(&Message::PairRevoke, None).await;
                        conn.close_with(reason::UNPAIRED).await;
                        SessionEnd::LocalRevoke
                    }
                    Some(Control::Stop) | None => {
                        conn.close_with(reason::SHUTTING_DOWN).await;
                        SessionEnd::Stopped
                    }
                };
            }
        }
    }
}
