// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! El reproductor en la UI: lo que suena en el celular activo, tanto en el flotante como en el
//! reproductor completo.
//!
//! Vive en el hilo de la UI. Un solo temporizador despierta justo cuando cambia el segundo o la
//! línea de la letra, nunca por cuadro. Con el completo cerrado no existe trabajo extra: ni
//! portada grande, ni cola, ni letra. La letra solo se pide mientras su panel está visible y las
//! respuestas tardías se descartan.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{
    Color, ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode,
    VecModel,
};

use super::island::IslandQueue;
use super::sleep_timer::SleepTimer;
use crate::link::{Command, LinkHandle, OrderResult, PhoneStatus, PhoneView};
use crate::media::{Artwork, Lyrics, MediaUpdate, OutputKind, Repeat, Song, next_wakeup};
use crate::notify::Picture;
use crate::protocol::message::{
    Delivery, MediaActionInvoke, MediaCoverRequest, MediaCoverResult, MediaLyricsResult,
    MediaQueueResult, MediaRepeat, MediaSessionsResult, MediaShuffle, MediaSkipTo, MediaSpeed,
    MediaUse, Message, Seek, Volume,
};
use crate::store::{self, PlayerPrefs};
use crate::system;
use crate::{
    ActivityKind, AppWindow, AudioOutputKind, IslandActivity, LyricRow, LyricsState, LyricsStatus,
    MediaActionItem, MediaSessionItem, NowPlaying, QueueTrack, RepeatMode,
};

/// Colores mientras la canción no trae portada: los de la identidad, neutros.
const NO_ART_TINT: (u8, u8, u8) = (0x9A, 0x9D, 0xA8);
const NO_ART_TINT_2: (u8, u8, u8) = (0x5C, 0x60, 0x6B);
/// Tras mover el volumen aquí, lo que el celular reporta se ignora este rato: así sus avisos
/// atrasados no regresan la barra a medio gesto.
const VOLUME_HOLD: Duration = Duration::from_millis(900);
/// «Anterior» reinicia la canción si ya avanzó esto (como en el celular).
const RESTART_AFTER_MS: u64 = 3_000;
/// Cuántas canciones se muestran en «Sigue».
const UP_NEXT_LIMIT: usize = 3;

thread_local! {
    static PLAYER: RefCell<Option<Rc<RefCell<Player>>>> = const { RefCell::new(None) };
}

/// Corre `f` con el reproductor, si existe y no está ocupado.
pub fn with_player<R>(f: impl FnOnce(&mut Player) -> R) -> Option<R> {
    let player = PLAYER.with(|cell| cell.borrow().clone())?;
    let mut player = player.try_borrow_mut().ok()?;
    Some(f(&mut player))
}

/// Suelta el reproductor al cerrar la ventana.
pub fn release() {
    let player = PLAYER.with(|cell| cell.borrow_mut().take());
    drop(player);
}

/// Lo que se sabe de la música de un celular.
#[derive(Default)]
struct Music {
    song: Option<Song>,
    artwork: Option<Artwork>,
    icons: HashMap<String, Picture>,
}

/// Qué hacer cuando responde una orden.
enum Pending {
    Control {
        phone: String,
        restore: Option<Box<Song>>,
        volume: bool,
    },
    LargeCover {
        phone: String,
        cover_id: String,
    },
    Queue {
        phone: String,
    },
    Sessions {
        phone: String,
    },
    OpenApp {
        app_name: String,
        tint: (u8, u8, u8),
    },
    Lyrics {
        phone: String,
        track_key: String,
    },
}

pub struct Player {
    window: slint::Weak<AppWindow>,
    link: Option<LinkHandle>,
    island: Rc<RefCell<IslandQueue>>,
    music: HashMap<String, Music>,
    active: Option<String>,
    connected: bool,
    orders: HashMap<u64, Pending>,
    /// Portada pequeña convertida para Slint, por id.
    image: RefCell<Option<(String, Image)>>,
    /// Íconos de apps/acciones convertidos para Slint.
    icon_images: RefCell<HashMap<String, Image>>,
    /// Un solo reloj: despierta al cambiar el segundo o la línea de la letra.
    clock: Timer,
    /// Volumen: uno en camino como mucho; el último pedido espera su turno.
    volume_in_flight: bool,
    volume_wanted: Option<u8>,
    volume_hold: Option<Instant>,

    // ── Reproductor completo (solo existe mientras está abierto) ───────────────────────────
    full_open: bool,
    /// Preferencia del modo letra (persistida en disco; no descarga nada si está cerrado).
    lyrics_pref: bool,
    /// Portada grande (hasta 640 px), soltada al cerrar el completo.
    large_art: Option<(String, Image)>,
    large_cover_in_flight: Option<String>,
    /// Letra actual (solo con el panel visible).
    lyrics: Lyrics,
    lyrics_status: LyricsStatus,
    lyrics_track_key: Option<String>,
    lyrics_ticket: Option<u64>,
    /// Próximas canciones de la cola.
    queue: Vec<(i64, String, String)>,
    queue_track_key: Option<String>,
    /// Apps con sesión activa (al abrir el selector).
    sessions: Vec<MediaSessionItem>,
    /// Temporizador de pausa contado en esta PC.
    sleep: SleepTimer,
    /// Último `track_key` publicado, para notar cambios de canción.
    last_track_key: Option<String>,
}

pub fn attach(window: &AppWindow, island: Rc<RefCell<IslandQueue>>) -> Rc<RefCell<Player>> {
    let prefs = store::config_dir()
        .and_then(|dir| store::load_player_prefs(&dir))
        .unwrap_or_default();
    let player = Rc::new(RefCell::new(Player {
        window: window.as_weak(),
        link: None,
        island,
        music: HashMap::new(),
        active: None,
        connected: false,
        orders: HashMap::new(),
        image: RefCell::new(None),
        icon_images: RefCell::new(HashMap::new()),
        clock: Timer::default(),
        volume_in_flight: false,
        volume_wanted: None,
        volume_hold: None,
        full_open: false,
        lyrics_pref: prefs.lyrics_open,
        large_art: None,
        large_cover_in_flight: None,
        lyrics: Lyrics::None,
        lyrics_status: LyricsStatus::Idle,
        lyrics_track_key: None,
        lyrics_ticket: None,
        queue: Vec::new(),
        queue_track_key: None,
        sessions: Vec::new(),
        sleep: SleepTimer::default(),
        last_track_key: None,
    }));
    PLAYER.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&player)));
    window.set_media_lyrics_enabled(prefs.lyrics_open);
    wire(window);
    player.borrow().publish();
    player
}

