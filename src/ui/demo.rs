// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Contenido de muestra del tablero mientras el protocolo no transporta música, notificaciones
//! ni el estado del celular. Tiene la misma forma que tendrá el real: cuando llegue cada mensaje
//! del protocolo, su parte de aquí se reemplaza por el dato verdadero y la UI no cambia.
//!
//! Los nombres y textos de aquí son *contenido* (lo que mandaría el celular), no textos de la
//! interfaz: esos siguen en los `.slint`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{Color, ComponentHandle, Image, Model, ModelRc, Timer, TimerMode, VecModel};

use super::launcher::Launcher;
use crate::{
    ActionId, ActivityKind, AppWindow, DeviceGlance, IslandActivity, NotificationGroup,
    NotificationItem, NowPlaying, RingerMode,
};

/// Mantiene vivos los temporizadores de la muestra.
pub struct Demo {
    _timers: Vec<Timer>,
}

pub fn attach(window: &AppWindow, launcher: Rc<Launcher>) -> Demo {
    let player = Rc::new(RefCell::new(Player::new()));
    player.borrow().publish(window);
    wire_player(window, &player);

    let inbox = Rc::new(Inbox::new(launcher));
    inbox.publish(window);
    wire_inbox(window, &inbox);

    window.set_glance(DeviceGlance {
        network: "Casa_5G".into(),
        signal: 3,
        ringer: RingerMode::Sound,
        do_not_disturb: false,
        clipboard_sync: true,
        ringing: false,
    });
    let ringing_until = Rc::new(RefCell::new(None::<Instant>));
    wire_glance(window, &ringing_until);

    // Pasa a la siguiente canción cuando termina la actual.
    let ticker = Timer::default();
    let weak = window.as_weak();
    let from = Rc::clone(&player);
    ticker.start(TimerMode::Repeated, Duration::from_millis(500), move || {
        let Some(window) = weak.upgrade() else { return };
        let finished = from.borrow().finished();
        if finished {
            from.borrow_mut().skip(1);
            from.borrow().publish(&window);
        }
    });

    let island = island_script(window, ringing_until);

    Demo {
        _timers: vec![ticker, island],
    }
}

// ── Música ─────────────────────────────────────────────────────────────────────────────────

struct Track {
    title: &'static str,
    artist: &'static str,
    duration_ms: i32,
    tint: (u8, u8, u8),
    tint_2: (u8, u8, u8),
}

const QUEUE: [Track; 4] = [
    Track {
        title: "Luz de neón",
        artist: "Satélite Norte",
        duration_ms: 221_000,
        tint: (0xFF, 0x6B, 0x9A),
        tint_2: (0x7A, 0x3C, 0xFF),
    },
    Track {
        title: "Marea alta",
        artist: "Los Faros",
        duration_ms: 245_000,
        tint: (0x3F, 0xC1, 0xFF),
        tint_2: (0x1F, 0x4F, 0xD8),
    },
    Track {
        title: "Domingo lento",
        artist: "Clara Vidal",
        duration_ms: 192_000,
        tint: (0xFF, 0xB5, 0x47),
        tint_2: (0xFF, 0x5A, 0x36),
    },
    Track {
        title: "Kilómetro cero",
        artist: "Ruta 9",
        duration_ms: 178_000,
        tint: (0x9B, 0xE1, 0x5D),
        tint_2: (0x00, 0xA8, 0x6B),
    },
];

/// Un reproductor de mentiras con su propio reloj, como el que tendrá el celular.
struct Player {
    index: usize,
    playing: bool,
    /// Posición al momento de `since`.
    position_ms: i32,
    since: Instant,
    liked: [bool; QUEUE.len()],
}

impl Player {
    fn new() -> Self {
        Self {
            index: 0,
            playing: true,
            position_ms: 83_000,
            since: Instant::now(),
            liked: [false, true, false, false],
        }
    }

