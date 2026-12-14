// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Contenido de muestra del tablero mientras el protocolo no transporta el estado del celular
//! (las notificaciones y los mensajes ya son reales: `hub`; la música también: `player`). Tiene
//! la misma forma que tendrá el real: cuando llegue cada mensaje del protocolo, su parte de aquí
//! se reemplaza por el dato verdadero y la UI no cambia.
//!
//! Los nombres y textos de aquí son *contenido* (lo que mandaría el celular), no textos de la
//! interfaz: esos siguen en los `.slint`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{Color, ComponentHandle, Timer, TimerMode};

use super::island::IslandQueue;
use super::launcher::Launcher;
use crate::{ActionId, ActivityKind, AppWindow, DeviceGlance, IslandActivity, RingerMode};

/// Mantiene vivos los temporizadores de la muestra.
pub struct Demo {
    _timers: Vec<Timer>,
}

pub fn attach(
    window: &AppWindow,
    launcher: Rc<Launcher>,
    island: Rc<RefCell<IslandQueue>>,
) -> Demo {
    // Archivos recibidos que nadie ha abierto.
    launcher.set_badge(ActionId::Received, 2);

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

    let island = island_script(window, ringing_until, island);

    Demo {
        _timers: vec![island],
    }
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

/// Lo que pasa de paso en una escena que se repite: llega una foto y luego algo copiado en el
/// celular. Si el celular está sonando, eso va primero; luego lo real (notificaciones y
/// mensajes, de `queue`), y la escena solo cuando no hay nada de eso.
fn island_script(
    window: &AppWindow,
    ringing_until: Rc<RefCell<Option<Instant>>>,
    queue: Rc<RefCell<IslandQueue>>,
) -> Timer {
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
        let real = queue.borrow_mut().current(Instant::now()).cloned();
        let activity = if ringing {
            Some(activity(
                ActivityKind::Ringing,
                "",
                "",
                (0xFF, 0xB8, 0x6B),
                0.0,
            ))
        } else {
            real.or_else(|| scene_at(t))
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
        ..Default::default()
    }
}