fn wire(window: &AppWindow) {
    window.on_media_toggle(|| {
        with_player(Player::toggle);
    });
    window.on_media_next(|| {
        with_player(|p| p.skip(Message::MediaNext));
    });
    window.on_media_previous(|| {
        with_player(Player::previous);
    });
    window.on_media_like(|| {
        with_player(Player::like);
    });
    window.on_media_seek(|fraction| {
        with_player(|p| p.seek(fraction));
    });
    window.on_media_seek_ms(|ms| {
        with_player(|p| p.seek_ms(ms));
    });
    window.on_media_jump(|delta_ms| {
        with_player(|p| p.jump(delta_ms));
    });
    window.on_media_volume(|percent| {
        with_player(|p| p.volume(percent));
    });
    window.on_media_full_open(|open| {
        with_player(|p| p.set_full_open(open));
    });
    window.on_media_toggle_lyrics(|| {
        with_player(Player::toggle_lyrics);
    });
    window.on_media_action(|id| {
        with_player(|p| p.invoke_action(id.as_str()));
    });
    window.on_media_toggle_shuffle(|| {
        with_player(Player::toggle_shuffle);
    });
    window.on_media_cycle_repeat(|| {
        with_player(Player::cycle_repeat);
    });
    window.on_media_set_speed(|rate| {
        with_player(|p| p.set_speed(rate));
    });
    window.on_media_skip_to(|id| {
        with_player(|p| p.skip_to_queue(id.as_str()));
    });
    window.on_media_load_sessions(|| {
        with_player(Player::load_sessions);
    });
    window.on_media_use_session(|app| {
        with_player(|p| p.use_session(app.as_str()));
    });
    window.on_media_copy(|| {
        with_player(Player::copy_track);
    });
    window.on_media_open_app(|| {
        with_player(Player::open_app);
    });
    window.on_media_set_sleep_timer(|choice| {
        with_player(|p| p.set_sleep_timer(choice.as_str()));
    });
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(r, g, b)
}

fn ms(value: u64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

fn picture_to_image(picture: &Picture) -> Image {
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        &picture.rgba,
        picture.width,
        picture.height,
    );
    Image::from_rgba8(buffer)
}

impl Player {
    pub fn set_link(&mut self, link: LinkHandle) {
        self.link = Some(link);
    }

    pub fn set_phones(&mut self, phones: &[PhoneView], active: Option<&str>) {
        let was_connected = self.connected;
        let had_song = self.current().is_some();
        self.active = active.map(str::to_owned);
        self.connected = active
            .and_then(|fp| phones.iter().find(|p| p.fingerprint == fp))
            .is_some_and(|p| p.status == PhoneStatus::Connected);
        // Lo de celulares que ya no están vinculados no se guarda.
        self.music
            .retain(|fp, _| phones.iter().any(|p| &p.fingerprint == fp));
        if !self.connected {
            self.sleep.cancel();
            self.publish_sleep();
            if self.full_open && was_connected && had_song {
                self.close_because("offline");
            } else if self.full_open {
                self.set_full_open(false);
            }
        }
        self.publish();
    }

    pub fn on_media(&mut self, phone: &str, update: MediaUpdate) {
        let is_active = self.active.as_deref() == Some(phone);
        match update {
            MediaUpdate::Gone => {
                self.music.remove(phone);
                if is_active {
                    self.sleep.cancel();
                    self.publish_sleep();
                    if self.full_open {
                        self.close_because("offline");
                    }
                }
            }
            MediaUpdate::Cover(art) => {
                self.music.entry(phone.to_owned()).or_default().artwork = Some(*art);
            }
            MediaUpdate::Icon(icon) => {
                self.icon_images.borrow_mut().remove(&icon.id);
                self.music
                    .entry(phone.to_owned())
                    .or_default()
                    .icons
                    .insert(icon.id, icon.picture);
            }
            MediaUpdate::State(song) => {
                let hold = self.holding_volume() && is_active;
                let music = self.music.entry(phone.to_owned()).or_default();
                let mut song = song.map(|s| *s);
                if let (true, Some(new), Some(old)) = (hold, song.as_mut(), music.song.as_ref()) {
                    new.volume = old.volume;
                }
                music.song = song;
                if is_active {
                    self.handle_active_change();
                }
            }
        }
        self.publish();
    }

