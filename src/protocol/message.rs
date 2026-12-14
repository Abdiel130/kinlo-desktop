// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Sobre y mensajes del protocolo.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

/// Lo que viaja en cada marco.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub re: Option<u64>,
    #[serde(default = "empty_body")]
    pub body: Value,
}

fn empty_body() -> Value {
    Value::Object(Map::new())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub protocol: u32,
    pub name: String,
    pub os: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresenceInfo {
    pub ble: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Welcome {
    pub protocol: u32,
    pub name: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub app_version: String,
    pub paired: bool,
    #[serde(default = "default_true")]
    pub auto_reconnect: bool,
    #[serde(default)]
    pub presence_key: Option<String>,
    #[serde(default)]
    pub presence: PresenceInfo,
    #[serde(default)]
    pub topics: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultBody {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bye {
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proof {
    pub proof: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryState {
    pub percent: u8,
    pub charging: bool,
}

// ── Notificaciones ──────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifMessage {
    pub sender: String,
    pub text: String,
    #[serde(default)]
    pub age_ms: u64,
    #[serde(default)]
    pub me: bool,
}

/// Una notificación del celular tal como viaja.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifItem {
    pub key: String,
    pub app: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub age_ms: u64,
    #[serde(default)]
    pub conversation: bool,
    #[serde(default)]
    pub can_reply: bool,
    /// PNG en base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default)]
    pub messages: Vec<NotifMessage>,
}

/// Una app del celular: nombre, ícono (PNG en base64) y color.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifApp {
    pub app: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifState {
    pub access: bool,
    #[serde(default)]
    pub items: Vec<NotifItem>,
    #[serde(default)]
    pub apps: Vec<NotifApp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifPosted {
    pub item: NotifItem,
    #[serde(default)]
    pub alert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub key: String,
    pub text: String,
}

// ── Mensajes ────────────────────────────────────────────────────────────────────────────────

/// Por dónde se puede mandar un mensaje nuevo desde el celular.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub id: String,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(default = "default_true")]
    pub ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactNumber {
    pub number: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub numbers: Vec<ContactNumber>,
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default)]
    pub direct: Vec<String>,
}

/// Respuesta de `contacts.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactBook {
    pub access: bool,
    pub channels: Vec<ChannelInfo>,
    pub items: Vec<ContactInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendMessage {
    pub channel: String,
    pub to: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Respuesta de `msg.send`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub delivery: String,
}

// ── Música ──────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaTrack {
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub duration_ms: u64,
    /// Id de la portada que llegó en `media.cover`.
    pub cover: Option<String>,
}

/// `media.state`: la foto completa de lo que suena en el celular.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MediaState {
    pub active: bool,
    pub app: Option<String>,
    pub app_name: Option<String>,
    pub track: Option<MediaTrack>,
    pub position_ms: u64,
    pub is_playing: bool,
    pub volume: u8,
    pub can_seek: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_like: bool,
    pub is_liked: Option<bool>,
}

/// `media.cover`: una portada en JPEG (base64).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaCover {
    pub id: String,
    pub image: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seek {
    pub position_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Volume {
    pub percent: u8,
}

/// Mensajes que esta PC entiende o envía.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Hello(Hello),
    Welcome(Welcome),
    Ping,
    Pong,
    Result(ResultBody),
    Bye(Bye),
    PairRequest(Proof),
    PairAccept(Proof),
    PairRevoke,
    PresenceState(PresenceInfo),
    BatteryState(BatteryState),
    NotifState(NotifState),
    NotifPosted(Box<NotifPosted>),
    NotifRemoved(Keys),
    NotifApp(NotifApp),
    NotifDismiss(Keys),
    NotifReply(Reply),
    ContactsList,
    MsgSend(SendMessage),
    MediaState(Box<MediaState>),
    MediaCover(MediaCover),
    MediaPlay,
    MediaPause,
    MediaNext,
    MediaPrevious,
    MediaSeek(Seek),
    MediaVolume(Volume),
    MediaLike,
    MediaUnlike,
    /// Un tipo que esta versión no conoce: se ignora o se responde `unknown_type`.
    Unknown(String),
}

impl Message {
    pub fn kind(&self) -> &str {
        match self {
            Self::Hello(_) => "sys.hello",
            Self::Welcome(_) => "sys.welcome",
            Self::Ping => "sys.ping",
            Self::Pong => "sys.pong",
            Self::Result(_) => "sys.result",
            Self::Bye(_) => "sys.bye",
            Self::PairRequest(_) => "pair.request",
            Self::PairAccept(_) => "pair.accept",
            Self::PairRevoke => "pair.revoke",
            Self::PresenceState(_) => "presence.state",
            Self::BatteryState(_) => "battery.state",
            Self::NotifState(_) => "notif.state",
            Self::NotifPosted(_) => "notif.posted",
            Self::NotifRemoved(_) => "notif.removed",
            Self::NotifApp(_) => "notif.app",
            Self::NotifDismiss(_) => "notif.dismiss",
            Self::NotifReply(_) => "notif.reply",
            Self::ContactsList => "contacts.list",
            Self::MsgSend(_) => "msg.send",
            Self::MediaState(_) => "media.state",
            Self::MediaCover(_) => "media.cover",
            Self::MediaPlay => "media.play",
            Self::MediaPause => "media.pause",
            Self::MediaNext => "media.next",
            Self::MediaPrevious => "media.previous",
            Self::MediaSeek(_) => "media.seek",
            Self::MediaVolume(_) => "media.volume",
            Self::MediaLike => "media.like",
            Self::MediaUnlike => "media.unlike",
            Self::Unknown(kind) => kind,
        }
    }

    pub fn bye(reason: &str) -> Self {
        Self::Bye(Bye {
            reason: reason.to_owned(),
        })
    }

    pub fn envelope(&self, id: u64, re: Option<u64>) -> Envelope {
        let body = match self {
            Self::Hello(body) => to_value(body),
            Self::Welcome(body) => to_value(body),
            Self::Result(body) => to_value(body),
            Self::Bye(body) => to_value(body),
            Self::PairRequest(body) | Self::PairAccept(body) => to_value(body),
            Self::PresenceState(body) => to_value(body),
            Self::BatteryState(body) => to_value(body),
            Self::NotifState(body) => to_value(body),
            Self::NotifPosted(body) => to_value(body),
            Self::NotifRemoved(body) | Self::NotifDismiss(body) => to_value(body),
            Self::NotifApp(body) => to_value(body),
            Self::NotifReply(body) => to_value(body),
            Self::MsgSend(body) => to_value(body),
            Self::MediaState(body) => to_value(body),
            Self::MediaCover(body) => to_value(body),
            Self::MediaSeek(body) => to_value(body),
            Self::MediaVolume(body) => to_value(body),
            Self::Ping
            | Self::Pong
            | Self::PairRevoke
            | Self::ContactsList
            | Self::MediaPlay
            | Self::MediaPause
            | Self::MediaNext
            | Self::MediaPrevious
            | Self::MediaLike
            | Self::MediaUnlike
            | Self::Unknown(_) => empty_body(),
        };
        Envelope {
            id,
            kind: self.kind().to_owned(),
            re,
            body,
        }
    }

    /// Interpreta un sobre. Un tipo conocido con cuerpo inválido es un error de protocolo.
    pub fn parse(envelope: &Envelope) -> Result<Self, serde_json::Error> {
        let body = &envelope.body;
        Ok(match envelope.kind.as_str() {
            "sys.hello" => Self::Hello(from_value(body)?),
            "sys.welcome" => Self::Welcome(from_value(body)?),
            "sys.ping" => Self::Ping,
            "sys.pong" => Self::Pong,
            "sys.result" => Self::Result(from_value(body)?),
            "sys.bye" => Self::Bye(from_value(body)?),
            "pair.request" => Self::PairRequest(from_value(body)?),
            "pair.accept" => Self::PairAccept(from_value(body)?),
            "pair.revoke" => Self::PairRevoke,
            "presence.state" => Self::PresenceState(from_value(body)?),
            "battery.state" => Self::BatteryState(from_value(body)?),
            "notif.state" => Self::NotifState(from_value(body)?),
            "notif.posted" => Self::NotifPosted(Box::new(from_value(body)?)),
            "notif.removed" => Self::NotifRemoved(from_value(body)?),
            "notif.app" => Self::NotifApp(from_value(body)?),
            "notif.dismiss" => Self::NotifDismiss(from_value(body)?),
            "notif.reply" => Self::NotifReply(from_value(body)?),
            "contacts.list" => Self::ContactsList,
            "msg.send" => Self::MsgSend(from_value(body)?),
            "media.state" => Self::MediaState(Box::new(from_value(body)?)),
            "media.cover" => Self::MediaCover(from_value(body)?),
            "media.play" => Self::MediaPlay,
            "media.pause" => Self::MediaPause,
            "media.next" => Self::MediaNext,
            "media.previous" => Self::MediaPrevious,
            "media.seek" => Self::MediaSeek(from_value(body)?),
            "media.volume" => Self::MediaVolume(from_value(body)?),
            "media.like" => Self::MediaLike,
            "media.unlike" => Self::MediaUnlike,
            other => Self::Unknown(other.to_owned()),
        })
    }
}

fn to_value<T: Serialize>(body: &T) -> Value {
    // Los cuerpos son structs simples: serializarlos no puede fallar.
    serde_json::to_value(body).unwrap_or_else(|_| empty_body())
}

fn from_value<T: DeserializeOwned>(body: &Value) -> Result<T, serde_json::Error> {
    T::deserialize(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_tolerates_missing_and_unknown_fields() {
        let envelope: Envelope = serde_json::from_str(
            r#"{"id":1,"type":"sys.welcome","body":{"protocol":1,"name":"Pixel","paired":true,"extra":5}}"#,
        )
        .expect("sobre");
        let Message::Welcome(welcome) = Message::parse(&envelope).expect("mensaje") else {
            panic!("debía ser welcome");
        };
        assert!(welcome.auto_reconnect);
        assert!(!welcome.presence.ble);
        assert!(welcome.topics.is_empty());
    }

    #[test]
    fn notifications_tolerate_missing_optional_fields() {
        let envelope: Envelope = serde_json::from_str(
            r#"{"id":4,"type":"notif.posted","body":{"item":{"key":"k","app":"com.whatsapp","title":"Ana","ageMs":1200},"alert":true,"nuevo":1}}"#,
        )
        .expect("sobre");
        let Message::NotifPosted(posted) = Message::parse(&envelope).expect("mensaje") else {
            panic!("debía ser notif.posted");
        };
        assert!(posted.alert);
        assert_eq!(posted.item.age_ms, 1200);
        assert!(posted.item.messages.is_empty());
        assert!(!posted.item.can_reply);
    }

    #[test]
    fn orders_travel_with_camel_case_bodies() {
        let send = Message::MsgSend(SendMessage {
            channel: "sms".into(),
            to: "+52".into(),
            text: "Hola".into(),
            name: None,
        });
        let json = serde_json::to_value(send.envelope(3, None)).expect("json");
        assert_eq!(
            json,
            serde_json::json!({"id":3,"type":"msg.send","body":{"channel":"sms","to":"+52","text":"Hola"}})
        );
        let book: ContactBook = serde_json::from_str(
            r#"{"ok":true,"access":true,"channels":[{"id":"sms","app":"x","name":"Mensajes","ready":false}],"items":[{"id":"1","name":"Ana","numbers":[{"number":"+52","kind":"mobile"}]}]}"#,
        )
        .expect("libreta");
        assert!(!book.channels[0].ready);
        assert_eq!(book.items[0].numbers[0].kind, "mobile");
    }

    #[test]
    fn unknown_types_are_kept_not_rejected() {
        let envelope: Envelope =
            serde_json::from_str(r#"{"id":9,"type":"media.queue","body":{"x":1}}"#).expect("sobre");
        assert_eq!(
            Message::parse(&envelope).expect("mensaje"),
            Message::Unknown("media.queue".into())
        );
    }

    #[test]
    fn media_state_tolerates_missing_fields() {
        let envelope: Envelope = serde_json::from_str(
            r#"{"id":5,"type":"media.state","body":{"active":true,"app":"com.spotify.music","track":{"title":"Luz","artists":["A"],"durationMs":221000,"cover":"ab12"},"positionMs":83000,"isPlaying":true,"volume":60,"canSeek":true}}"#,
        )
        .expect("sobre");
        let Message::MediaState(state) = Message::parse(&envelope).expect("mensaje") else {
            panic!("debía ser media.state");
        };
        let track = state.track.expect("canción");
        assert_eq!(track.cover.as_deref(), Some("ab12"));
        assert_eq!(track.album, "");
        assert!(state.can_seek && !state.can_next && !state.can_like);
        assert_eq!(state.is_liked, None);

        let idle: Envelope =
            serde_json::from_str(r#"{"id":6,"type":"media.state","body":{"active":false}}"#)
                .expect("sobre");
        let Message::MediaState(state) = Message::parse(&idle).expect("mensaje") else {
            panic!("debía ser media.state");
        };
        assert!(!state.active && state.track.is_none());
    }

    #[test]
    fn media_orders_travel_with_camel_case_bodies() {
        let seek = Message::MediaSeek(Seek { position_ms: 1200 });
        assert_eq!(
            serde_json::to_value(seek.envelope(4, None)).expect("json"),
            serde_json::json!({"id":4,"type":"media.seek","body":{"positionMs":1200}})
        );
        let next = serde_json::to_value(Message::MediaNext.envelope(5, None)).expect("json");
        assert_eq!(next["body"], serde_json::json!({}));
    }

    #[test]
    fn body_defaults_to_empty_object() {
        let envelope: Envelope =
            serde_json::from_str(r#"{"id":2,"type":"sys.pong","re":1}"#).expect("sobre sin body");
        assert_eq!(envelope.re, Some(1));
        assert_eq!(Message::parse(&envelope).expect("mensaje"), Message::Pong);
    }

    #[test]
    fn bad_body_of_known_type_is_an_error() {
        let envelope: Envelope =
            serde_json::from_str(r#"{"id":2,"type":"battery.state","body":{"percent":"x"}}"#)
                .expect("sobre");
        assert!(Message::parse(&envelope).is_err());
    }
}
