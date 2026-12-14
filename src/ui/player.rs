// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! El reproductor en la UI: lo que suena en el celular activo y sus controles.
//!
//! Vive en el hilo de la UI. El tiempo avanza con un temporizador que despierta una vez por
//! segundo, justo cuando cambia el segundo que se muestra, y solo mientras suena y hay sesión:
//! en pausa o sin conexión no corre nada. Las órdenes se reflejan al instante y el celular
//! confirma con su siguiente estado; si una falla, se regresa a lo que había.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};

use crate::link::{Command, LinkHandle, OrderResult, PhoneStatus, PhoneView};
use crate::media::{Artwork, MediaUpdate, Song, until_next_second};
use crate::protocol::message::{Message, Seek, Volume};
use crate::{AppWindow, NowPlaying};

/// Colores mientras la canción no trae portada: los de la identidad, neutros.
const NO_ART_TINT: (u8, u8, u8) = (0x9A, 0x9D, 0xA8);
const NO_ART_TINT_2: (u8, u8, u8) = (0x5C, 0x60, 0x6B);
/// Tras mover el volumen aquí, lo que el celular reporta se ignora este rato: así sus avisos
/// atrasados no regresan la barra a medio gesto.
const VOLUME_HOLD: Duration = Duration::from_millis(900);
/// «Anterior» reinicia la canción si ya avanzó esto (como en el celular).
const RESTART_AFTER_MS: u64 = 3_000;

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
}

/// Qué hacer cuando responde una orden.
struct Pending {
    phone: String,
    /// Lo que había antes de reflejarla; vuelve si falla.
    restore: Option<Song>,
    volume: bool,
}

pub struct Player {
    window: slint::Weak<AppWindow>,
    link: Option<LinkHandle>,
    music: HashMap<String, Music>,
    active: Option<String>,
    connected: bool,
    orders: HashMap<u64, Pending>,
    /// Portada convertida para Slint, por id: se convierte una sola vez.
    image: RefCell<Option<(String, Image)>>,
    clock: Timer,
    /// Volumen: uno en camino como mucho; el último pedido espera su turno.
    volume_in_flight: bool,
    volume_wanted: Option<u8>,
    volume_hold: Option<Instant>,
}

pub fn attach(window: &AppWindow) -> Rc<RefCell<Player>> {
    let player = Rc::new(RefCell::new(Player {
        window: window.as_weak(),
        link: None,
        music: HashMap::new(),
        active: None,
        connected: false,
        orders: HashMap::new(),
        image: RefCell::new(None),
        clock: Timer::default(),
        volume_in_flight: false,
        volume_wanted: None,
        volume_hold: None,
    }));
    PLAYER.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&player)));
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
    window.on_media_volume(|percent| {
        with_player(|p| p.volume(percent));
    });
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(r, g, b)
}

fn ms(value: u64) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

impl Player {
    pub fn set_link(&mut self, link: LinkHandle) {
        self.link = Some(link);
    }

    pub fn set_phones(&mut self, phones: &[PhoneView], active: Option<&str>) {
        self.active = active.map(str::to_owned);
        self.connected = active
            .and_then(|fp| phones.iter().find(|p| p.fingerprint == fp))
            .is_some_and(|p| p.status == PhoneStatus::Connected);
        // Lo de celulares que ya no están vinculados no se guarda.
        self.music
            .retain(|fp, _| phones.iter().any(|p| &p.fingerprint == fp));
        self.publish();
    }

    pub fn on_media(&mut self, phone: &str, update: MediaUpdate) {
        match update {
            MediaUpdate::Gone => {
                self.music.remove(phone);
            }
            MediaUpdate::Cover(art) => {
                self.music.entry(phone.to_owned()).or_default().artwork = Some(*art);
            }
            MediaUpdate::State(song) => {
                let hold = self.holding_volume() && self.active.as_deref() == Some(phone);
                let music = self.music.entry(phone.to_owned()).or_default();
                let mut song = song.map(|s| *s);
                if let (true, Some(new), Some(old)) = (hold, song.as_mut(), music.song.as_ref()) {
                    new.volume = old.volume;
                }
                // La portada llega antes que el estado que la usa; una que ya no corresponde a
                // la canción simplemente no se pinta (ver `publish`).
                music.song = song;
            }
        }
        self.publish();
    }

    /// Si la respuesta es de una orden del reproductor, la atiende y devuelve `true`.
    pub fn order_done(&mut self, ticket: u64, result: &OrderResult) -> bool {
        let Some(pending) = self.orders.remove(&ticket) else {
            return false;
        };
        if pending.volume {
            self.volume_in_flight = false;
            if let Some(next) = self.volume_wanted.take() {
                self.send_volume(next);
            }
        }
        if let Err(error) = result {
            log::info!("la orden de música no se cumplió: {error}");
            if let (Some(restore), Some(music)) =
                (pending.restore, self.music.get_mut(&pending.phone))
            {
                // Lo que había, medido de nuevo: el tiempo siguió corriendo mientras tanto.
                music.song = Some(restore.rebased(Instant::now()));
                self.publish();
            }
        }
        true
    }