    /// Si la respuesta es de una orden del reproductor, la atiende y devuelve `true`.
    pub fn order_done(&mut self, ticket: u64, result: &OrderResult) -> bool {
        let Some(pending) = self.orders.remove(&ticket) else {
            return false;
        };
        match pending {
            Pending::Control {
                phone,
                restore,
                volume,
            } => {
                if volume {
                    self.volume_in_flight = false;
                    if let Some(next) = self.volume_wanted.take() {
                        self.send_volume(next);
                    }
                }
                if let Err(error) = result {
                    log::info!("la orden de música no se cumplió: {error}");
                    if let (Some(restore), Some(music)) = (restore, self.music.get_mut(&phone)) {
                        music.song = Some(restore.rebased(Instant::now()));
                        self.publish();
                    }
                }
            }
            Pending::LargeCover { phone, cover_id } => {
                if self.large_cover_in_flight.as_deref() == Some(cover_id.as_str()) {
                    self.large_cover_in_flight = None;
                }
                if !self.full_open || self.active.as_deref() != Some(phone.as_str()) {
                    return true;
                }
                let Ok(value) = result else { return true };
                let Ok(cover) = serde_json::from_value::<MediaCoverResult>(value.clone()) else {
                    return true;
                };
                if cover.id != cover_id {
                    return true;
                }
                if let Ok(picture) = Picture::from_base64_jpeg(&cover.image) {
                    self.large_art = Some((cover.id, picture_to_image(&picture)));
                    self.publish();
                }
            }
            Pending::Queue { phone } => {
                if !self.full_open || self.active.as_deref() != Some(phone.as_str()) {
                    return true;
                }
                if let Ok(value) = result
                    && let Ok(parsed) = serde_json::from_value::<MediaQueueResult>(value.clone())
                {
                    self.queue = parsed
                        .items
                        .into_iter()
                        .take(UP_NEXT_LIMIT)
                        .map(|item| (item.id, item.title, item.artist))
                        .collect();
                    self.publish_queue();
                }
            }
            Pending::Sessions { phone } => {
                if !self.full_open || self.active.as_deref() != Some(phone.as_str()) {
                    return true;
                }
                if let Ok(value) = result
                    && let Ok(parsed) = serde_json::from_value::<MediaSessionsResult>(value.clone())
                {
                    self.sessions = parsed
                        .items
                        .into_iter()
                        .map(|s| {
                            let icon = s
                                .icon
                                .as_deref()
                                .and_then(|b64| Picture::from_base64_png(b64).ok())
                                .map(|p| picture_to_image(&p))
                                .unwrap_or_default();
                            MediaSessionItem {
                                app: s.app.into(),
                                app_name: s.app_name.into(),
                                title: s.title.into(),
                                artist: s.artist.into(),
                                playing: s.is_playing,
                                active: s.active,
                                icon,
                            }
                        })
                        .collect();
                    self.publish_sessions();
                }
            }
            Pending::OpenApp { app_name, tint } => {
                if let Ok(value) = result
                    && let Ok(delivery) = serde_json::from_value::<Delivery>(value.clone())
                {
                    self.announce_music(&app_name, &delivery.delivery, tint);
                }
            }
            Pending::Lyrics { phone, track_key } => {
                // Descarta respuestas tardías si se cerró el panel o cambió de canción.
                if self.lyrics_ticket != Some(ticket)
                    || !self.lyrics_visible()
                    || self.active.as_deref() != Some(phone.as_str())
                    || self.current().map(|(_, s)| s.track_key()).as_deref()
                        != Some(track_key.as_str())
                {
                    return true;
                }
                self.lyrics_ticket = None;
                match result
                    .as_ref()
                    .ok()
                    .and_then(|v| serde_json::from_value::<MediaLyricsResult>(v.clone()).ok())
                {
                    Some(body) => {
                        let parsed =
                            Lyrics::from_raw(&body.kind, body.text.as_deref(), body.source);
                        self.lyrics_status = match &parsed {
                            Lyrics::Synced { .. } => LyricsStatus::Synced,
                            Lyrics::Plain { .. } => LyricsStatus::Plain,
                            Lyrics::Instrumental { .. } => LyricsStatus::Instrumental,
                            Lyrics::None => LyricsStatus::None,
                        };
                        self.lyrics = parsed;
                    }
                    None => {
                        self.lyrics = Lyrics::None;
                        self.lyrics_status = LyricsStatus::None;
                    }
                }
                self.lyrics_track_key = Some(track_key);
                self.publish_lyrics();
                self.reschedule();
            }
        }
        true
    }

    // ── Reproductor completo y modo letra ──────────────────────────────────────────────────

    fn lyrics_visible(&self) -> bool {
        self.full_open && self.lyrics_pref
    }

    fn set_full_open(&mut self, open: bool) {
        if self.full_open == open {
            return;
        }
        if open && self.current().is_none() {
            return;
        }
        self.full_open = open;
        if let Some(window) = self.window.upgrade() {
            window.set_full_player_open(open);
        }
        if open {
            self.request_extras_if_needed();
            if self.lyrics_visible() {
                self.request_lyrics_if_needed();
            }
        } else {
            self.release_full_extras();
        }
        self.publish();
    }

    fn toggle_lyrics(&mut self) {
        self.lyrics_pref = !self.lyrics_pref;
        if let Some(window) = self.window.upgrade() {
            window.set_media_lyrics_enabled(self.lyrics_pref);
        }
        if let Ok(dir) = store::config_dir()
            && let Err(error) = store::save_player_prefs(
                &dir,
                &PlayerPrefs {
                    lyrics_open: self.lyrics_pref,
                },
            )
        {
            log::info!("no se pudo guardar la preferencia de letra: {error}");
        }
        if self.lyrics_visible() {
            self.request_lyrics_if_needed();
        } else {
            self.clear_lyrics();
            self.reschedule();
        }
    }

    fn close_because(&mut self, reason: &str) {
        let tint = self.current_tint();
        self.full_open = false;
        self.release_full_extras();
        if let Some(window) = self.window.upgrade() {
            window.set_full_player_open(false);
        }
        self.announce_music("", reason, tint);
    }

    fn release_full_extras(&mut self) {
        self.large_art = None;
        self.large_cover_in_flight = None;
        self.queue.clear();
        self.queue_track_key = None;
        self.sessions.clear();
        self.clear_lyrics();
        self.publish_queue();
        self.publish_sessions();
    }

    fn clear_lyrics(&mut self) {
        self.lyrics = Lyrics::None;
        self.lyrics_status = LyricsStatus::Idle;
        self.lyrics_track_key = None;
        self.lyrics_ticket = None;
        self.publish_lyrics();
    }

    fn handle_active_change(&mut self) {
        let Some((_, song)) = self.current() else {
            self.last_track_key = None;
            self.sleep.cancel();
            self.publish_sleep();
            if self.full_open {
                self.close_because("ended");
            }
            return;
        };
        let key = song.track_key();
        let changed = self.last_track_key.as_deref() != Some(key.as_str());
        if changed {
            self.last_track_key = Some(key.clone());
            if self.sleep.on_track_changed(&key) {
                self.publish_sleep();
                self.pause_from_sleep_timer();
            }
            if self.full_open {
                // La canción cambió: soltar portada grande anterior si cambia de cover id.
                if self.large_art.as_ref().map(|(id, _)| id.as_str()) != song.cover.as_deref() {
                    self.large_art = None;
                    self.large_cover_in_flight = None;
                }
                self.queue.clear();
                self.queue_track_key = None;
                self.publish_queue();
                if self.lyrics_visible() {
                    self.clear_lyrics();
                }
            }
        }
        if self.full_open {
            self.request_extras_if_needed();
            if self.lyrics_visible() {
                self.request_lyrics_if_needed();
            }
        }
    }

