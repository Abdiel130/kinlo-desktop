// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Lo que esta PC recuerda entre sesiones: los celulares vinculados y sus ajustes.
//!
//! Nunca se guarda estado del celular (canciones, batería…): eso vive solo en memoria mientras
//! hay sesión. Todo se escribe de forma atómica para que un corte no deje archivos a medias.

use std::fs;
use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::identity::Fingerprint;

const PHONES_FILE: &str = "phones.json";
const PLAYER_PREFS_FILE: &str = "player.json";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("no se encontró la carpeta de configuración del usuario")]
    NoConfigDir,
    #[error("no se pudo leer o escribir {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("el archivo {path} está dañado: {source}")]
    Corrupt {
        path: PathBuf,
        source: serde_json::Error,
    },
}

/// Cómo exige la PC que el celular esté cerca. Es un ajuste de cada celular.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceMode {
    /// Wi-Fi + Bluetooth si los dos lo tienen; si no, solo Wi-Fi.
    #[default]
    Auto,
    Wifi,
    WifiBle,
}

/// Ajustes de un celular vinculado. Nunca hay ajustes globales.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PhoneSettings {
    /// Barrer la subred como último recurso para encontrarlo.
    pub subnet_sweep: bool,
    pub presence: PresenceMode,
}

impl Default for PhoneSettings {
    fn default() -> Self {
        Self {
            subnet_sweep: true,
            presence: PresenceMode::Auto,
        }
    }
}

/// Un celular vinculado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedPhone {
    /// Huella en hex del certificado del celular.
    pub fingerprint: String,
    pub name: String,
    /// Última dirección donde respondió.
    #[serde(default)]
    pub last_endpoint: Option<SocketAddr>,
    /// Llave de presencia BLE en base64, tal como llegó en `sys.welcome`.
    #[serde(default)]
    pub presence_key: Option<String>,
    /// El celular emitía su token BLE en la última sesión.
    #[serde(default)]
    pub ble_capable: bool,
    /// Ajuste del celular para esta PC: si es `false`, cada sesión exige escanear el QR.
    #[serde(default = "default_true")]
    pub auto_reconnect: bool,
    #[serde(default)]
    pub settings: PhoneSettings,
}

fn default_true() -> bool {
    true
}

impl PairedPhone {
    pub fn new(fingerprint: Fingerprint, name: String) -> Self {
        Self {
            fingerprint: fingerprint.hex(),
            name,
            last_endpoint: None,
            presence_key: None,
            ble_capable: false,
            auto_reconnect: true,
            settings: PhoneSettings::default(),
        }
    }

