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
            Self::Ping | Self::Pong | Self::PairRevoke | Self::Unknown(_) => empty_body(),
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
    fn unknown_types_are_kept_not_rejected() {
        let envelope: Envelope =
            serde_json::from_str(r#"{"id":9,"type":"media.state","body":{"x":1}}"#).expect("sobre");
        assert_eq!(
            Message::parse(&envelope).expect("mensaje"),
            Message::Unknown("media.state".into())
        );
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
