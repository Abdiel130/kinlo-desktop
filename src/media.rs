// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! La música del celular en la PC: lo que llega en `media.state` y `media.cover`, ya listo para
//! la UI.
//!
//! El celular solo avisa cuando algo cambia; entre un aviso y otro la posición se calcula aquí
//! con el reloj de esta PC ([`Song::position_at`]). Nada se guarda en disco y todo se borra al
//! perder la sesión.

use std::time::{Duration, Instant};

use crate::notify::Picture;
use crate::protocol::message::{MediaCover, MediaState};

/// Lo que suena en el celular.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 0 si no se conoce (una transmisión en vivo).
    pub duration_ms: u64,
    /// Posición en el instante `at`.
    pub position_ms: u64,
    pub at: Instant,
    pub playing: bool,
    /// Volumen de música del celular, de 0 a 100.
    pub volume: u8,
    pub can_seek: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_like: bool,
    pub liked: Option<bool>,
    /// Id de la portada, si la canción trae.
    pub cover: Option<String>,
}

impl Song {
    /// `None` si el celular no tiene nada cargado.
    pub fn from_state(state: MediaState, now: Instant) -> Option<Self> {
        let track = state.track.filter(|_| state.active)?;
        Some(Self {
            app: state.app.unwrap_or_default(),
            title: track.title,
            artist: track.artists.join(", "),
            album: track.album,
            duration_ms: track.duration_ms,
            position_ms: track_position(state.position_ms, track.duration_ms),
            at: now,
            playing: state.is_playing,
            volume: state.volume.min(100),
            can_seek: state.can_seek && track.duration_ms > 0,
            can_next: state.can_next,
            can_previous: state.can_previous,
            can_like: state.can_like,
            liked: state.is_liked,
            cover: track.cover,
        })
    }

    /// Dónde va la canción en `now`: avanza sola mientras suena y se detiene al final.
    pub fn position_at(&self, now: Instant) -> u64 {
        let run = if self.playing {
            u64::try_from(now.saturating_duration_since(self.at).as_millis()).unwrap_or(u64::MAX)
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

/// Lo que cambió en la música de un celular.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaUpdate {
    /// La foto completa; `None` si no suena nada.
    State(Option<Box<Song>>),
    Cover(Box<Artwork>),
    /// Se perdió la sesión: no queda nada que mostrar.
    Gone,
}

impl MediaUpdate {
    pub fn state(state: MediaState) -> Self {
        Self::State(Song::from_state(state, Instant::now()).map(Box::new))
    }
}

// ── Colores de la portada ──────────────────────────────────────────────────────────────────

/// Tonos en que se reparte el círculo de color.
const HUES: usize = 12;
/// Debajo de esta saturación un pixel cuenta como gris: no decide el color.
const MIN_CHROMA: u8 = 36;
/// Fracción mínima de color para que la portada no se trate como gris.
const MIN_COLORFUL: f32 = 0.04;
/// Pixeles que se miran como mucho: más no cambia el resultado.
const SAMPLES: usize = 4096;

/// Los dos colores que mejor cuentan la portada: el que más domina y otro de un tono distinto,
/// para el degradado. Siempre legibles sobre el tema: ni casi negros ni casi blancos.
pub fn palette(rgba: &[u8]) -> ((u8, u8, u8), (u8, u8, u8)) {
    let pixels = rgba.len() / 4;
    let step = (pixels / SAMPLES).max(1);
    // Suma de color pesada por saturación, por tono.
    let mut bins = [[0f64; 4]; HUES];
    let mut gray = [0f64; 4];
    for pixel in rgba.chunks_exact(4).step_by(step) {
        let (r, g, b) = (pixel[0], pixel[1], pixel[2]);
        let chroma = r.max(g).max(b) - r.min(g).min(b);
        if chroma < MIN_CHROMA {
            add(&mut gray, (r, g, b), 1.0);
            continue;
        }
        let bin = (hue(r, g, b) / 360.0 * HUES as f32) as usize % HUES;
        add(&mut bins[bin], (r, g, b), f64::from(chroma));
    }
    let colorful: f64 = bins.iter().map(|b| b[3]).sum();
    let sampled = (pixels / step).max(1) as f64;
    if colorful / 255.0 < sampled * f64::from(MIN_COLORFUL) {
        // Portada en grises: un tono neutro y su versión más oscura.
        let base = average(&gray).unwrap_or((128, 128, 128));
        return (readable(base), readable(shade(base, 0.55)));
    }
    let mut order: Vec<usize> = (0..HUES).collect();
    order.sort_by(|a, b| bins[*b][3].total_cmp(&bins[*a][3]));
    let first = order[0];
    let tint = average(&bins[first]).unwrap_or((128, 128, 128));
    // El segundo, a por lo menos dos tonos de distancia y con algo de peso.
    let second = order[1..].iter().find(|&&i| {
        let gap = first.abs_diff(i).min(HUES - first.abs_diff(i));
        gap >= 2 && bins[i][3] >= bins[first][3] * 0.08
    });
    let tint_2 = second
        .and_then(|&i| average(&bins[i]))
        .unwrap_or_else(|| shade(tint, 0.6));
    (readable(tint), readable(tint_2))
}

fn add(sum: &mut [f64; 4], (r, g, b): (u8, u8, u8), weight: f64) {
    sum[0] += f64::from(r) * weight;
    sum[1] += f64::from(g) * weight;
    sum[2] += f64::from(b) * weight;
    sum[3] += weight;
}

fn average(sum: &[f64; 4]) -> Option<(u8, u8, u8)> {
    (sum[3] > 0.0).then(|| {
        let c = |v: f64| (v / sum[3]).round().clamp(0.0, 255.0) as u8;
        (c(sum[0]), c(sum[1]), c(sum[2]))
    })
}

fn shade((r, g, b): (u8, u8, u8), factor: f32) -> (u8, u8, u8) {
    let s = |v: u8| (f32::from(v) * factor).round() as u8;
    (s(r), s(g), s(b))
}

fn hue(r: u8, g: u8, b: u8) -> f32 {
    let (h, _, _) = to_hsl((r, g, b));
    h
}

/// Luminosidad acotada: el color debe verse como color en modo claro y en oscuro.
fn readable(color: (u8, u8, u8)) -> (u8, u8, u8) {
    let (h, s, l) = to_hsl(color);
    from_hsl(h, s.min(0.9), l.clamp(0.42, 0.68))
}

fn to_hsl((r, g, b): (u8, u8, u8)) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d <= f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, s.clamp(0.0, 1.0), l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

/// Cuánto falta para que el segundo que se muestra cambie: así el reloj de la UI despierta
/// justo cuando hay algo nuevo que pintar y no antes.
pub fn until_next_second(position_ms: u64) -> Duration {
    Duration::from_millis(1_000 - position_ms % 1_000)
}

#[cfg(test)]
mod tests {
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
            volume: 60,
            can_seek: true,
            can_next: true,
            can_previous: true,
            can_like: false,
            is_liked: None,
        }
    }

