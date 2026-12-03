// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Presencia BLE: el token que el celular emite y lo que la PC concluye al verlo.
//!
//! - **Fresco:** token de la ventana actual o de la anterior (±1 por desfase de reloj). Es lo
//!   único que mantiene viva una sesión en modo Wi-Fi + Bluetooth.
//! - **Reconocido:** cualquier ventana de la última hora. Solo sirve para saber que el celular
//!   está cerca y reintentar la conexión; nunca autoriza nada.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use btleplug::api::{Central, CentralEvent, CentralState, Manager as _, ScanFilter};
use btleplug::platform::{Adapter, Manager};
use data_encoding::BASE64;
use futures_util::StreamExt;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::protocol::PRESENCE_WINDOW_SECS;

/// UUID del servicio de Kinlo en los anuncios BLE.
pub const SERVICE_UUID: Uuid = Uuid::from_u128(0xa6c3f1e2_5b7d_4e9a_8c21_3f6e0d9b4a17);
pub const TOKEN_BYTES: usize = 8;
/// Ventanas hacia atrás que cuentan como «reconocido»: una hora.
const RECOGNIZE_WINDOWS: u64 = 3600 / PRESENCE_WINDOW_SECS;
/// Haber reconocido al celular hace menos de esto basta para reintentar la conexión.
const RECOGNIZED_FOR: Duration = Duration::from_secs(60);
/// Sin adaptador (o apagado), se vuelve a buscar cada tanto.
const ADAPTER_RETRY: Duration = Duration::from_secs(60);

pub type PresenceKey = [u8; 32];

pub fn decode_key(base64: &str) -> Option<PresenceKey> {
    BASE64.decode(base64.as_bytes()).ok()?.try_into().ok()
}

/// Ventana de 30 s en la que cae `unix_secs`.
pub fn window_of(unix_secs: u64) -> u64 {
    unix_secs / PRESENCE_WINDOW_SECS
}

pub fn now_window() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    window_of(secs)
}

/// `HMAC-SHA256(llave, ventana en u64 big-endian)` recortado a 8 bytes.
pub fn token(key: &PresenceKey, window: u64) -> [u8; TOKEN_BYTES] {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key)
        .unwrap_or_else(|_| unreachable!("HMAC acepta cualquier largo de llave"));
    mac.update(&window.to_be_bytes());
    let full = mac.finalize().into_bytes();
    let mut out = [0u8; TOKEN_BYTES];
    out.copy_from_slice(&full[..TOKEN_BYTES]);
    out
}

/// Lo último que se supo de un celular por BLE.
#[derive(Debug, Clone, Copy)]
struct Sighting {
    window: u64,
    at: Instant,
}

/// Lo que la sesión necesita saber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresenceView {
    pub fresh: bool,
    pub recognized: bool,
}

struct KeyCache {
    key: PresenceKey,
    base_window: u64,
    tokens: HashMap<[u8; TOKEN_BYTES], u64>,
}

impl KeyCache {
    fn new(key: PresenceKey) -> Self {
        Self {
            key,
            base_window: 0,
            tokens: HashMap::new(),
        }
    }

    /// Ventana a la que pertenece el token, si es de esta llave y de la última hora.
    fn lookup(&mut self, token: &[u8], now: u64) -> Option<u64> {
        if self.base_window != now {
            self.tokens = (now.saturating_sub(RECOGNIZE_WINDOWS)..=now + 1)
                .map(|w| (self::token(&self.key, w), w))
                .collect();
            self.base_window = now;
        }
        self.tokens.get(token).copied()
    }
}

#[derive(Default)]
struct BoardState {
    adapter: bool,
    keys: HashMap<String, KeyCache>,
    sightings: HashMap<String, Sighting>,
}

/// Tablero compartido entre el escáner BLE y las sesiones.
#[derive(Clone)]
pub struct PresenceBoard {
    state: Arc<Mutex<BoardState>>,
    recognized: broadcast::Sender<String>,
}