    fn track(&self) -> &'static Track {
        &QUEUE[self.index]
    }

    /// Posición en este instante.
    fn position(&self) -> i32 {
        let running = if self.playing {
            i32::try_from(self.since.elapsed().as_millis()).unwrap_or(i32::MAX)
        } else {
            0
        };
        self.position_ms
            .saturating_add(running)
            .min(self.track().duration_ms)
    }

    fn finished(&self) -> bool {
        self.playing && self.position() >= self.track().duration_ms
    }

    fn set_position(&mut self, position_ms: i32) {
        self.position_ms = position_ms;
        self.since = Instant::now();
    }

    fn toggle(&mut self) {
        let now = self.position();
        self.playing = !self.playing;
        self.set_position(now);
    }

    /// Siguiente (1) o anterior (-1). Como en Spotify, «anterior» reinicia la canción si ya
    /// avanzó unos segundos.
    fn skip(&mut self, step: i32) {
        if step < 0 && self.position() > 3_000 {
            self.set_position(0);
            return;
        }
        let len = QUEUE.len() as i32;
        self.index = (self.index as i32 + step).rem_euclid(len) as usize;
        self.playing = true;
        self.set_position(0);
    }

    fn publish(&self, window: &AppWindow) {
        let track = self.track();
        let (r, g, b) = track.tint;
        let (r2, g2, b2) = track.tint_2;
        window.set_now_playing(NowPlaying {
            active: true,
            title: track.title.into(),
            artist: track.artist.into(),
            art: Image::default(),
            tint: Color::from_rgb_u8(r, g, b),
            tint_2: Color::from_rgb_u8(r2, g2, b2),
            duration_ms: track.duration_ms,
            position_ms: self.position(),
            playing: self.playing,
            liked: self.liked[self.index],
        });
    }
}

fn wire_player(window: &AppWindow, player: &Rc<RefCell<Player>>) {
    let on = |window: &AppWindow, act: fn(&mut Player)| {
        let weak = window.as_weak();
        let player = Rc::clone(player);
        move || {
            let Some(window) = weak.upgrade() else { return };
            act(&mut player.borrow_mut());
            player.borrow().publish(&window);
        }
    };
    window.on_media_toggle(on(window, Player::toggle));
    window.on_media_next(on(window, |p| p.skip(1)));
    window.on_media_previous(on(window, |p| p.skip(-1)));
    window.on_media_like(on(window, |p| p.liked[p.index] = !p.liked[p.index]));

    let weak = window.as_weak();
    let player = Rc::clone(player);
    window.on_media_seek(move |fraction| {
        let Some(window) = weak.upgrade() else { return };
        let mut p = player.borrow_mut();
        let target = (p.track().duration_ms as f32 * fraction.clamp(0.0, 1.0)) as i32;
        p.set_position(target);
        p.publish(&window);
    });
}

// ── Notificaciones ─────────────────────────────────────────────────────────────────────────

/// Apps cuyas notificaciones cuentan como mensajes en el lanzador.
const MESSAGING: [&str; 2] = ["WhatsApp", "Telegram"];

/// Una app con sus notificaciones de muestra: título, texto y minutos desde que llegó.
struct Seed {
    app: &'static str,
    tint: (u8, u8, u8),
    items: &'static [(&'static str, &'static str, i32)],
}

const SEED: [Seed; 5] = [
    Seed {
        app: "WhatsApp",
        tint: (0x25, 0xD3, 0x66),
        items: &[
            ("Mamá", "¿Vienes a comer el domingo? Hago enchiladas.", 2),
            (
                "Equipo Kinlo",
                "Ana: ya quedó la pantalla de vinculación, ¿la revisas?",
                14,
            ),
            ("Diego", "Te paso el archivo en un rato", 38),
        ],
    },
    Seed {
        app: "Calendario",
        tint: (0x4C, 0x8D, 0xFF),
        items: &[("Revisión de diseño", "Hoy a las 17:00 · Sala 2", 12)],
    },
    Seed {
        app: "Gmail",
        tint: (0xEA, 0x43, 0x35),
        items: &[
            (
                "Tu pedido va en camino",
                "Llega mañana entre 10:00 y 14:00.",
                25,
            ),
            (
                "Estado de cuenta de diciembre",
                "Ya puedes consultarlo en línea.",
                130,
            ),
        ],
    },
    Seed {
        app: "Telegram",
        tint: (0x2A, 0xAB, 0xEE),
        items: &[(
            "Club de lectura",
            "Sofía: el viernes comentamos el capítulo 4",
            64,
        )],
    },
    Seed {
        app: "Banco",
        tint: (0x8B, 0x5C, 0xF6),
        items: &[("Compra aprobada", "$249.00 en Librería Centro", 190)],
    },
];