    pub fn fp(&self) -> Option<Fingerprint> {
        Fingerprint::from_hex(&self.fingerprint)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Phones {
    pub phones: Vec<PairedPhone>,
    /// Huella del celular que la UI muestra al abrir.
    pub active: Option<String>,
}

impl Phones {
    pub fn get(&self, fingerprint: &str) -> Option<&PairedPhone> {
        self.phones.iter().find(|p| p.fingerprint == fingerprint)
    }

    pub fn get_mut(&mut self, fingerprint: &str) -> Option<&mut PairedPhone> {
        self.phones
            .iter_mut()
            .find(|p| p.fingerprint == fingerprint)
    }

    /// Agrega o reemplaza un celular, conservando sus ajustes si ya existía.
    pub fn upsert(&mut self, mut phone: PairedPhone) {
        match self.get_mut(&phone.fingerprint) {
            Some(existing) => {
                phone.settings = existing.settings.clone();
                *existing = phone;
            }
            None => self.phones.push(phone),
        }
    }

    pub fn remove(&mut self, fingerprint: &str) {
        self.phones.retain(|p| p.fingerprint != fingerprint);
        if self.active.as_deref() == Some(fingerprint) {
            self.active = self.phones.first().map(|p| p.fingerprint.clone());
        }
    }
}

/// Carpeta de datos de Kinlo en este usuario.
pub fn config_dir() -> Result<PathBuf, StoreError> {
    let dirs =
        directories::ProjectDirs::from("com", "mexadev", "kinlo").ok_or(StoreError::NoConfigDir)?;
    Ok(dirs.config_dir().to_path_buf())
}

pub fn load_phones(dir: &Path) -> Result<Phones, StoreError> {
    let path = dir.join(PHONES_FILE);
    let Some(bytes) = read_file(&path)? else {
        return Ok(Phones::default());
    };
    serde_json::from_slice(&bytes).map_err(|source| StoreError::Corrupt { path, source })
}

pub fn save_phones(dir: &Path, phones: &Phones) -> Result<(), StoreError> {
    let path = dir.join(PHONES_FILE);
    let bytes = serde_json::to_vec_pretty(phones).map_err(|source| StoreError::Corrupt {
        path: path.clone(),
        source,
    })?;
    // Las llaves de presencia viven aquí: también es privado.
    write_private(&path, &bytes)
}

/// Preferencias locales del reproductor en esta PC (sin contenido del celular).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerPrefs {
    /// Si el modo letra estaba encendido: se recuerda sin descargar nada hasta abrir el panel.
    pub lyrics_open: bool,
}

pub fn load_player_prefs(dir: &Path) -> Result<PlayerPrefs, StoreError> {
    let path = dir.join(PLAYER_PREFS_FILE);
    let Some(bytes) = read_file(&path)? else {
        return Ok(PlayerPrefs::default());
    };
    serde_json::from_slice(&bytes).map_err(|source| StoreError::Corrupt { path, source })
}

pub fn save_player_prefs(dir: &Path, prefs: &PlayerPrefs) -> Result<(), StoreError> {
    let path = dir.join(PLAYER_PREFS_FILE);
    let bytes = serde_json::to_vec_pretty(prefs).map_err(|source| StoreError::Corrupt {
        path: path.clone(),
        source,
    })?;
    write_private(&path, &bytes)
}

/// Lee un archivo; `None` si no existe.
pub fn read_file(path: &Path) -> Result<Option<Vec<u8>>, StoreError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(StoreError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Escribe de forma atómica (archivo temporal + renombrar), legible solo por el usuario.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let io_error = |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    let temp = path.with_extension("tmp");
    let mut file = open_private(&temp).map_err(io_error)?;
    file.write_all(bytes).map_err(io_error)?;
    file.sync_all().map_err(io_error)?;
    drop(file);
    fs::rename(&temp, path).map_err(io_error)
}

#[cfg(unix)]
fn open_private(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

// En Windows la carpeta del perfil ya es solo del usuario.
#[cfg(not(unix))]
fn open_private(path: &Path) -> io::Result<fs::File> {
    fs::File::create(path)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Carpeta temporal única por prueba.
    pub fn temp_dir(name: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("kinlo-test-{name}-{unique}"));
        fs::create_dir_all(&dir).expect("carpeta temporal");
        dir
    }

    #[test]
    fn phones_round_trip_and_keep_settings_on_upsert() {
        let dir = temp_dir("phones");
        let fp = Fingerprint::of_cert(b"cel");
        let mut phones = Phones::default();
        let mut phone = PairedPhone::new(fp, "Pixel".into());
        phone.settings.subnet_sweep = false;
        phones.upsert(phone);
        // Volver a vincular no pisa los ajustes que ya tenía.
        phones.upsert(PairedPhone::new(fp, "Pixel 8".into()));
        save_phones(&dir, &phones).expect("guardar");
        let loaded = load_phones(&dir).expect("cargar");
        assert_eq!(loaded.phones.len(), 1);
        assert_eq!(loaded.phones[0].name, "Pixel 8");
        assert!(!loaded.phones[0].settings.subnet_sweep);
    }

    #[test]
    fn missing_file_is_empty_and_old_files_get_defaults() {
        let dir = temp_dir("defaults");
        assert_eq!(load_phones(&dir).expect("vacío"), Phones::default());
        fs::write(
            dir.join(PHONES_FILE),
            r#"{"phones":[{"fingerprint":"ab","name":"X"}]}"#,
        )
        .expect("escribir");
        let loaded = load_phones(&dir).expect("cargar");
        assert!(loaded.phones[0].settings.subnet_sweep);
        assert!(loaded.phones[0].auto_reconnect);
    }

    #[test]
    fn removing_the_active_phone_picks_another() {
        let mut phones = Phones::default();
        phones.upsert(PairedPhone::new(Fingerprint::of_cert(b"a"), "A".into()));
        phones.upsert(PairedPhone::new(Fingerprint::of_cert(b"b"), "B".into()));
        let first = phones.phones[0].fingerprint.clone();
        phones.active = Some(first.clone());
        phones.remove(&first);
        assert_eq!(
            phones.active.as_deref(),
            Some(phones.phones[0].fingerprint.as_str())
        );
    }
}
