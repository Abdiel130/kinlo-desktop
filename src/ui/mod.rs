// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Une la ventana de Slint con el enlace: muestra el código de vinculación, el estado de cada
//! celular y manda a la red lo que la persona pide. Aquí no hay texto visible: la UI elige las
//! palabras a partir de los estados.

mod compose;
mod demo;
mod hub;
mod island;
mod keyed;
mod launcher;
mod player;
mod sleep_timer;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::about::{self, ThirdParty};
use crate::link::{
    self, Command, Event, LinkHandle, PairingStep, PhoneStatus, PhoneView, SearchHint,
};
use crate::pairing::{self, qr};
use crate::protocol::PROTOCOL_VERSION;
use crate::store::{self, PresenceMode};
use crate::system;
use crate::{
    AboutFacts, AppWindow, DeviceInfo, LicenseItem, LinkStatus, PairingPhase, PhoneItem,
    PresenceMode as UiPresence, SearchHint as UiHint,
};

/// Mantiene vivos el temporizador y el enlace mientras la ventana está abierta.
pub struct Controller {
    _countdown: Timer,
    _link: Option<LinkHandle>,
    _demo: demo::Demo,
    _hub: Rc<RefCell<hub::Hub>>,
    _player: Rc<RefCell<player::Player>>,
}

impl Drop for Controller {
    fn drop(&mut self) {
        hub::release();
        player::release();
    }
}

thread_local! {
    static TICKETS: Cell<u64> = const { Cell::new(0) };
}

/// Número para una orden al celular. Uno solo para toda la UI: así cada respuesta llega a quien
/// la pidió (el hub o el reproductor).
fn next_ticket() -> u64 {
    TICKETS.with(|tickets| {
        let next = tickets.get() + 1;
        tickets.set(next);
        next
    })
}

pub fn attach(window: &AppWindow) -> Controller {
    window.set_this_pc(DeviceInfo {
        name: system::host_name().into(),
        os: system::os_id().into(),
    });
    window.set_code_lifetime(pairing::CODE_LIFETIME_SECS);
    window.set_version(env!("CARGO_PKG_VERSION").into());
    wire_about(window);
    let launcher = launcher::Launcher::attach(window);
    let island = Rc::new(RefCell::new(island::IslandQueue::default()));
    let hub = hub::attach(window, Rc::clone(&launcher), Rc::clone(&island));
    let player = player::attach(window, Rc::clone(&island));
    let demo = demo::attach(window, launcher, island);
    window.set_code_seconds_left(pairing::CODE_LIFETIME_SECS);

    // Con celulares ya vinculados se abre directo en el tablero.
    let has_phones = store::config_dir()
        .and_then(|dir| store::load_phones(&dir))
        .is_ok_and(|phones| !phones.phones.is_empty());
    window.set_inside(has_phones);

    let weak = window.as_weak();
    let link = match link::start(move |event| {
        let _ = weak.upgrade_in_event_loop(move |window| apply(&window, event));
    }) {
        Ok(link) => Some(link),
        Err(error) => {
            log::error!("{error}");
            window.set_link_failed(true);
            None
        }
    };
    if let Some(link) = &link {
        if !has_phones {
            link.send(Command::StartPairing);
        }
        wire_callbacks(window, link);
        hub.borrow_mut().set_link(link.clone());
        player.borrow_mut().set_link(link.clone());
    }

    let countdown = Timer::default();
    let weak = window.as_weak();
    countdown.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        if let Some(window) = weak.upgrade() {
            // El enlace renueva el código; aquí solo se descuenta lo que le queda.
            let left = window.get_code_seconds_left();
            if window.get_phase() == PairingPhase::Waiting && left > 0 {
                window.set_code_seconds_left(left - 1);
            }
        }
    });

    Controller {
        _countdown: countdown,
        _link: link,
        _demo: demo,
        _hub: hub,
        _player: player,
    }
}

/// «Acerca de»: los datos de esta PC se leen cada vez que se abre; el listado de terceros, una
/// sola vez.
fn wire_about(window: &AppWindow) {
    window.set_repository(env!("CARGO_PKG_REPOSITORY").into());
    let third = match ThirdParty::load() {
        Ok(third) => Rc::new(third),
        Err(error) => {
            log::error!("{error}");
            Rc::new(ThirdParty::empty())
        }
    };
    window.set_third_party_count(third.components.len() as i32);
    window.set_licenses(license_rows(&third, ""));

    let weak = window.as_weak();
    let from = Rc::clone(&third);
    window.on_about_opened(move || {
        let Some(window) = weak.upgrade() else { return };
        let facts = about::system_facts();
        window.set_about_facts(AboutFacts {
            host: facts.host.into(),
            os_name: facts.os_name.into(),
            arch: facts.arch.into(),
            networks: facts.networks.into(),
            fingerprint: facts.fingerprint.into(),
            data_dir: facts.data_dir.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            protocol: PROTOCOL_VERSION as i32,
            rustc: env!("KINLO_RUSTC_VERSION").into(),
            slint: from.version_of("slint").unwrap_or_default().into(),
            debug: cfg!(debug_assertions),
        });
    });

    let weak = window.as_weak();
    let from = Rc::clone(&third);
    window.on_search_licenses(move |query| {
        if let Some(window) = weak.upgrade() {
            window.set_licenses(license_rows(&from, &query));
        }
    });

    let weak = window.as_weak();
    window.on_open_license(move |index| {
        let Some(window) = weak.upgrade() else { return };
        let text = match usize::try_from(index) {
            Ok(index) => third.text_of(index).unwrap_or_default(),
            Err(_) => about::reflow(about::OWN_LICENSE),
        };
        window.set_license_text(text.into());
    });

    window.on_open_url(|url| about::open_url(&url));
}