/// Las notificaciones agrupadas por app. Cada grupo guarda su propio modelo de notificaciones
/// para quitar una sin reconstruir la lista (y sin que la UI pierda qué grupo está abierto).
struct Inbox {
    groups: Rc<VecModel<NotificationGroup>>,
    items: RefCell<Vec<Rc<VecModel<NotificationItem>>>>,
    launcher: Rc<Launcher>,
}

impl Inbox {
    fn new(launcher: Rc<Launcher>) -> Self {
        let mut next_id = 0;
        let mut items = Vec::new();
        let groups: Vec<NotificationGroup> = SEED
            .iter()
            .map(|seed| {
                let model = Rc::new(VecModel::from(
                    seed.items
                        .iter()
                        .map(|&(title, text, minutes)| {
                            next_id += 1;
                            NotificationItem {
                                id: next_id,
                                title: title.into(),
                                text: text.into(),
                                minutes_ago: minutes,
                            }
                        })
                        .collect::<Vec<_>>(),
                ));
                items.push(Rc::clone(&model));
                let (r, g, b) = seed.tint;
                NotificationGroup {
                    app: seed.app.into(),
                    icon: Image::default(),
                    tint: Color::from_rgb_u8(r, g, b),
                    items: ModelRc::from(model),
                }
            })
            .collect();

        Self {
            groups: Rc::new(VecModel::from(groups)),
            items: RefCell::new(items),
            launcher,
        }
    }

    fn publish(&self, window: &AppWindow) {
        window.set_notifications(ModelRc::from(Rc::clone(&self.groups)));
        self.refresh(window);
    }

    /// Total y los mensajes pendientes del lanzador.
    fn refresh(&self, window: &AppWindow) {
        let items = self.items.borrow();
        let total: usize = items.iter().map(|model| model.row_count()).sum();
        let messages: usize = self
            .groups
            .iter()
            .zip(items.iter())
            .filter(|(group, _)| MESSAGING.contains(&group.app.as_str()))
            .map(|(_, model)| model.row_count())
            .sum();
        window.set_notification_total(total as i32);
        self.launcher.set_badge(ActionId::Messages, messages as i32);
    }

    fn dismiss_item(&self, group: usize, item: usize) {
        let empty = {
            let items = self.items.borrow();
            let Some(model) = items.get(group) else {
                return;
            };
            if item < model.row_count() {
                model.remove(item);
            }
            model.row_count() == 0
        };
        if empty {
            self.dismiss_group(group);
        }
    }

    fn dismiss_group(&self, group: usize) {
        if group < self.groups.row_count() {
            self.groups.remove(group);
            self.items.borrow_mut().remove(group);
        }
    }

    fn clear(&self) {
        self.groups.clear();
        self.items.borrow_mut().clear();
    }
}

fn wire_inbox(window: &AppWindow, inbox: &Rc<Inbox>) {
    let weak = window.as_weak();
    let from = Rc::clone(inbox);
    window.on_dismiss_notification(move |group, item| {
        let (Ok(group), Ok(item)) = (usize::try_from(group), usize::try_from(item)) else {
            return;
        };
        from.dismiss_item(group, item);
        if let Some(window) = weak.upgrade() {
            from.refresh(&window);
        }
    });
    let weak = window.as_weak();
    let from = Rc::clone(inbox);
    window.on_dismiss_group(move |group| {
        let Ok(group) = usize::try_from(group) else {
            return;
        };
        from.dismiss_group(group);
        if let Some(window) = weak.upgrade() {
            from.refresh(&window);
        }
    });
    let weak = window.as_weak();
    let from = Rc::clone(inbox);
    window.on_clear_notifications(move || {
        from.clear();
        if let Some(window) = weak.upgrade() {
            from.refresh(&window);
        }
    });
    // Archivos recibidos que nadie ha abierto.
    inbox.launcher.set_badge(ActionId::Received, 2);
}

// ── Accesos rápidos ────────────────────────────────────────────────────────────────────────

/// Cuánto suena el celular cuando lo buscas.
const RING_FOR: Duration = Duration::from_secs(6);