impl Default for PresenceBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl PresenceBoard {
    pub fn new() -> Self {
        let (recognized, _) = broadcast::channel(16);
        Self {
            state: Arc::default(),
            recognized,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BoardState> {
        // Un pánico a la mitad no deja datos inconsistentes aquí: se sigue usando.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Avisa cada vez que un celular vuelve a verse cerca.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.recognized.subscribe()
    }

    pub fn adapter_available(&self) -> bool {
        self.lock().adapter
    }

    fn set_adapter(&self, available: bool) {
        self.lock().adapter = available;
    }

    /// Registra o renueva la llave de presencia de un celular.
    pub fn set_key(&self, fingerprint: &str, key: Option<PresenceKey>) {
        let mut state = self.lock();
        match key {
            Some(key) => {
                let changed = state.keys.get(fingerprint).is_none_or(|c| c.key != key);
                if changed {
                    state
                        .keys
                        .insert(fingerprint.to_owned(), KeyCache::new(key));
                }
            }
            None => {
                state.keys.remove(fingerprint);
                state.sightings.remove(fingerprint);
            }
        }
    }

    pub fn has_key(&self, fingerprint: &str) -> bool {
        self.lock().keys.contains_key(fingerprint)
    }

    /// Procesa un token visto en un anuncio.
    pub fn observe(&self, token: &[u8], now: u64, at: Instant) {
        let mut newly_recognized = Vec::new();
        {
            let mut state = self.lock();
            let BoardState {
                keys, sightings, ..
            } = &mut *state;
            for (fingerprint, cache) in keys.iter_mut() {
                let Some(window) = cache.lookup(token, now) else {
                    continue;
                };
                let previous = sightings.get(fingerprint).copied();
                let was_recognized = previous.is_some_and(|s| at - s.at < RECOGNIZED_FOR);
                // Nunca se retrocede a una ventana más vieja (anuncios repetidos o desordenados).
                let best = previous.map_or(window, |s| s.window.max(window));
                sightings.insert(fingerprint.clone(), Sighting { window: best, at });
                if !was_recognized {
                    newly_recognized.push(fingerprint.clone());
                }
            }
        }
        for fingerprint in newly_recognized {
            let _ = self.recognized.send(fingerprint);
        }
    }

    pub fn view(&self, fingerprint: &str, now: u64, at: Instant) -> PresenceView {
        let state = self.lock();
        let Some(sighting) = state.sightings.get(fingerprint) else {
            return PresenceView {
                fresh: false,
                recognized: false,
            };
        };
        PresenceView {
            fresh: sighting.window + 1 >= now && sighting.window <= now + 1,
            recognized: at.saturating_duration_since(sighting.at) < RECOGNIZED_FOR,
        }
    }
}

/// Escanea anuncios BLE mientras viva la app. Sin adaptador, reintenta cada minuto.
pub async fn run_scanner(board: PresenceBoard) {
    loop {
        match scan_once(&board).await {
            Ok(()) => log::info!("BLE: el escaneo terminó; se reintenta"),
            Err(error) => log::info!("BLE no disponible: {error}"),
        }
        board.set_adapter(false);
        tokio::time::sleep(ADAPTER_RETRY).await;
    }
}

async fn scan_once(board: &PresenceBoard) -> Result<(), btleplug::Error> {
    let manager = Manager::new().await?;
    let Some(adapter) = manager.adapters().await?.into_iter().next() else {
        return Ok(());
    };
    if adapter.adapter_state().await? != CentralState::PoweredOn {
        return Ok(());
    }
    let mut events = adapter.events().await?;
    // Sin filtro de servicio: el anuncio de Kinlo solo trae «service data» y algunos sistemas no
    // lo cuentan como servicio anunciado. Se filtra aquí por el UUID.
    adapter.start_scan(ScanFilter::default()).await?;
    board.set_adapter(true);
    log::info!("BLE: escaneando anuncios de Kinlo");
    while let Some(event) = events.next().await {
        match event {
            CentralEvent::ServiceDataAdvertisement { service_data, .. } => {
                if let Some(data) = service_data.get(&SERVICE_UUID) {
                    board.observe(data, now_window(), Instant::now());
                }
            }
            CentralEvent::StateUpdate(state) if state != CentralState::PoweredOn => break,
            _ => {}
        }
    }
    stop_scan(&adapter).await;
    Ok(())
}

async fn stop_scan(adapter: &Adapter) {
    if let Err(error) = adapter.stop_scan().await {
        log::info!("BLE: no se pudo detener el escaneo: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: PresenceKey = [3u8; 32];

    /// Vector compartido con la prueba de Android.
    #[test]
    fn token_matches_shared_vector() {
        assert_eq!(window_of(1_800_000_015), 60_000_000);
        let first = token(&KEY, 60_000_000);
        assert_eq!(first, [0x1b, 0xdd, 0x6d, 0xfa, 0x3a, 0x64, 0x0a, 0xe6]);
        assert_ne!(first, token(&KEY, 60_000_001));
        assert_eq!(first.len(), TOKEN_BYTES);
    }

    #[test]
    fn fresh_and_recognized_windows() {
        let board = PresenceBoard::new();
        board.set_key("cel", Some(KEY));
        let at = Instant::now();
        let now = 1_000;
        // Un token de hace 10 minutos: reconocido, pero no fresco.
        board.observe(&token(&KEY, now - 20), now, at);
        let view = board.view("cel", now, at);
        assert!(view.recognized && !view.fresh);
        // La ventana anterior todavía es fresca.
        board.observe(&token(&KEY, now - 1), now, at);
        assert!(board.view("cel", now, at).fresh);
        // Dos ventanas después ya no.
        assert!(!board.view("cel", now + 2, at).fresh);
    }

    #[test]
    fn foreign_and_ancient_tokens_are_ignored() {
        let board = PresenceBoard::new();
        board.set_key("cel", Some(KEY));
        let at = Instant::now();
        board.observe(&token(&[9u8; 32], 1_000), 1_000, at);
        board.observe(&token(&KEY, 1_000 - RECOGNIZE_WINDOWS - 1), 1_000, at);
        assert_eq!(
            board.view("cel", 1_000, at),
            PresenceView {
                fresh: false,
                recognized: false
            }
        );
    }

    #[test]
    fn recognition_is_announced_once_and_old_windows_never_win() {
        let board = PresenceBoard::new();
        let mut recognized = board.subscribe();
        board.set_key("cel", Some(KEY));
        let at = Instant::now();
        board.observe(&token(&KEY, 1_000), 1_000, at);
        board.observe(&token(&KEY, 999), 1_000, at);
        assert_eq!(recognized.try_recv().ok().as_deref(), Some("cel"));
        assert!(recognized.try_recv().is_err());
        assert!(board.view("cel", 1_001, at).fresh);
    }
}