    fn request_extras_if_needed(&mut self) {
        let Some((phone, song)) = self.current() else {
            return;
        };
        if let Some(cover_id) = song.cover.clone() {
            let have = self.large_art.as_ref().map(|(id, _)| id.as_str()) == Some(&cover_id);
            let asking = self.large_cover_in_flight.as_deref() == Some(&cover_id);
            if !have && !asking {
                self.large_cover_in_flight = Some(cover_id.clone());
                self.send_pending(
                    &phone,
                    Message::MediaCoverRequest(MediaCoverRequest {
                        id: cover_id.clone(),
                        size: "large".into(),
                    }),
                    Pending::LargeCover {
                        phone: phone.clone(),
                        cover_id,
                    },
                );
            }
        }
        let key = song.track_key();
        if song.has_queue && self.queue_track_key.as_deref() != Some(key.as_str()) {
            self.queue_track_key = Some(key);
            self.send_pending(
                &phone,
                Message::MediaQueue,
                Pending::Queue {
                    phone: phone.clone(),
                },
            );
        } else if !song.has_queue && !self.queue.is_empty() {
            self.queue.clear();
            self.publish_queue();
        }
    }

    fn request_lyrics_if_needed(&mut self) {
        if !self.lyrics_visible() {
            return;
        }
        let Some((phone, song)) = self.current() else {
            return;
        };
        let key = song.track_key();
        if self.lyrics_track_key.as_deref() == Some(key.as_str()) || self.lyrics_ticket.is_some() {
            self.publish_lyrics();
            return;
        }
        self.lyrics = Lyrics::None;
        self.lyrics_status = LyricsStatus::Loading;
        self.publish_lyrics();
        let ticket = self.send_pending(
            &phone,
            Message::MediaLyrics,
            Pending::Lyrics {
                phone: phone.clone(),
                track_key: key,
            },
        );
        self.lyrics_ticket = Some(ticket);
    }

    // ── Órdenes ────────────────────────────────────────────────────────────────────────────