/// El listado de licencias filtrado, con la de Kinlo primero cuando coincide.
fn license_rows(third: &ThirdParty, query: &str) -> ModelRc<LicenseItem> {
    let needle = query.trim().to_lowercase();
    let own = needle.is_empty() || "kinlo gpl-3.0-only".contains(&needle);
    let mut rows = Vec::new();
    if own {
        rows.push(LicenseItem {
            index: -1,
            name: "Kinlo".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            license: "GPL-3.0-only".into(),
            kind: "kinlo".into(),
            authors: "Abdiel Chávez".into(),
            url: env!("CARGO_PKG_REPOSITORY").into(),
        });
    }
    rows.extend(
        third
            .search(query)
            .into_iter()
            .map(|(index, c)| LicenseItem {
                index: index as i32,
                name: c.name.as_str().into(),
                version: c.version.as_str().into(),
                license: c.license.as_str().into(),
                kind: c.kind.as_str().into(),
                authors: c.authors.as_str().into(),
                url: c.url.as_str().into(),
            }),
    );
    ModelRc::from(Rc::new(VecModel::from(rows)))
}

fn wire_callbacks(window: &AppWindow, link: &LinkHandle) {
    let to = link.clone();
    let weak = window.as_weak();
    window.on_pair_another(move || {
        if let Some(window) = weak.upgrade() {
            window.set_phase(PairingPhase::Waiting);
        }
        to.send(Command::StartPairing);
    });
    let to = link.clone();
    window.on_cancel_pairing(move || to.send(Command::StopPairing));

    let on_phone = |window: &AppWindow, make: fn(String) -> Command| {
        let to = link.clone();
        let weak = window.as_weak();
        move |index: i32| {
            if let Some(fingerprint) = weak.upgrade().and_then(|w| fingerprint_at(&w, index)) {
                to.send(make(fingerprint));
            }
        }
    };
    window.on_select_phone(on_phone(window, Command::SetActive));
    window.on_retry(on_phone(window, Command::Retry));
    window.on_unlink(on_phone(window, Command::Unpair));

    let to = link.clone();
    let weak = window.as_weak();
    window.on_set_sweep(move |index, on| {
        let Some(window) = weak.upgrade() else { return };
        if let Some((fingerprint, mut settings)) = settings_at(&window, index) {
            settings.subnet_sweep = on;
            to.send(Command::UpdateSettings(fingerprint, settings));
        }
    });
    let to = link.clone();
    let weak = window.as_weak();
    window.on_set_presence(move |index, mode| {
        let Some(window) = weak.upgrade() else { return };
        if let Some((fingerprint, mut settings)) = settings_at(&window, index) {
            settings.presence = match mode {
                UiPresence::Auto => PresenceMode::Auto,
                UiPresence::Wifi => PresenceMode::Wifi,
                UiPresence::WifiBle => PresenceMode::WifiBle,
            };
            to.send(Command::UpdateSettings(fingerprint, settings));
        }
    });
}

fn fingerprint_at(window: &AppWindow, index: i32) -> Option<String> {
    let row = window.get_phones().row_data(usize::try_from(index).ok()?)?;
    Some(row.fingerprint.to_string())
}

fn settings_at(window: &AppWindow, index: i32) -> Option<(String, store::PhoneSettings)> {
    let row = window.get_phones().row_data(usize::try_from(index).ok()?)?;
    let settings = store::PhoneSettings {
        subnet_sweep: row.sweep,
        presence: match row.presence {
            UiPresence::Auto => PresenceMode::Auto,
            UiPresence::Wifi => PresenceMode::Wifi,
            UiPresence::WifiBle => PresenceMode::WifiBle,
        },
    };
    Some((row.fingerprint.to_string(), settings))
}

