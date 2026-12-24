// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! La música del celular en la PC: lo que llega en `media.state`, `media.cover` y
//! `media.actionIcon`, más los motores puros de reloj, colores y letras.
//!
//! El celular solo avisa cuando algo cambia; entre un aviso y otro la posición se calcula aquí
//! con el reloj de esta PC ([`Song::position_at`]). Nada de la música se guarda en disco y todo
//! se borra al perder la sesión.

pub mod clock;
pub mod lyrics;
pub mod tint;

use std::time::Instant;

pub use clock::next_wakeup;
pub use lyrics::Lyrics;
pub use tint::palette;

use crate::notify::Picture;
use crate::protocol::message::{MediaActionIcon, MediaCover, MediaOutput, MediaState};

/// Duración a partir de la cual se muestran los saltos de ±15/30 s (20 minutos).
const LONG_FORM_MS: u64 = 20 * 60 * 1_000;

/// Paquetes o nombres típicos de apps de podcasts y audiolibros.
const PODCAST_HINTS: &[&str] = &[
    "podcast",
    "pocketcasts",
    "antennapod",
    "audible",
    "overcast",
    "castbox",
    "ivoox",
    "audiobook",
    "smart.audiobook",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeat {
    Off,
    One,
    All,
}

impl Repeat {
    pub fn from_protocol(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "one" => Some(Self::One),
            "all" => Some(Self::All),
            _ => None,
        }
    }

    pub fn as_protocol(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::One => "one",
            Self::All => "all",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    Speaker,
    Wired,
    Bluetooth,
    Cast,
    Other,
}

impl OutputKind {
    pub fn from_protocol(value: &str) -> Self {
        match value {
            "speaker" => Self::Speaker,
            "wired" => Self::Wired,
            "bluetooth" => Self::Bluetooth,
            "cast" => Self::Cast,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutput {
    pub kind: OutputKind,
    pub name: Option<String>,
}

impl AudioOutput {
    fn from_protocol(raw: MediaOutput) -> Self {
        Self {
            kind: OutputKind::from_protocol(&raw.kind),
            name: raw.name.filter(|s| !s.trim().is_empty()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaAction {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

/// Lo que suena en el celular.
#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    pub app: String,
    pub app_name: String,
    pub app_icon: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 0 si no se conoce (una transmisión en vivo).
    pub duration_ms: u64,
    /// Posición en el instante `at`.
    pub position_ms: u64,
    pub at: Instant,
    pub playing: bool,
    pub speed: f32,
    pub can_speed: bool,
    /// Volumen de música del celular, de 0 a 100.
    pub volume: u8,
    pub can_seek: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_like: bool,
    pub liked: Option<bool>,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub actions: Vec<MediaAction>,
    pub output: Option<AudioOutput>,
    pub has_queue: bool,
    pub sessions: u32,
    /// Id de la portada, si la canción trae.
    pub cover: Option<String>,
}

impl Song {
    /// `None` si el celular no tiene nada cargado.
    pub fn from_state(state: MediaState, now: Instant) -> Option<Self> {
        let track = state.track.filter(|_| state.active)?;
        let app = state.app.unwrap_or_default();
        let app_name = state
            .app_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| app.clone());
        let speed = if state.speed.is_finite() && state.speed > 0.05 {
            state.speed
        } else {
            1.0
        };
        Some(Self {
            app,
            app_name,
            app_icon: state.app_icon,
            title: track.title,
            artist: track.artists.join(", "),
            album: track.album,
            duration_ms: track.duration_ms,
            position_ms: track_position(state.position_ms, track.duration_ms),
            at: now,
            playing: state.is_playing,
            speed,
            can_speed: state.can_speed,
            volume: state.volume.min(100),
            can_seek: state.can_seek && track.duration_ms > 0,
            can_next: state.can_next,
            can_previous: state.can_previous,
            can_like: state.can_like,
            liked: state.is_liked,
            shuffle: state.shuffle,
            repeat: state.repeat.as_deref().and_then(Repeat::from_protocol),
            actions: state
                .actions
                .into_iter()
                .map(|a| MediaAction {
                    id: a.id,
                    name: a.name,
                    icon: a.icon,
                })
                .collect(),
            output: state.output.map(AudioOutput::from_protocol),
            has_queue: state.has_queue,
            sessions: state.sessions.max(1),
            cover: track.cover,
        })
    }

    /// Dónde va la canción en `now`: avanza sola según `speed` mientras suena y para al final.
    pub fn position_at(&self, now: Instant) -> u64 {
        let run = if self.playing {
            let elapsed = now.saturating_duration_since(self.at).as_millis();
            ((elapsed as f64) * f64::from(self.speed)).round() as u64
        } else {
            0
        };
        track_position(self.position_ms.saturating_add(run), self.duration_ms)
    }

    /// La misma canción, medida de nuevo en `now` (para cambiarle algo sin perder la cuenta).
    pub fn rebased(&self, now: Instant) -> Self {
        Self {
            position_ms: self.position_at(now),
            at: now,
            ..self.clone()
        }
    }

    /// Identificador estable de la pista para saber si cambió de canción (letras, temporizador).
    pub fn track_key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.app, self.title, self.artist, self.duration_ms
        )
    }

    /// Podcast o audiolibro: duración ≥ 20 min o app reconocida de podcasts.
    pub fn is_long_form(&self) -> bool {
        if self.duration_ms >= LONG_FORM_MS {
            return true;
        }
        let app_low = self.app.to_lowercase();
        let name_low = self.app_name.to_lowercase();
        PODCAST_HINTS
            .iter()
            .any(|hint| app_low.contains(hint) || name_low.contains(hint))
    }

    /// Texto para «Copiar»: «Título — Artista» (o solo título si no hay artista).
    pub fn copy_text(&self) -> String {
        if self.artist.trim().is_empty() {
            self.title.clone()
        } else {
            format!("{} — {}", self.title, self.artist)
        }
    }
}

fn track_position(position: u64, duration: u64) -> u64 {
    if duration > 0 {
        position.min(duration)
    } else {
        position
    }
}

/// Una portada decodificada con sus colores: tiñen el reproductor, el corazón y la Isla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artwork {
    pub id: String,
    pub picture: Picture,
    pub tint: (u8, u8, u8),
    pub tint_2: (u8, u8, u8),
}

impl Artwork {
    pub fn from_protocol(cover: MediaCover) -> Option<Self> {
        let picture = match Picture::from_base64_jpeg(&cover.image) {
            Ok(picture) => picture,
            Err(error) => {
                log::info!("portada descartada: {error}");
                return None;
            }
        };
        let (tint, tint_2) = palette(&picture.rgba);
        Some(Self {
            id: cover.id,
            picture,
            tint,
            tint_2,
        })
    }
}

/// Un ícono de app o de acción enviado por `media.actionIcon`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionIcon {
    pub id: String,
    pub picture: Picture,
}

impl ActionIcon {
    pub fn from_protocol(raw: MediaActionIcon) -> Option<Self> {
        let picture = match Picture::from_base64_png(&raw.image) {
            Ok(picture) => picture,
            Err(error) => {
                log::info!("ícono de música descartado: {error}");
                return None;
            }
        };
        Some(Self {
            id: raw.id,
            picture,
        })
    }
}

/// Lo que cambió en la música de un celular.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaUpdate {
    /// La foto completa; `None` si no suena nada.
    State(Option<Box<Song>>),
    Cover(Box<Artwork>),
    Icon(Box<ActionIcon>),
    /// Se perdió la sesión: no queda nada que mostrar.
    Gone,
}

impl MediaUpdate {
    pub fn state(state: MediaState) -> Self {
        Self::State(Song::from_state(state, Instant::now()).map(Box::new))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::protocol::message::MediaTrack;

    fn state() -> MediaState {
        MediaState {
            active: true,
            app: Some("com.spotify.music".into()),
            app_name: Some("Spotify".into()),
            track: Some(MediaTrack {
                title: "Luz de neón".into(),
                artists: vec!["Satélite Norte".into(), "Clara Vidal".into()],
                album: "Norte".into(),
                duration_ms: 200_000,
                cover: Some("ab12".into()),
            }),
            position_ms: 10_000,
            is_playing: true,
            speed: 1.0,
            volume: 60,
            can_seek: true,
            can_next: true,
            can_previous: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_song_moves_on_its_own_only_while_playing_and_respects_speed() {
        let at = Instant::now();
        let song = Song::from_state(state(), at).expect("canción");
        assert_eq!(song.artist, "Satélite Norte, Clara Vidal");
        assert_eq!(song.position_at(at + Duration::from_secs(5)), 15_000);
        assert_eq!(song.position_at(at + Duration::from_secs(900)), 200_000);
        let fast = Song {
            speed: 2.0,
            ..song.clone()
        };
        assert_eq!(fast.position_at(at + Duration::from_secs(5)), 20_000);
        let paused = Song {
            playing: false,
            ..song.clone()
        };
        assert_eq!(paused.position_at(at + Duration::from_secs(5)), 10_000);
        let later = song.rebased(at + Duration::from_secs(2));
        assert_eq!(later.position_ms, 12_000);
    }

    #[test]
    fn nothing_loaded_means_no_song_and_detects_long_form() {
        let mut idle = state();
        idle.active = false;
        assert!(Song::from_state(idle, Instant::now()).is_none());

        let mut live = state();
        live.track = live.track.map(|t| MediaTrack {
            duration_ms: 0,
            ..t
        });
        assert!(
            !Song::from_state(live, Instant::now())
                .expect("en vivo")
                .can_seek
        );

        let mut pod = state();
        pod.app = Some("au.com.shiftyjelly.pocketcasts".into());
        assert!(
            Song::from_state(pod, Instant::now())
                .expect("podcast")
                .is_long_form()
        );
    }
}