    // ── Órdenes ──────────────────────────────────────────────────────────────────────────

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
        self.send(&phone, message, Some(song), false);
        self.replace(&phone, next);
    }

    fn skip(&mut self, message: Message) {
        if let Some((phone, _)) = self.current() {
            self.send(&phone, message, None, false);
        }
    }

    fn previous(&mut self) {
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            return;
        };
        // Como en el celular: si ya avanzó, «anterior» vuelve al inicio. Se refleja aquí para
        // que el tiempo no siga corriendo desde donde iba.
        if song.position_at(now) > RESTART_AFTER_MS {
            let mut next = song.rebased(now);
            next.position_ms = 0;
            self.send(&phone, Message::MediaPrevious, Some(song), false);
            self.replace(&phone, next);
        } else {
            self.send(&phone, Message::MediaPrevious, None, false);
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
        self.send(&phone, message, Some(song), false);
        self.replace(&phone, next);
    }

    fn seek(&mut self, fraction: f32) {
        let now = Instant::now();
        let Some((phone, song)) = self.current() else {
            return;
        };
        if !song.can_seek || song.duration_ms == 0 {
            return;
        }
        let target = (song.duration_ms as f64 * f64::from(fraction.clamp(0.0, 1.0))) as u64;
        let mut next = song.rebased(now);
        next.position_ms = target;
        self.send(
            &phone,
            Message::MediaSeek(Seek {
                position_ms: target,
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
            // Al arrastrar no se manda cada paso: solo el último cuando el anterior responda.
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
        self.send(&phone, Message::MediaVolume(Volume { percent }), None, true);
    }

    fn holding_volume(&self) -> bool {
        self.volume_in_flight || self.volume_hold.is_some_and(|until| Instant::now() < until)
    }

    fn send(&mut self, phone: &str, message: Message, restore: Option<Song>, volume: bool) {
        let ticket = super::next_ticket();
        self.orders.insert(
            ticket,
            Pending {
                phone: phone.to_owned(),
                restore,
                volume,
            },
        );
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
    }

    // ── Pintar ───────────────────────────────────────────────────────────────────────────

    /// La canción del celular activo, si hay sesión.
    fn current(&self) -> Option<(String, Song)> {
        if !self.connected {
            return None;
        }
        let phone = self.active.clone()?;
        let song = self.music.get(&phone)?.song.clone()?;
        Some((phone, song))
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
        let shown = self.current();
        let Some((phone, song)) = shown else {
            // Sin sesión o sin música: el reproductor se va y el reloj se detiene.
            self.clock.stop();
            let mut idle = window.get_now_playing();
            if idle.active || idle.playing {
                idle.active = false;
                idle.playing = false;
                window.set_now_playing(idle);
            }
            return;
        };
        let artwork = self
            .music
            .get(&phone)
            .and_then(|m| m.artwork.as_ref())
            .filter(|art| song.cover.as_deref() == Some(art.id.as_str()));
        let (art, tint, tint_2) = match artwork {
            Some(artwork) => (self.image_of(artwork), artwork.tint, artwork.tint_2),
            None => (Image::default(), NO_ART_TINT, NO_ART_TINT_2),
        };
        let position = song.position_at(now);
        window.set_now_playing(NowPlaying {
            active: true,
            title: song.title.as_str().into(),
            artist: song.artist.as_str().into(),
            album: song.album.as_str().into(),
            art,
            tint: rgb(tint),
            tint_2: rgb(tint_2),
            duration_ms: ms(song.duration_ms),
            position_ms: ms(position),
            playing: song.playing,
            volume: i32::from(song.volume),
            can_seek: song.can_seek,
            can_next: song.can_next,
            can_previous: song.can_previous,
            can_like: song.can_like,
            liked: song.liked.unwrap_or(false),
        });
        self.schedule(&song, position);
    }

    /// Programa el siguiente segundo, solo si la canción avanza.
    fn schedule(&self, song: &Song, position: u64) {
        let ends = song.duration_ms > 0 && position >= song.duration_ms;
        if !song.playing || ends {
            self.clock.stop();
            return;
        }
        self.clock
            .start(TimerMode::SingleShot, until_next_second(position), || {
                with_player(|p| p.tick());
            });
    }

    /// Avanza solo la posición: lo demás no cambió.
    fn tick(&self) {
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
        self.schedule(&song, position);
    }

    fn image_of(&self, artwork: &Artwork) -> Image {
        if let Some((id, image)) = self.image.borrow().as_ref()
            && *id == artwork.id
        {
            return image.clone();
        }
        let picture = &artwork.picture;
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            &picture.rgba,
            picture.width,
            picture.height,
        );
        let image = Image::from_rgba8(buffer);
        *self.image.borrow_mut() = Some((artwork.id.clone(), image.clone()));
        image
    }
}