fn wire_glance(window: &AppWindow, ringing_until: &Rc<RefCell<Option<Instant>>>) {
    let change = |window: &AppWindow, act: fn(&mut DeviceGlance)| {
        let weak = window.as_weak();
        move || {
            let Some(window) = weak.upgrade() else { return };
            let mut glance = window.get_glance();
            act(&mut glance);
            window.set_glance(glance);
        }
    };
    window.on_cycle_ringer(change(window, |g| {
        g.ringer = match g.ringer {
            RingerMode::Sound => RingerMode::Vibrate,
            RingerMode::Vibrate => RingerMode::Silent,
            RingerMode::Silent => RingerMode::Sound,
        };
    }));
    window.on_toggle_dnd(change(window, |g| g.do_not_disturb = !g.do_not_disturb));
    window.on_toggle_clipboard(change(window, |g| g.clipboard_sync = !g.clipboard_sync));

    // Buscar: suena unos segundos (otro clic lo calla) y la Isla lo cuenta.
    let weak = window.as_weak();
    let until = Rc::clone(ringing_until);
    window.on_ring_phone(move || {
        let Some(window) = weak.upgrade() else { return };
        let mut glance = window.get_glance();
        glance.ringing = !glance.ringing;
        *until.borrow_mut() = glance.ringing.then(|| Instant::now() + RING_FOR);
        window.set_glance(glance);
    });
}

// ── La Isla ────────────────────────────────────────────────────────────────────────────────

/// Cada cuánto se repite la escena de la Isla.
const SCENE: f32 = 70.0;

/// Lo que pasa de paso en una escena que se repite: llega un mensaje, luego una foto y luego
/// algo copiado en el celular. Si el celular está sonando, eso va primero.
fn island_script(window: &AppWindow, ringing_until: Rc<RefCell<Option<Instant>>>) -> Timer {
    let timer = Timer::default();
    let weak = window.as_weak();
    let start = Instant::now();
    timer.start(TimerMode::Repeated, Duration::from_millis(120), move || {
        let Some(window) = weak.upgrade() else { return };

        // El celular deja de sonar solo.
        let ringing = {
            let mut until = ringing_until.borrow_mut();
            if until.is_some_and(|t| Instant::now() >= t) {
                *until = None;
                let mut glance = window.get_glance();
                glance.ringing = false;
                window.set_glance(glance);
            }
            until.is_some()
        };

        let t = start.elapsed().as_secs_f32() % SCENE;
        let activity = if ringing {
            Some(activity(
                ActivityKind::Ringing,
                "",
                "",
                (0xFF, 0xB8, 0x6B),
                0.0,
            ))
        } else {
            scene_at(t)
        };
        match activity {
            Some(activity) => {
                if window.get_activity() != activity {
                    window.set_activity(activity);
                }
                if !window.get_activity_shown() {
                    window.set_activity_shown(true);
                }
            }
            None => {
                if window.get_activity_shown() {
                    window.set_activity_shown(false);
                }
            }
        }
    });
    timer
}

fn scene_at(t: f32) -> Option<IslandActivity> {
    match t {
        t if (6.0..10.5).contains(&t) => Some(activity(
            ActivityKind::Notification,
            "Mamá: ¿Vienes a comer el domingo?",
            "WhatsApp",
            (0x25, 0xD3, 0x66),
            0.0,
        )),
        t if (22.0..26.6).contains(&t) => Some(activity(
            ActivityKind::Transfer,
            "IMG_2041.jpg",
            "",
            (0x7C, 0xF5, 0xC4),
            ((t - 22.0) / 3.0).min(1.0),
        )),
        t if (40.0..43.5).contains(&t) => Some(activity(
            ActivityKind::Clipboard,
            "Av. Reforma 222, piso 4",
            "",
            (0xF2, 0xEF, 0xE8),
            0.0,
        )),
        _ => None,
    }
}

fn activity(
    kind: ActivityKind,
    title: &str,
    detail: &str,
    (r, g, b): (u8, u8, u8),
    progress: f32,
) -> IslandActivity {
    IslandActivity {
        kind,
        title: title.into(),
        detail: detail.into(),
        tint: Color::from_rgb_u8(r, g, b),
        // Pasos de 5 %: la UI anima entre ellos y no hace falta mandar cada cuadro.
        progress: (progress * 20.0).round() / 20.0,
    }
}