    fn toggle(&mut self) {
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            return;
        };
        let message = if song.playing {
            Message::MediaPause
        } else {
            Message::MediaPlay
        };
        let mut next = song.rebased(now);
        next.playing = !song.playing;
        self.send_control(&phone, message, Some(song), false);
        self.replace(&phone, next);
    }

    fn skip(&mut self, message: Message) {
        if let Some((phone, _)) = self.current() {
            self.send_control(&phone, message, None, false);
        }
    }

    fn previous(&mut self) {
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            return;
        };
        if song.position_at(now) > RESTART_AFTER_MS {
            let mut next = song.rebased(now);
            next.position_ms = 0;
            self.send_control(&phone, Message::MediaPrevious, Some(song), false);
            self.replace(&phone, next);
        } else {
            self.send_control(&phone, Message::MediaPrevious, None, false);
        }
    }

    fn like(&mut self) {
        let Some((phone, song)) = self.current() else {
            return;
        };
        if !song.can_like {
            return;
        }
        let liked = song.liked.unwrap_or(false);
        let message = if liked {
            Message::MediaUnlike
        } else {
            Message::MediaLike
        };
        let mut next = song.clone();
        next.liked = Some(!liked);
        self.send_control(&phone, message, Some(song), false);
        self.replace(&phone, next);
    }

    fn seek(&mut self, fraction: f32) {
        let Some((_, song)) = self.current() else {
            return;
        };
        if !song.can_seek || song.duration_ms == 0 {
            return;
        }
        let target = (song.duration_ms as f64 * f64::from(fraction.clamp(0.0, 1.0))) as u64;
        self.seek_to(target);
    }

    fn seek_ms(&mut self, position_ms: i32) {
        let target = u64::try_from(position_ms.max(0)).unwrap_or(0);
        self.seek_to(target);
    }

    fn jump(&mut self, delta_ms: i32) {
        let now = Instant::now();
        let Some((_, song)) = self.current() else {
            return;
        };
        if !song.can_seek || song.duration_ms == 0 {
            return;
        }
        let current = song.position_at(now) as i64;
        let target = (current + i64::from(delta_ms)).clamp(0, song.duration_ms as i64) as u64;
        self.seek_to(target);
    }

    fn seek_to(&mut self, target: u64) {
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            return;
        };
        if !song.can_seek || song.duration_ms == 0 {
            return;
        }
        let clamped = target.min(song.duration_ms);
        let mut next = song.rebased(now);
        next.position_ms = clamped;
        self.send_control(
            &phone,
            Message::MediaSeek(Seek {
                position_ms: clamped,
            }),
            Some(song),
            false,
        );
        self.replace(&phone, next);
    }

    fn volume(&mut self, percent: i32) {
        let Some((phone, song)) = self.current() else {
            return;
        };
        let percent = u8::try_from(percent.clamp(0, 100)).unwrap_or(0);
        if percent == song.volume && !self.volume_in_flight {
            return;
        }
        self.volume_hold = Some(Instant::now() + VOLUME_HOLD);
        let mut next = song;
        next.volume = percent;
        self.replace(&phone, next);
        if self.volume_in_flight {
            self.volume_wanted = Some(percent);
        } else {
            self.send_volume(percent);
        }
    }

    fn send_volume(&mut self, percent: u8) {
        let Some((phone, _)) = self.current() else {
            return;
        };
        self.volume_in_flight = true;
        self.volume_hold = Some(Instant::now() + VOLUME_HOLD);
        self.send_control(&phone, Message::MediaVolume(Volume { percent }), None, true);
    }

    fn invoke_action(&mut self, id: &str) {
        let Some((phone, _)) = self.current() else {
            return;
        };
        self.send_control(
            &phone,
            Message::MediaAction(MediaActionInvoke { id: id.to_owned() }),
            None,
            false,
        );
    }

    fn toggle_shuffle(&mut self) {
        let Some((phone, song)) = self.current() else {
            return;
        };
        let Some(current) = song.shuffle else { return };
        let next_on = !current;
        let mut next = song.clone();
        next.shuffle = Some(next_on);
        self.send_control(
            &phone,
            Message::MediaShuffle(MediaShuffle { on: next_on }),
            Some(song),
            false,
        );
        self.replace(&phone, next);
    }

    fn cycle_repeat(&mut self) {
        let Some((phone, song)) = self.current() else {
            return;
        };
        let Some(current) = song.repeat else { return };
        let next_mode = current.next();
        let mut next = song.clone();
        next.repeat = Some(next_mode);
        self.send_control(
            &phone,
            Message::MediaRepeat(MediaRepeat {
                mode: next_mode.as_protocol().to_owned(),
            }),
            Some(song),
            false,
        );
        self.replace(&phone, next);
    }

    fn set_speed(&mut self, rate: f32) {
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            return;
        };
        if !song.can_speed || !rate.is_finite() || rate <= 0.05 {
            return;
        }
        let mut next = song.rebased(now);
        next.speed = rate;
        self.send_control(
            &phone,
            Message::MediaSpeed(MediaSpeed { rate }),
            Some(song),
            false,
        );
        self.replace(&phone, next);
    }

    fn skip_to_queue(&mut self, id: &str) {
        let Ok(queue_id) = id.parse::<i64>() else {
            return;
        };
        let Some((phone, _)) = self.current() else {
            return;
        };
        self.send_control(
            &phone,
            Message::MediaSkipTo(MediaSkipTo { queue_id }),
            None,
            false,
        );
    }

    fn load_sessions(&mut self) {
        let Some((phone, _)) = self.current() else {
            return;
        };
        self.send_pending(
            &phone,
            Message::MediaSessions,
            Pending::Sessions {
                phone: phone.clone(),
            },
        );
    }

    fn use_session(&mut self, app: &str) {
        let Some((phone, _)) = self.current() else {
            return;
        };
        self.send_control(
            &phone,
            Message::MediaUse(MediaUse {
                app: app.to_owned(),
            }),
            None,
            false,
        );
    }

    fn copy_track(&mut self) {
        let Some((_, song)) = self.current() else {
            return;
        };
        let text = song.copy_text();
        if system::copy_to_clipboard(&text) {
            let tint = self.current_tint();
            self.push_island(IslandActivity {
                kind: ActivityKind::Clipboard,
                title: text.into(),
                tint: rgb(tint),
                ..Default::default()
            });
        }
    }

    fn open_app(&mut self) {
        let Some((phone, song)) = self.current() else {
            return;
        };
        let tint = self.current_tint();
        self.send_pending(
            &phone,
            Message::MediaOpen,
            Pending::OpenApp {
                app_name: song.app_name,
                tint,
            },
        );
    }

    fn set_sleep_timer(&mut self, choice: &str) {
        match choice {
            "off" => self.sleep.cancel(),
            "end" => {
                if let Some((_, song)) = self.current() {
                    self.sleep.set_end_of_track(song.track_key());
                }
            }
            minutes => {
                if let Ok(mins) = minutes.parse::<u64>()
                    && mins > 0
                {
                    self.sleep.set_minutes(
                        mins,
                        || {
                            with_player(Player::pause_from_sleep_timer);
                        },
                        || {
                            with_player(Player::sleep_tick);
                        },
                    );
                }
            }
        }
        self.publish_sleep();
    }

    fn sleep_tick(&mut self) {
        let fired = self.sleep.tick(
            Instant::now(),
            || {
                with_player(Player::pause_from_sleep_timer);
            },
            || {
                with_player(Player::sleep_tick);
            },
        );
        if fired {
            self.pause_from_sleep_timer();
        }
        self.publish_sleep();
    }

    fn pause_from_sleep_timer(&mut self) {
        let now = Instant::now();
        let tint = self.current_tint();
        if let Some((phone, song)) = self.current()
            && song.playing
        {
            let mut next = song.rebased(now);
            next.playing = false;
            self.send_control(&phone, Message::MediaPause, Some(song), false);
            self.replace(&phone, next);
        }
        self.announce_music("", "timer", tint);
    }

    fn holding_volume(&self) -> bool {
        self.volume_in_flight || self.volume_hold.is_some_and(|until| Instant::now() < until)
    }

    fn send_control(&mut self, phone: &str, message: Message, restore: Option<Song>, volume: bool) {
        self.send_pending(
            phone,
            message,
            Pending::Control {
                phone: phone.to_owned(),
                restore: restore.map(Box::new),
                volume,
            },
        );
    }

    fn send_pending(&mut self, phone: &str, message: Message, pending: Pending) -> u64 {
        let ticket = super::next_ticket();
        self.orders.insert(ticket, pending);
        match &self.link {
            Some(link) => link.send(Command::Order {
                fingerprint: phone.to_owned(),
                message,
                ticket,
            }),
            None => {
                let result = Err(crate::link::OrderError::Disconnected);
                self.order_done(ticket, &result);
            }
        }
        ticket
    }

    fn announce_music(&self, title: &str, detail: &str, tint: (u8, u8, u8)) {
        self.push_island(IslandActivity {
            kind: ActivityKind::Music,
            title: title.into(),
            detail: detail.into(),
            tint: rgb(tint),
            ..Default::default()
        });
    }

    fn push_island(&self, activity: IslandActivity) {
        let now = Instant::now();
        self.island.borrow_mut().push(activity.clone(), now);
        if let Some(window) = self.window.upgrade() {
            window.set_activity(activity);
            window.set_activity_shown(true);
        }
    }

    // ── Pintar ─────────────────────────────────────────────────────────────────────────────

    /// La canción del celular activo, si hay sesión.
    fn current(&self) -> Option<(String, Song)> {
        if !self.connected {
            return None;
        }
        let phone = self.active.clone()?;
        let song = self.music.get(&phone)?.song.clone()?;
        Some((phone, song))
    }

    fn current_tint(&self) -> (u8, u8, u8) {
        let Some((phone, song)) = self.current() else {
            return NO_ART_TINT;
        };
        self.music
            .get(&phone)
            .and_then(|m| m.artwork.as_ref())
            .filter(|art| song.cover.as_deref() == Some(art.id.as_str()))
            .map_or(NO_ART_TINT, |art| art.tint)
    }

    fn replace(&mut self, phone: &str, song: Song) {
        if let Some(music) = self.music.get_mut(phone) {
            music.song = Some(song);
        }
        self.publish();
    }

    fn publish(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            self.clock.stop();
            let mut idle = window.get_now_playing();
            if idle.active || idle.playing {
                idle.active = false;
                idle.playing = false;
                idle.art_large = Image::default();
                window.set_now_playing(idle);
            }
            window.set_media_actions(ModelRc::default());
            return;
        };
        let music = self.music.get(&phone);
        let artwork = music
            .and_then(|m| m.artwork.as_ref())
            .filter(|art| song.cover.as_deref() == Some(art.id.as_str()));
        let (art, tint, tint_2) = match artwork {
            Some(artwork) => (self.image_of(artwork), artwork.tint, artwork.tint_2),
            None => (Image::default(), NO_ART_TINT, NO_ART_TINT_2),
        };
        let art_large = self
            .large_art
            .as_ref()
            .filter(|(id, _)| self.full_open && song.cover.as_deref() == Some(id.as_str()))
            .map(|(_, img)| img.clone())
            .unwrap_or_default();
        let app_icon = song
            .app_icon
            .as_deref()
            .and_then(|id| self.icon_image(&phone, id))
            .unwrap_or_default();
        let position = song.position_at(now);
        let (output_kind, output_name) = match &song.output {
            Some(output) => (
                match output.kind {
                    OutputKind::Speaker => AudioOutputKind::Speaker,
                    OutputKind::Wired => AudioOutputKind::Wired,
                    OutputKind::Bluetooth => AudioOutputKind::Bluetooth,
                    OutputKind::Cast => AudioOutputKind::Cast,
                    OutputKind::Other => AudioOutputKind::Other,
                },
                output.name.as_deref().unwrap_or_default(),
            ),
            None => (AudioOutputKind::None, ""),
        };
        window.set_now_playing(NowPlaying {
            active: true,
            app: song.app.as_str().into(),
            app_name: song.app_name.as_str().into(),
            app_icon,
            title: song.title.as_str().into(),
            artist: song.artist.as_str().into(),
            album: song.album.as_str().into(),
            art,
            art_large,
            tint: rgb(tint),
            tint_2: rgb(tint_2),
            duration_ms: ms(song.duration_ms),
            position_ms: ms(position),
            playing: song.playing,
            speed: song.speed,
            can_speed: song.can_speed,
            volume: i32::from(song.volume),
            can_seek: song.can_seek,
            can_next: song.can_next,
            can_previous: song.can_previous,
            can_like: song.can_like,
            liked: song.liked.unwrap_or(false),
            can_shuffle: song.shuffle.is_some(),
            shuffle: song.shuffle.unwrap_or(false),
            can_repeat: song.repeat.is_some(),
            repeat_mode: match song.repeat {
                Some(Repeat::One) => RepeatMode::One,
                Some(Repeat::All) => RepeatMode::All,
                Some(Repeat::Off) | None => RepeatMode::Off,
            },
            long_form: song.is_long_form(),
            output_kind,
            output_name: output_name.into(),
            has_queue: song.has_queue,
            sessions: i32::try_from(song.sessions).unwrap_or(1),
        });
        // Solo poblamos las acciones de la app mientras el completo está abierto.
        if self.full_open {
            let items: Vec<MediaActionItem> = song
                .actions
                .iter()
                .map(|a| MediaActionItem {
                    id: a.id.as_str().into(),
                    name: a.name.as_str().into(),
                    icon: a
                        .icon
                        .as_deref()
                        .and_then(|id| self.icon_image(&phone, id))
                        .unwrap_or_default(),
                })
                .collect();
            window.set_media_actions(ModelRc::from(Rc::new(VecModel::from(items))));
            if self.lyrics_visible() {
                self.publish_lyrics_index(&song, position);
            }
        } else {
            window.set_media_actions(ModelRc::default());
        }
        self.schedule(&song, position);
    }

    fn publish_queue(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let items: Vec<QueueTrack> = self
            .queue
            .iter()
            .map(|(id, title, artist)| QueueTrack {
                id: id.to_string().into(),
                title: title.as_str().into(),
                artist: artist.as_str().into(),
            })
            .collect();
        window.set_media_queue(ModelRc::from(Rc::new(VecModel::from(items))));
    }

    fn publish_sessions(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        window.set_media_sessions(ModelRc::from(Rc::new(VecModel::from(
            self.sessions.clone(),
        ))));
    }

    fn publish_sleep(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        window.set_media_sleep_timer(self.sleep.ui_state(Instant::now()));
    }

    fn publish_lyrics(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let now = Instant::now();
        let active_index = self
            .current()
            .and_then(|(_, song)| {
                self.lyrics
                    .active_line(song.position_at(now), song.duration_ms)
            })
            .and_then(|idx| i32::try_from(idx).ok())
            .unwrap_or(-1);
        let rows: Vec<LyricRow> = self
            .lyrics
            .lines()
            .iter()
            .map(|l| LyricRow {
                text: l.text.as_str().into(),
                time_ms: l.time_ms.map_or(0, ms),
                has_time: l.time_ms.is_some(),
            })
            .collect();
        window.set_media_lyrics(LyricsState {
            status: self.lyrics_status,
            lines: ModelRc::from(Rc::new(VecModel::from(rows))),
            active_index,
            source: self.lyrics.source().unwrap_or_default().into(),
            track_key: self.lyrics_track_key.as_deref().unwrap_or_default().into(),
        });
    }

    fn publish_lyrics_index(&self, song: &Song, position: u64) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let active_index = self
            .lyrics
            .active_line(position, song.duration_ms)
            .and_then(|idx| i32::try_from(idx).ok())
            .unwrap_or(-1);
        let mut state = window.get_media_lyrics();
        if state.active_index != active_index {
            state.active_index = active_index;
            window.set_media_lyrics(state);
        }
    }

    fn reschedule(&self) {
        let Some((_, song)) = self.current() else {
            self.clock.stop();
            return;
        };
        let position = song.position_at(Instant::now());
        self.schedule(&song, position);
    }

    /// Programa el siguiente despertar único: cambio de segundo o cambio de línea de letra.
    fn schedule(&self, song: &Song, position: u64) {
        let ends = song.duration_ms > 0 && position >= song.duration_ms;
        if !song.playing || ends {
            self.clock.stop();
            return;
        }
        let marks = if self.lyrics_visible() {
            self.lyrics.marks()
        } else {
            &[]
        };
        let wait = next_wakeup(position, song.speed, marks);
        self.clock.start(TimerMode::SingleShot, wait, || {
            with_player(|p| p.tick());
        });
    }

    /// Avanza la posición y, si el panel de letra está abierto, la línea actual.
    fn tick(&mut self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let Some((_, song)) = self.current() else {
            self.clock.stop();
            return;
        };
        let position = song.position_at(Instant::now());
        let mut shown = window.get_now_playing();
        shown.position_ms = ms(position);
        window.set_now_playing(shown);
        if self.lyrics_visible() {
            self.publish_lyrics_index(&song, position);
        }
        if song.duration_ms > 0 && position >= song.duration_ms && self.sleep.on_track_finished() {
            self.publish_sleep();
            self.pause_from_sleep_timer();
            return;
        }
        self.schedule(&song, position);
    }

    fn image_of(&self, artwork: &Artwork) -> Image {
        if let Some((id, image)) = self.image.borrow().as_ref()
            && *id == artwork.id
        {
            return image.clone();
        }
        let image = picture_to_image(&artwork.picture);
        *self.image.borrow_mut() = Some((artwork.id.clone(), image.clone()));
        image
    }

    fn icon_image(&self, phone: &str, id: &str) -> Option<Image> {
        if let Some(image) = self.icon_images.borrow().get(id) {
            return Some(image.clone());
        }
        let picture = self.music.get(phone)?.icons.get(id)?;
        let image = picture_to_image(picture);
        self.icon_images
            .borrow_mut()
            .insert(id.to_owned(), image.clone());
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::OnceLock;
    use std::time::Duration;

    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
    use slint::{ComponentHandle, LogicalPosition, ModelRc, PhysicalSize, VecModel};

    use crate::{AppWindow, LinkStatus, NowPlaying, PhoneItem};

    struct TestPlatform {
        elapsed_ms: Cell<u64>,
        window: RefCell<Option<Rc<MinimalSoftwareWindow>>>,
    }

    // `Platform` exige `Send + Sync`; las pruebas de UI de este módulo corren en un solo hilo
    // sobre esta misma instancia.
    unsafe impl Send for TestPlatform {}
    unsafe impl Sync for TestPlatform {}

    static PLATFORM: OnceLock<&'static TestPlatform> = OnceLock::new();

    impl Platform for &'static TestPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            win.set_size(PhysicalSize::new(1180, 760));
            *self.window.borrow_mut() = Some(Rc::clone(&win));
            Ok(win)
        }

        fn duration_since_start(&self) -> Duration {
            Duration::from_millis(self.elapsed_ms.get())
        }
    }

    fn init_platform() -> &'static TestPlatform {
        PLATFORM.get_or_init(|| {
            let platform: &'static TestPlatform = Box::leak(Box::new(TestPlatform {
                elapsed_ms: Cell::new(0),
                window: RefCell::new(None),
            }));
            slint::platform::set_platform(Box::new(platform)).expect("plataforma de prueba");
            platform
        })
    }

    fn advance(platform: &TestPlatform, win: &MinimalSoftwareWindow, total_ms: u64, step_ms: u64) {
        let mut buf = vec![slint::platform::software_renderer::Rgb565Pixel(0); 1180 * 760];
        let mut moved = 0;
        while moved < total_ms {
            moved += step_ms;
            platform.elapsed_ms.set(platform.elapsed_ms.get() + step_ms);
            slint::platform::update_timers_and_animations();
            win.draw_if_needed(|renderer| {
                renderer.render(&mut buf, 1180);
            });
        }
    }

    fn render_once(win: &MinimalSoftwareWindow) {
        let mut buf = vec![slint::platform::software_renderer::Rgb565Pixel(0); 1180 * 760];
        slint::platform::update_timers_and_animations();
        win.draw_if_needed(|renderer| {
            renderer.render(&mut buf, 1180);
        });
    }

    fn sample_window(platform: &TestPlatform) -> (AppWindow, Rc<MinimalSoftwareWindow>) {
        let app = AppWindow::new().expect("ventana de prueba");
        let win = platform
            .window
            .borrow()
            .clone()
            .expect("adaptador de ventana");
        app.show().expect("mostrar ventana de prueba");
        win.set_size(PhysicalSize::new(1180, 760));
        app.set_phones(ModelRc::from(Rc::new(VecModel::from(vec![PhoneItem {
            fingerprint: "phone-1".into(),
            name: "Celular de prueba".into(),
            status: LinkStatus::Connected,
            ..Default::default()
        }]))));
        app.set_active(0);
        app.set_inside(true);
        app.set_now_playing(NowPlaying {
            active: true,
            title: "Canción de prueba".into(),
            artist: "Artista".into(),
            duration_ms: 240_000,
            position_ms: 60_000,
            playing: true,
            can_seek: true,
            can_next: true,
            can_previous: true,
            can_like: true,
            volume: 65,
            ..Default::default()
        });
        // Deja terminar la pantalla de arranque y la entrada del tablero.
        advance(platform, &win, 4_000, 100);
        (app, win)
    }

    /// Pila para las pruebas que montan la ventana completa. Con el perfil `ci` (dependencias
    /// sin optimizar) Slint gasta más de los 2 MB que da el arnés de pruebas a cada hilo y la
    /// prueba aborta por desbordamiento de pila aunque no haya recursión.
    const UI_TEST_STACK: usize = 16 * 1024 * 1024;

    /// Corre `body` en un hilo propio con pila amplia y propaga sus pánicos a la prueba.
    fn with_big_stack(body: impl FnOnce() + Send + 'static) {
        let handle = std::thread::Builder::new()
            .name("ui-test".into())
            .stack_size(UI_TEST_STACK)
            .spawn(body)
            .expect("hilo de prueba de UI");
        if let Err(panic) = handle.join() {
            std::panic::resume_unwind(panic);
        }
    }

    #[test]
    fn scrubber_seek_does_not_recurse_in_mini_or_full_player() {
        with_big_stack(scrubber_seek_body);
    }

    fn scrubber_seek_body() {
        let platform = init_platform();
        let (app, win) = sample_window(platform);

        let seeks = Rc::new(RefCell::new(Vec::<f32>::new()));
        let seeks_cb = Rc::clone(&seeks);
        app.on_media_seek(move |fraction| {
            seeks_cb.borrow_mut().push(fraction);
        });

        // 1. Reproductor minimizado (reproduciendo): clic y arrastre sobre la barra (y ≈ 714).
        let start = LogicalPosition::new(580.0, 714.0);
        let drag = LogicalPosition::new(620.0, 714.0);
        win.dispatch_event(WindowEvent::PointerMoved { position: start });
        render_once(&win);
        win.dispatch_event(WindowEvent::PointerPressed {
            position: start,
            button: PointerEventButton::Left,
        });
        render_once(&win);
        win.dispatch_event(WindowEvent::PointerMoved { position: drag });
        render_once(&win);
        win.dispatch_event(WindowEvent::PointerReleased {
            position: drag,
            button: PointerEventButton::Left,
        });
        render_once(&win);

        assert_eq!(
            seeks.borrow().len(),
            1,
            "el reproductor minimizado debe emitir seek al soltar la barra"
        );
        let mini_fraction = seeks.borrow()[0];
        assert!(
            mini_fraction > 0.0 && mini_fraction < 1.0,
            "fracción inesperada en el minimizado: {mini_fraction}"
        );

        // 2. Reproductor minimizado (en pausa y con canción larga que cambia el ancho de la
        // etiqueta de tiempo al pasar de 1 a 2 dígitos de minutos).
        let mut paused = app.get_now_playing();
        paused.playing = false;
        paused.duration_ms = 900_000;
        paused.position_ms = 30_000;
        app.set_now_playing(paused);
        render_once(&win);

        let paused_start = LogicalPosition::new(580.0, 714.0);
        let paused_drag = LogicalPosition::new(660.0, 714.0);
        win.dispatch_event(WindowEvent::PointerPressed {
            position: paused_start,
            button: PointerEventButton::Left,
        });
        render_once(&win);
        win.dispatch_event(WindowEvent::PointerMoved {
            position: paused_drag,
        });
        render_once(&win);
        win.dispatch_event(WindowEvent::PointerReleased {
            position: paused_drag,
            button: PointerEventButton::Left,
        });
        render_once(&win);

        assert_eq!(
            seeks.borrow().len(),
            2,
            "el reproductor minimizado en pausa también debe emitir seek"
        );
        assert!(
            seeks.borrow()[1] > mini_fraction,
            "arrastrar más a la derecha debe pedir una fracción mayor ({} <= {})",
            seeks.borrow()[1],
            mini_fraction
        );

        // 3. Reproductor completo: abrir haciendo clic en el flotante y arrastrar su barra.
        let open_pos = LogicalPosition::new(450.0, 698.0);
        win.dispatch_event(WindowEvent::PointerPressed {
            position: open_pos,
            button: PointerEventButton::Left,
        });
        win.dispatch_event(WindowEvent::PointerReleased {
            position: open_pos,
            button: PointerEventButton::Left,
        });
        advance(platform, &win, 1_000, 50);
        assert!(
            app.get_full_player_open(),
            "un clic en la portada del flotante debe abrir el reproductor completo"
        );

        let toggles = Rc::new(Cell::new(0usize));
        let toggles_cb = Rc::clone(&toggles);
        app.on_media_toggle(move || {
            toggles_cb.set(toggles_cb.get() + 1);
        });

        // En el reproductor completo (1180×760), la barra de avance queda centrada debajo de la
        // portada; arrastramos sobre ella y verificamos que emita un `seek` dentro de rango.
        let mut full_y = None;
        for y in (430..=520).step_by(6) {
            let before = seeks.borrow().len();
            let start = LogicalPosition::new(620.0, y as f32);
            let drag = LogicalPosition::new(840.0, y as f32);
            win.dispatch_event(WindowEvent::PointerMoved { position: start });
            render_once(&win);
            win.dispatch_event(WindowEvent::PointerPressed {
                position: start,
                button: PointerEventButton::Left,
            });
            render_once(&win);
            win.dispatch_event(WindowEvent::PointerMoved { position: drag });
            render_once(&win);
            win.dispatch_event(WindowEvent::PointerReleased {
                position: drag,
                button: PointerEventButton::Left,
            });
            render_once(&win);
            if seeks.borrow().len() > before {
                full_y = Some(y);
                break;
            }
        }
        assert!(
            full_y.is_some(),
            "el reproductor completo debe emitir seek al soltar la barra"
        );
        let full_fraction = *seeks.borrow().last().expect("seek del completo");
        assert!(
            full_fraction > 0.3 && full_fraction < 0.85,
            "fracción inesperada en el completo: {full_fraction}"
        );

        // El botón principal de reproducir/pausar del reproductor completo también responde.
        let play_pos = LogicalPosition::new(765.0, (full_y.expect("y de barra") + 74) as f32);
        win.dispatch_event(WindowEvent::PointerPressed {
            position: play_pos,
            button: PointerEventButton::Left,
        });
        win.dispatch_event(WindowEvent::PointerReleased {
            position: play_pos,
            button: PointerEventButton::Left,
        });
        render_once(&win);
        assert_eq!(
            toggles.get(),
            1,
            "el botón de reproducir/pausar del completo debe responder"
        );
    }
}