/// Aplica un evento del enlace a la ventana (en el hilo de la UI).
fn apply(window: &AppWindow, event: Event) {
    match event {
        Event::Pairing(step) => apply_pairing(window, step),
        Event::Phones { phones, active } => apply_phones(window, phones, active),
        Event::StorageFailed => log::error!("no se pudo guardar la configuración"),
        Event::Notifications(phone, update) => {
            hub::with_hub(|hub| hub.on_notifications(&phone, update));
        }
        Event::Media(phone, update) => {
            player::with_player(|player| player.on_media(&phone, update));
        }
        Event::OrderDone { ticket, result } => {
            let mine = player::with_player(|player| player.order_done(ticket, &result));
            if mine != Some(true) {
                hub::with_hub(|hub| hub.order_done(ticket, result));
            }
        }
    }
}

fn apply_pairing(window: &AppWindow, step: PairingStep) {
    match step {
        PairingStep::Code(payload) => {
            show_code(window, &payload);
            if window.get_phase() != PairingPhase::Linked {
                window.set_phase(PairingPhase::Waiting);
            }
        }
        PairingStep::Linking { phone } => {
            window.set_phone(DeviceInfo {
                name: phone.into(),
                os: "android".into(),
            });
            window.set_phase(PairingPhase::Linking);
        }
        PairingStep::Linked { phone, .. } => {
            window.set_phone(DeviceInfo {
                name: phone.into(),
                os: "android".into(),
            });
            window.set_phase(PairingPhase::Linked);
        }
        PairingStep::Failed => window.set_phase(PairingPhase::Waiting),
    }
}

fn show_code(window: &AppWindow, payload: &str) {
    match qr::shape(payload) {
        Ok(shape) => {
            window.set_qr_commands(SharedString::from(shape.commands));
            window.set_qr_modules(shape.modules as i32);
            window.set_qr_badge_modules(shape.badge_modules as i32);
        }
        Err(error) => log::error!("no se pudo dibujar el código de vinculación: {error}"),
    }
    window.set_code_seconds_left(pairing::CODE_LIFETIME_SECS);
}

fn apply_phones(window: &AppWindow, phones: Vec<PhoneView>, active: Option<String>) {
    let index = active
        .and_then(|fp| phones.iter().position(|p| p.fingerprint == fp))
        .unwrap_or(0);
    let empty = phones.is_empty();
    let active_fp = phones.get(index).map(|p| p.fingerprint.clone());
    hub::with_hub(|hub| hub.set_phones(&phones, active_fp.as_deref()));
    player::with_player(|player| player.set_phones(&phones, active_fp.as_deref()));
    let items: Vec<PhoneItem> = phones.into_iter().map(item).collect();
    window.set_phones(ModelRc::from(Rc::new(VecModel::from(items))));
    window.set_active(index as i32);
    // Sin celulares no hay tablero que mostrar: de vuelta al código.
    if empty && window.get_inside() {
        window.set_inside(false);
        window.set_phase(PairingPhase::Waiting);
        window.invoke_pair_another();
    }
}

fn item(phone: PhoneView) -> PhoneItem {
    let (status, hint) = match phone.status {
        PhoneStatus::NoNetwork => (LinkStatus::NoNetwork, UiHint::NotFound),
        PhoneStatus::Searching(hint) => (LinkStatus::Searching, ui_hint(hint)),
        PhoneStatus::Connecting => (LinkStatus::Connecting, UiHint::NotFound),
        PhoneStatus::Connected => (LinkStatus::Connected, UiHint::NotFound),
        PhoneStatus::WaitingNearby => (LinkStatus::WaitingNearby, UiHint::NotFound),
        PhoneStatus::ScanRequired => (LinkStatus::ScanRequired, UiHint::NotFound),
        PhoneStatus::Rejected => (LinkStatus::Rejected, UiHint::NotFound),
        PhoneStatus::Incompatible => (LinkStatus::Incompatible, UiHint::NotFound),
    };
    PhoneItem {
        fingerprint: phone.fingerprint.into(),
        name: phone.name.into(),
        status,
        hint,
        battery: phone.battery.map_or(-1, |b| i32::from(b.percent)),
        charging: phone.battery.is_some_and(|b| b.charging),
        ble: phone.ble,
        auto_reconnect: phone.auto_reconnect,
        sweep: phone.settings.subnet_sweep,
        presence: match phone.settings.presence {
            PresenceMode::Auto => UiPresence::Auto,
            PresenceMode::Wifi => UiPresence::Wifi,
            PresenceMode::WifiBle => UiPresence::WifiBle,
        },
    }
}

fn ui_hint(hint: SearchHint) -> UiHint {
    match hint {
        SearchHint::NotFound | SearchHint::Rejected => UiHint::NotFound,
        SearchHint::NotListening => UiHint::NotListening,
        SearchHint::NetworkNotAllowed => UiHint::NetworkNotAllowed,
        SearchHint::FilteredAfterReply => UiHint::Filtered,
        SearchHint::Blocked => UiHint::Blocked,
    }
}
