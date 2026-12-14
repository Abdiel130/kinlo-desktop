// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! El protocolo de Kinlo tal como lo define `protocol/PROTOCOL.md`: constantes, marcos y
//! mensajes. Aquí no hay red ni tiempos de espera; solo la forma de lo que viaja.

pub mod frame;
pub mod message;

use std::time::Duration;

/// Versión del protocolo que habla esta PC.
pub const PROTOCOL_VERSION: u32 = 1;
/// Puerto TCP preferido del celular y puerto UDP de descubrimiento.
pub const PHONE_PORT: u16 = 47820;
/// Cada cuánto la PC manda `sys.ping`.
pub const PING_INTERVAL: Duration = Duration::from_secs(10);
/// Sin recibir nada en este tiempo, la conexión se da por perdida.
pub const PEER_SILENCE_LIMIT: Duration = Duration::from_secs(30);
/// Plazo para el saludo y para cada paso del emparejamiento.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Plazo para que el celular responda una orden.
pub const ORDER_TIMEOUT: Duration = Duration::from_secs(8);
/// Ventana del token de presencia BLE, en segundos.
pub const PRESENCE_WINDOW_SECS: u64 = 30;

/// Motivos de `sys.bye`.
pub mod reason {
    pub const UNSUPPORTED_VERSION: &str = "unsupported_version";
    pub const SCAN_REQUIRED: &str = "scan_required";
    pub const NETWORK_NOT_ALLOWED: &str = "network_not_allowed";
    pub const UNPAIRED: &str = "unpaired";
    pub const SHUTTING_DOWN: &str = "shutting_down";
    pub const TIMEOUT: &str = "timeout";
    pub const PRESENCE_LOST: &str = "presence_lost";
    pub const PROTOCOL_ERROR: &str = "protocol_error";
}