    #[test]
    fn the_song_moves_on_its_own_only_while_playing() {
        let at = Instant::now();
        let song = Song::from_state(state(), at).expect("canción");
        assert_eq!(song.artist, "Satélite Norte, Clara Vidal");
        assert_eq!(song.position_at(at + Duration::from_secs(5)), 15_000);
        assert_eq!(song.position_at(at + Duration::from_secs(900)), 200_000);
        let paused = Song {
            playing: false,
            ..song.clone()
        };
        assert_eq!(paused.position_at(at + Duration::from_secs(5)), 10_000);
        let later = song.rebased(at + Duration::from_secs(2));
        assert_eq!(later.position_ms, 12_000);
    }

    #[test]
    fn nothing_loaded_means_no_song() {
        let mut idle = state();
        idle.active = false;
        assert!(Song::from_state(idle, Instant::now()).is_none());
        let mut live = state();
        live.track = live.track.map(|t| MediaTrack {
            duration_ms: 0,
            ..t
        });
        // Una transmisión en vivo no se puede adelantar.
        assert!(
            !Song::from_state(live, Instant::now())
                .expect("en vivo")
                .can_seek
        );
    }

    #[test]
    fn the_palette_finds_the_two_main_colors() {
        // Mitad rojo y mitad azul.
        let mut rgba = Vec::new();
        for i in 0..64 {
            let pixel = if i < 40 {
                [220, 30, 40, 255]
            } else {
                [30, 60, 220, 255]
            };
            rgba.extend_from_slice(&pixel);
        }
        let (tint, tint_2) = palette(&rgba);
        assert!(tint.0 > tint.2, "el rojo domina: {tint:?}");
        assert!(tint_2.2 > tint_2.0, "el segundo es azul: {tint_2:?}");
    }

    #[test]
    fn gray_or_dark_covers_still_give_readable_tints() {
        let black = [0u8, 0, 0, 255].repeat(64);
        let (tint, tint_2) = palette(&black);
        let (_, _, l) = to_hsl(tint);
        assert!(l >= 0.41, "{tint:?}");
        assert_eq!(to_hsl(tint_2).1, 0.0);
    }

    #[test]
    fn the_clock_wakes_up_when_the_second_changes() {
        assert_eq!(until_next_second(83_250), Duration::from_millis(750));
        assert_eq!(until_next_second(0), Duration::from_millis(1_000));
    }
}
