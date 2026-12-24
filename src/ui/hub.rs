// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! El hub de comunicación en la UI: las notificaciones de cada celular, los avisos del sistema,
//! lo que la Isla cuenta, los chats de «Mensajes» y los envíos.
//!
//! Vive en el hilo de la UI. El enlace le entrega lo que llega del celular y él lo convierte en
//! modelos de Slint, actualizados por llave para que nada salte. Todo queda en memoria y se
//! borra al perder la sesión.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{
    Color, ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode,
    VecModel,
};

use super::compose::{self, Directory, Hit};
use super::island::IslandQueue;
use super::keyed::{self, Keyed};
use super::launcher::Launcher;
use crate::link::{Command, LinkHandle, OrderError, OrderResult, PhoneStatus, PhoneView};
use crate::notify::inbox::{Herald, Inbox};
use crate::notify::toast::{Toast, ToastAction, ToastId, Toaster, Words};
use crate::notify::{AppMeta, MediaKind, MediaRef, Notice, NotifUpdate, Picture};
use crate::protocol::message::{
    ContactBook, Delivery, Keys, Message, NotifMediaRequest, NotifMediaResult, Reply, SendMessage,
};
use crate::{
    ActionId, ActivityKind, Ambient, AppWindow, ChannelChoice, ChatBubble, ChatItem, ChatThread,
    ContactRow, ContactsState, IslandActivity, MediaViewer, MessageCenter, NotifMediaKind,
    NotificationGroup, NotificationItem, NumberChoice, Recipient, SendProblem, SendState,
    ToastWords,
};

/// Lo que dura la animación de salida antes de barrer las filas que se van.
const SWEEP_AFTER: Duration = Duration::from_millis(620);
/// Cada cuánto se rehace el «hace cuánto».
const CLOCK_TICK: Duration = Duration::from_secs(30);
/// Cuánto se queda a la vista «enviado» antes de volver al estado de reposo.
const STATE_LINGER: Duration = Duration::from_millis(3200);
/// Color de lo que falló en la Isla (siempre oscura).
const FAILED_TINT: (u8, u8, u8) = (0xFF, 0x7A, 0x66);
const SENT_TINT: (u8, u8, u8) = (0x7C, 0xF5, 0xC4);

thread_local! {
    static HUB: RefCell<Option<Rc<RefCell<Hub>>>> = const { RefCell::new(None) };
}

/// Suelta el hub al cerrar la ventana: así se retiran los avisos que quedaron en el sistema (los
/// `thread_local` del hilo principal no se liberan solos al salir).
pub fn release() {
    let hub = HUB.with(|cell| cell.borrow_mut().take());
    drop(hub);
}

/// Corre `f` con el hub, si existe y no está ocupado (nunca se llama a sí mismo).
pub fn with_hub(f: impl FnOnce(&mut Hub)) {
    let hub = HUB.with(|cell| cell.borrow().clone());
    let Some(hub) = hub else { return };
    match hub.try_borrow_mut() {
        Ok(mut hub) => f(&mut hub),
        Err(_) => log::error!("el hub de mensajes se llamó a sí mismo"),
    }
}

/// Una orden en vuelo y qué hacer con su respuesta.
enum Pending {
    Dismiss,
    Reply {
        phone: String,
        key: String,
        text: String,
        title: String,
        from_toast: bool,
    },
    Contacts {
        phone: String,
    },
    Send {
        phone: String,
        name: String,
        channel: String,
    },
    NotifMedia {
        phone: String,
        id: String,
        full: bool,
    },
}

/// A quién va el mensaje nuevo.
struct Chosen {
    name: String,
    numbers: Vec<String>,
    /// Ids de los canales en el orden de la UI.
    channels: Vec<String>,
}

/// Las imágenes del celular ya convertidas para Slint: se convierten una sola vez.
#[derive(Default)]
struct Images {
    map: HashMap<usize, (Arc<[u8]>, Image)>,
    used: HashSet<usize>,
}

impl Images {
    fn get(&mut self, picture: &Picture) -> Image {
        let id = Arc::as_ptr(&picture.rgba).cast::<u8>() as usize;
        self.used.insert(id);
        if let Some((_, image)) = self.map.get(&id) {
            return image.clone();
        }
        let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            &picture.rgba,
            picture.width,
            picture.height,
        );
        let image = Image::from_rgba8(buffer);
        self.map
            .insert(id, (Arc::clone(&picture.rgba), image.clone()));
        image
    }

    fn get_opt(&mut self, picture: Option<&Picture>) -> Image {
        picture.map(|p| self.get(p)).unwrap_or_default()
    }

    /// Suelta las que ya no se usaron en la última vuelta.
    fn prune(&mut self) {
        let used = std::mem::take(&mut self.used);
        self.map.retain(|id, _| used.contains(id));
    }
}

#[derive(Clone)]
struct PhoneRef {
    fingerprint: String,
    name: String,
    connected: bool,
}

pub struct Hub {
    window: slint::Weak<AppWindow>,
    link: Option<LinkHandle>,
    launcher: Rc<Launcher>,
    island: Rc<RefCell<IslandQueue>>,
    toaster: Toaster,
    focused: Rc<Cell<bool>>,

    phones: Vec<PhoneRef>,
    active: Option<String>,
    inboxes: HashMap<String, Inbox>,
    herald: Herald,
    images: Images,
    /// Miniaturas de adjuntos de notificaciones ya decodificadas, por `(celular, id)`.
    media_thumbs: HashMap<(String, String), Picture>,
    /// Última imagen grande abierta en el visor, soltada al cerrar.
    media_full: Option<((String, String), Picture)>,
    /// Pedidos de adjuntos en vuelo `(celular, id, full)`.
    media_in_flight: HashSet<(String, String, bool)>,
    /// Adjuntos que el celular no pudo entregar, para no insistir en bucle.
    media_failed: HashSet<(String, String, bool)>,

    groups: Rc<VecModel<NotificationGroup>>,
    group_items: HashMap<String, Rc<VecModel<NotificationItem>>>,
    chats: Rc<VecModel<ChatItem>>,
    bubbles: Rc<VecModel<ChatBubble>>,
    /// Respuestas mandadas desde aquí que el chat del celular aún no muestra, por llave.
    echoes: HashMap<String, Vec<(String, Instant)>>,

    orders: HashMap<u64, Pending>,

    directory: Option<Directory>,
    query: String,
    hits: Vec<Hit>,
    results: Rc<VecModel<ContactRow>>,
    numbers: Rc<VecModel<NumberChoice>>,
    channels: Rc<VecModel<ChannelChoice>>,
    chosen: Option<Chosen>,

    sweeper: Timer,
    clock: Timer,
    reply_reset: Timer,
    compose_reset: Timer,
}

/// Crea el hub y lo conecta con la ventana.
pub fn attach(
    window: &AppWindow,
    launcher: Rc<Launcher>,
    island: Rc<RefCell<IslandQueue>>,
) -> Rc<RefCell<Hub>> {
    let words = window.global::<ToastWords>();
    let words = Words {
        open: words.get_open().into(),
        reply: words.get_reply().into(),
        reply_placeholder: words.get_reply_placeholder().into(),
        send: words.get_send().into(),
    };
    // Los avisos responden desde su propio hilo: lo que hicieron se atiende en la UI.
    let toaster = Toaster::start(
        words,
        Box::new(|action| {
            let _ = slint::invoke_from_event_loop(move || on_toast(action));
        }),
    );

    let focused = Rc::new(Cell::new(true));
    track_focus(window, &focused);

    let hub = Hub {
        window: window.as_weak(),
        link: None,
        launcher,
        island,
        toaster,
        focused,
        phones: Vec::new(),
        active: None,
        inboxes: HashMap::new(),
        herald: Herald::default(),
        images: Images::default(),
        media_thumbs: HashMap::new(),
        media_full: None,
        media_in_flight: HashSet::new(),
        media_failed: HashSet::new(),
        groups: Rc::new(VecModel::default()),
        group_items: HashMap::new(),
        chats: Rc::new(VecModel::default()),
        bubbles: Rc::new(VecModel::default()),
        echoes: HashMap::new(),
        orders: HashMap::new(),
        directory: None,
        query: String::new(),
        hits: Vec::new(),
        results: Rc::new(VecModel::default()),
        numbers: Rc::new(VecModel::default()),
        channels: Rc::new(VecModel::default()),
        chosen: None,
        sweeper: Timer::default(),
        clock: Timer::default(),
        reply_reset: Timer::default(),
        compose_reset: Timer::default(),
    };
    window.set_notifications(ModelRc::from(Rc::clone(&hub.groups)));
    let center = window.global::<MessageCenter>();
    center.set_chats(ModelRc::from(Rc::clone(&hub.chats)));
    center.set_bubbles(ModelRc::from(Rc::clone(&hub.bubbles)));
    center.set_results(ModelRc::from(Rc::clone(&hub.results)));
    center.set_channels(ModelRc::from(Rc::clone(&hub.channels)));

    hub.clock.start(TimerMode::Repeated, CLOCK_TICK, || {
        with_hub(Hub::refresh);
    });

    let hub = Rc::new(RefCell::new(hub));
    HUB.with(|cell| *cell.borrow_mut() = Some(Rc::clone(&hub)));
    wire(window);
    hub.borrow().refresh_counts();
    hub
}

/// Sabe si la ventana tiene el foco: con ella al frente, la Isla basta y no hace falta avisar
/// en el sistema.
fn track_focus(window: &AppWindow, focused: &Rc<Cell<bool>>) {
    use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
    let focused = Rc::clone(focused);
    let weak = window.as_weak();
    // Tapada por completo por otras ventanas (solo X11 y macOS lo avisan).
    let occluded = Cell::new(false);
    window.window().on_winit_window_event(move |shown, event| {
        match event {
            WindowEvent::Focused(now) => focused.set(*now),
            WindowEvent::Occluded(now) => occluded.set(*now),
            // Al minimizar, Windows la deja en 0x0.
            WindowEvent::Resized(_) => {}
            _ => return EventResult::Propagate,
        }
        // Lo que se mueve sin parar solo corre mientras la ventana se ve, tenga o no el foco:
        // minimizada o tapada, se queda quieto y deja de redibujarse (ver `Ambient`).
        let size = shown.size();
        let hidden = occluded.get() || shown.is_minimized() || size.width == 0 || size.height == 0;
        if let Some(window) = weak.upgrade() {
            let ambient = window.global::<Ambient>();
            if ambient.get_awake() == hidden {
                ambient.set_awake(!hidden);
            }
        }
        EventResult::Propagate
    });
}

fn wire(window: &AppWindow) {
    window.on_dismiss_notification(|key| with_hub(|hub| hub.dismiss(&[key.to_string()])));
    window.on_dismiss_group(|app| with_hub(|hub| hub.dismiss_app(&app)));
    window.on_clear_notifications(|| with_hub(Hub::dismiss_all));

    let center = window.global::<MessageCenter>();
    center.on_select_chat(|key| with_hub(|hub| hub.select_chat(&key)));
    center.on_send_reply(|key, text| with_hub(|hub| hub.reply_from_page(&key, &text)));
    center.on_compose_opened(|| with_hub(Hub::compose_opened));
    center.on_search(|query| with_hub(|hub| hub.search(&query)));
    center.on_pick(|index| with_hub(|hub| hub.pick(index)));
    center.on_clear_recipient(|| with_hub(Hub::clear_recipient));
    center.on_send(|channel, number, text| {
        with_hub(|hub| hub.send_new(&channel, number, &text));
    });

    let viewer = window.global::<MediaViewer>();
    viewer.on_open_media(|id| with_hub(|hub| hub.open_media(&id)));
    viewer.on_close_media(|| with_hub(Hub::close_media));
}

/// Lo que se hizo con un aviso del sistema (en el hilo de la UI).
fn on_toast(action: ToastAction) {
    let mut open = None;
    with_hub(|hub| match action {
        ToastAction::Open(id) => {
            hub.raise();
            let chat = hub.active.as_deref() == Some(id.phone.as_str())
                && hub
                    .inboxes
                    .get(&id.phone)
                    .and_then(|inbox| inbox.get(&id.key))
                    .is_some_and(Notice::is_chat);
            if chat {
                open = Some(id.key);
            }
        }
        ToastAction::Reply(id, text) => hub.reply(&id.phone, &id.key, &text, true),
    });
    // Fuera del hub: abrir el chat vuelve a llamarlo.
    if let Some(key) = open
        && let Some(window) = with_window()
    {
        window.invoke_open_chat(key.into());
    }
}

fn with_window() -> Option<AppWindow> {
    HUB.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|hub| hub.try_borrow().ok().and_then(|hub| hub.window.upgrade()))
    })
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::from_rgb_u8(r, g, b)
}

fn media_kind_of(media: Option<&MediaRef>) -> NotifMediaKind {
    match media.map(|m| m.kind) {
        None => NotifMediaKind::None,
        Some(MediaKind::Image) => NotifMediaKind::Image,
        Some(MediaKind::Sticker) => NotifMediaKind::Sticker,
    }
}

fn minutes_since(at: Instant, now: Instant) -> i32 {
    i32::try_from(now.saturating_duration_since(at).as_secs() / 60).unwrap_or(i32::MAX)
}

fn problem_of(error: &OrderError) -> SendProblem {
    match error {
        OrderError::Disconnected => SendProblem::Offline,
        OrderError::Timeout => SendProblem::Timeout,
        OrderError::Refused(code) => match code.as_str() {
            "no_access" => SendProblem::NoAccess,
            "not_found" => SendProblem::NotFound,
            "cannot_reply" => SendProblem::CannotReply,
            "unavailable" => SendProblem::Unavailable,
            _ => SendProblem::Failed,
        },
    }
}

impl Keyed for NotificationItem {
    fn key(&self) -> &str {
        &self.key
    }
    fn leaving(&self) -> bool {
        self.leaving
    }
    fn set_leaving(&mut self, leaving: bool) {
        self.leaving = leaving;
    }
}

impl Keyed for NotificationGroup {
    fn key(&self) -> &str {
        &self.app_id
    }
    fn leaving(&self) -> bool {
        self.leaving
    }
    fn set_leaving(&mut self, leaving: bool) {
        self.leaving = leaving;
    }
}

impl Keyed for ChatItem {
    fn key(&self) -> &str {
        &self.key
    }
    fn leaving(&self) -> bool {
        self.leaving
    }
    fn set_leaving(&mut self, leaving: bool) {
        self.leaving = leaving;
    }
}

impl Hub {
    pub fn set_link(&mut self, link: LinkHandle) {
        self.link = Some(link);
    }

    // ── Celulares ─────────────────────────────────────────────────────────────────────────

    /// Llegó la lista de celulares: quién está al mando y quién conectado.
    pub fn set_phones(&mut self, phones: &[PhoneView], active: Option<&str>) {
        self.phones = phones
            .iter()
            .map(|p| PhoneRef {
                fingerprint: p.fingerprint.clone(),
                name: p.name.clone(),
                connected: p.status == PhoneStatus::Connected,
            })
            .collect();
        let active = active
            .filter(|fp| phones.iter().any(|p| p.fingerprint == *fp))
            .or_else(|| phones.first().map(|p| p.fingerprint.as_str()))
            .map(str::to_owned);
        if active != self.active {
            self.active = active;
            self.forget_active_state();
            self.island.borrow_mut().clear();
            self.refresh();
        }
        // Un celular que ya no está vinculado no deja nada atrás.
        let known: HashSet<&str> = phones.iter().map(|p| p.fingerprint.as_str()).collect();
        let gone: Vec<String> = self
            .inboxes
            .keys()
            .filter(|fp| !known.contains(fp.as_str()))
            .cloned()
            .collect();
        for fp in gone {
            self.inboxes.remove(&fp);
            self.forget_phone_media(&fp);
            self.toaster.close_phone(&fp);
        }
    }

    fn phone_name(&self, fingerprint: &str) -> String {
        self.phones
            .iter()
            .find(|p| p.fingerprint == fingerprint)
            .map(|p| p.name.clone())
            .unwrap_or_default()
    }

    fn active_connected(&self) -> bool {
        self.phones
            .iter()
            .any(|p| Some(&p.fingerprint) == self.active.as_ref() && p.connected)
    }

    /// Lo de «Mensajes» que pertenece al celular al mando: se olvida al cambiar de celular o
    /// al perder la sesión.
    fn forget_active_state(&mut self) {
        self.echoes.clear();
        self.directory = None;
        self.hits.clear();
        self.chosen = None;
        self.media_full = None;
        self.results.set_vec(Vec::new());
        self.channels.set_vec(Vec::new());
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_selected("".into());
            center.set_thread(ChatThread::default());
            center.set_has_recipient(false);
            center.set_recipient(Recipient::default());
            center.set_contacts_state(ContactsState::Idle);
            center.set_reply_state(SendState::Idle);
            center.set_compose_state(SendState::Idle);
            self.bubbles.set_vec(Vec::new());
            let viewer = window.global::<MediaViewer>();
            viewer.set_open(false);
            viewer.set_id("".into());
            viewer.set_image(Image::default());
            viewer.set_loading(false);
        }
    }

    fn forget_phone_media(&mut self, phone: &str) {
        self.media_thumbs.retain(|(fp, _), _| fp != phone);
        self.media_in_flight.retain(|(fp, _, _)| fp != phone);
        self.media_failed.retain(|(fp, _, _)| fp != phone);
        if self
            .media_full
            .as_ref()
            .is_some_and(|((fp, _), _)| fp == phone)
        {
            self.media_full = None;
        }
    }

    // ── Notificaciones ───────────────────────────────────────────────────────────────────

    /// Llegó algo de las notificaciones de un celular.
    pub fn on_notifications(&mut self, phone: &str, update: NotifUpdate) {
        let is_active = self.active.as_deref() == Some(phone);
        match &update {
            NotifUpdate::Posted { item, alert } => {
                if self.herald.should_announce(phone, item, *alert) {
                    self.announce(phone, item);
                }
            }
            NotifUpdate::Removed(keys) => {
                for key in keys {
                    self.herald.forget(phone, key);
                    self.toaster.close(ToastId {
                        phone: phone.to_owned(),
                        key: key.clone(),
                    });
                    if is_active {
                        self.island.borrow_mut().forget(key);
                    }
                }
            }
            NotifUpdate::Gone => {
                // Sin sesión no queda ni un aviso de este celular en el sistema.
                self.toaster.close_phone(phone);
                if is_active {
                    self.island.borrow_mut().clear();
                    self.forget_active_state();
                }
            }
            NotifUpdate::Snapshot { .. } | NotifUpdate::App(_) => {}
        }
        if matches!(update, NotifUpdate::Gone) {
            self.inboxes.remove(phone);
            self.forget_phone_media(phone);
        } else {
            self.inboxes
                .entry(phone.to_owned())
                .or_default()
                .apply(update);
        }
        if is_active {
            self.refresh();
        }
    }

    /// Una notificación nueva que merece aviso: la Isla si es del celular al mando y, si la
    /// ventana no está al frente, también el sistema.
    fn announce(&mut self, phone: &str, notice: &Notice) {
        let app = self.inboxes.get(phone).map_or_else(
            || AppMeta::unknown(&notice.app),
            |inbox| inbox.app(&notice.app),
        );
        if self.active.as_deref() == Some(phone) {
            let picture = notice.avatar.as_ref().or(app.icon.as_ref());
            let activity = IslandActivity {
                kind: ActivityKind::Notification,
                title: format!("{}: {}", notice.title, notice.preview()).into(),
                detail: app.name.clone().into(),
                tint: rgb(app.tint.unwrap_or_else(|| compose::tint_for(&app.app))),
                progress: 0.0,
                image: self.images.get_opt(picture),
                key: if notice.is_chat() {
                    notice.key.clone().into()
                } else {
                    "".into()
                },
            };
            self.island.borrow_mut().push(activity, Instant::now());
        }
        let visible = self
            .window
            .upgrade()
            .is_some_and(|w| w.window().is_visible() && !w.window().is_minimized());
        if visible && self.focused.get() {
            return;
        }
        self.toaster.show(Toast {
            id: ToastId {
                phone: phone.to_owned(),
                key: notice.key.clone(),
            },
            app: app.name.clone(),
            phone_name: self.phone_name(phone),
            title: notice.title.clone(),
            body: notice.preview().to_owned(),
            image: notice.avatar.clone().or(app.icon),
            can_reply: notice.can_reply,
            chat: notice.is_chat(),
        });
    }

    /// Descartar desde la PC: se quita aquí ya (la UI ya animó la salida) y se le pide al
    /// celular que la quite allá.
    fn dismiss(&mut self, keys: &[String]) {
        let Some(phone) = self.active.clone() else {
            return;
        };
        for key in keys {
            for model in self.group_items.values() {
                keyed::remove(model, key);
            }
            self.toaster.close(ToastId {
                phone: phone.clone(),
                key: key.clone(),
            });
            self.island.borrow_mut().forget(key);
        }
        if let Some(inbox) = self.inboxes.get_mut(&phone) {
            inbox.remove(keys);
        }
        if !keys.is_empty() {
            self.order(
                &phone,
                Message::NotifDismiss(Keys {
                    keys: keys.to_vec(),
                }),
                Pending::Dismiss,
            );
        }
        self.refresh();
    }

    fn dismiss_app(&mut self, app: &str) {
        let keys: Vec<String> = self
            .active_inbox()
            .map(|inbox| {
                inbox
                    .groups()
                    .into_iter()
                    .filter(|g| g.app.app == app)
                    .flat_map(|g| g.notices.into_iter().map(|n| n.key.clone()))
                    .collect()
            })
            .unwrap_or_default();
        keyed::remove(&self.groups, app);
        self.group_items.remove(app);
        self.dismiss(&keys);
    }

    fn dismiss_all(&mut self) {
        let keys = self.active_inbox().map(Inbox::keys).unwrap_or_default();
        self.groups.set_vec(Vec::new());
        self.group_items.clear();
        self.dismiss(&keys);
    }

    fn active_inbox(&self) -> Option<&Inbox> {
        self.active.as_ref().and_then(|fp| self.inboxes.get(fp))
    }

    // ── Modelos ──────────────────────────────────────────────────────────────────────────

    fn item_of(
        images: &mut Images,
        thumbs: &HashMap<(String, String), Picture>,
        phone: &str,
        notice: &Notice,
        now: Instant,
    ) -> NotificationItem {
        let media = notice.latest_media();
        let media_image = media
            .and_then(|m| thumbs.get(&(phone.to_owned(), m.id.clone())))
            .map(|p| images.get(p))
            .unwrap_or_default();
        NotificationItem {
            key: notice.key.clone().into(),
            title: notice.title.clone().into(),
            text: notice.preview().into(),
            minutes_ago: minutes_since(notice.at, now),
            avatar: images.get_opt(notice.avatar.as_ref()),
            media_id: media.map(|m| m.id.as_str()).unwrap_or_default().into(),
            media_kind: media_kind_of(media),
            media_image,
            media_width: media.map_or(0, |m| i32::try_from(m.width).unwrap_or(0)),
            media_height: media.map_or(0, |m| i32::try_from(m.height).unwrap_or(0)),
            chat: notice.is_chat(),
            can_reply: notice.can_reply,
            leaving: false,
        }
    }

    /// Lleva lo del celular al mando a la UI: notificaciones, chats y el chat abierto.
    pub fn refresh(&mut self) {
        let now = Instant::now();
        let empty = Inbox::default();
        let active_phone = self.active.clone().unwrap_or_default();
        let inbox = self
            .active
            .as_ref()
            .and_then(|fp| self.inboxes.get(fp))
            .unwrap_or(&empty);
        let images = &mut self.images;
        let thumbs = &self.media_thumbs;
        let mut pending = false;
        let mut wanted_thumbs = Vec::new();
        let mut alive_media = HashSet::new();

        let mut groups = Vec::new();
        for group in inbox.groups() {
            let items: Vec<NotificationItem> = group
                .notices
                .iter()
                .map(|notice| {
                    for id in notice.media_ids() {
                        alive_media.insert(id.to_owned());
                    }
                    if let Some(media) = notice.latest_media() {
                        wanted_thumbs.push(media.id.clone());
                    }
                    Self::item_of(images, thumbs, &active_phone, notice, now)
                })
                .collect();
            let model = Rc::clone(
                self.group_items
                    .entry(group.app.app.clone())
                    .or_insert_with(|| Rc::new(VecModel::default())),
            );
            pending |= keyed::sync(&model, &items);
            groups.push(NotificationGroup {
                app_id: group.app.app.clone().into(),
                app: group.app.name.clone().into(),
                icon: images.get_opt(group.app.icon.as_ref()),
                tint: rgb(group
                    .app
                    .tint
                    .unwrap_or_else(|| compose::tint_for(&group.app.app))),
                latest: items.first().cloned().unwrap_or_default(),
                count: items.len() as i32,
                items: ModelRc::from(model),
                leaving: false,
            });
        }
        pending |= keyed::sync(&self.groups, &groups);

        let chats: Vec<ChatItem> = inbox
            .chats()
            .into_iter()
            .map(|notice| {
                let app = inbox.app(&notice.app);
                ChatItem {
                    key: notice.key.clone().into(),
                    title: notice.title.clone().into(),
                    preview: notice.preview().into(),
                    app: app.name.clone().into(),
                    icon: images.get_opt(app.icon.as_ref()),
                    tint: rgb(app.tint.unwrap_or_else(|| compose::tint_for(&app.app))),
                    avatar: images.get_opt(notice.avatar.as_ref()),
                    minutes_ago: minutes_since(notice.at, now),
                    leaving: false,
                }
            })
            .collect();
        pending |= keyed::sync(&self.chats, &chats);

        if pending {
            self.sweeper
                .start(TimerMode::SingleShot, SWEEP_AFTER, || with_hub(Hub::sweep));
        }
        if !active_phone.is_empty() {
            self.media_thumbs
                .retain(|(fp, id), _| fp != &active_phone || alive_media.contains(id));
            self.media_failed
                .retain(|(fp, id, _)| fp != &active_phone || alive_media.contains(id));
            for id in wanted_thumbs {
                self.request_media(&active_phone, &id, false);
            }
        }
        self.refresh_thread(now);
        self.images.prune();
        self.refresh_counts();
    }

    fn refresh_counts(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let inbox = self.active_inbox();
        window.set_notification_total(inbox.map_or(0, Inbox::len) as i32);
        window.set_notifications_blocked(inbox.and_then(Inbox::access) == Some(false));
        let chats = inbox.map_or(0, |inbox| inbox.chats().len());
        self.launcher.set_badge(ActionId::Messages, chats as i32);
    }

    /// Quita lo que terminó de irse.
    fn sweep(&mut self) {
        keyed::sweep(&self.groups);
        let alive: HashSet<String> = self.groups.iter().map(|g| g.app_id.to_string()).collect();
        self.group_items.retain(|app, _| alive.contains(app));
        for model in self.group_items.values() {
            keyed::sweep(model.as_ref());
        }
        keyed::sweep(&self.chats);
    }

    // ── Chats ────────────────────────────────────────────────────────────────────────────

    /// La UI ya marcó cuál; aquí se pinta.
    fn select_chat(&mut self, _key: &str) {
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_reply_state(SendState::Idle);
            center.set_reply_problem(SendProblem::None);
        }
        // Otro chat: sus globos entran de nuevo.
        self.bubbles.set_vec(Vec::new());
        self.refresh_thread(Instant::now());
    }

    /// Pinta el chat abierto. Si su notificación se fue, se queda a la vista pero cerrado.
    fn refresh_thread(&mut self, now: Instant) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let center = window.global::<MessageCenter>();
        let key = center.get_selected().to_string();
        if key.is_empty() {
            return;
        }
        let found = self
            .active
            .as_ref()
            .and_then(|fp| self.inboxes.get(fp))
            .and_then(|inbox| inbox.get(&key).map(|n| (n.clone(), inbox.app(&n.app))));
        let Some((notice, app)) = found else {
            let mut thread = center.get_thread();
            if thread.key == key.as_str() && !thread.closed {
                thread.closed = true;
                center.set_thread(thread);
            }
            return;
        };
        let senders: HashSet<&str> = notice
            .messages
            .iter()
            .filter(|m| !m.me)
            .map(|m| m.sender.as_str())
            .collect();
        let thread = ChatThread {
            key: notice.key.clone().into(),
            title: notice.title.clone().into(),
            app: app.name.clone().into(),
            icon: self.images.get_opt(app.icon.as_ref()),
            tint: rgb(app.tint.unwrap_or_else(|| compose::tint_for(&app.app))),
            avatar: self.images.get_opt(notice.avatar.as_ref()),
            can_reply: notice.can_reply,
            group: senders.len() > 1,
            closed: false,
        };
        if center.get_thread() != thread {
            center.set_thread(thread);
        }
        let active_phone = self.active.clone().unwrap_or_default();
        let mut wanted = Vec::new();
        for msg in &notice.messages {
            if let Some(media) = &msg.media {
                wanted.push(media.id.clone());
            }
        }
        if notice.messages.is_empty()
            && let Some(media) = &notice.media
        {
            wanted.push(media.id.clone());
        }
        if !active_phone.is_empty() {
            for id in wanted {
                self.request_media(&active_phone, &id, false);
            }
        }
        let bubbles = self.bubbles_of(&active_phone, &notice, now);
        keyed::extend_or_replace(&self.bubbles, bubbles);
    }

    /// Los globos de un chat: lo que trae la notificación y, al final, lo que se respondió desde
    /// aquí y el chat aún no muestra.
    fn bubbles_of(&mut self, phone: &str, notice: &Notice, now: Instant) -> Vec<ChatBubble> {
        let mut lines: Vec<(String, String, bool, Instant, bool, Option<MediaRef>)> =
            if notice.messages.is_empty() {
                vec![(
                    notice.title.clone(),
                    notice.text.clone(),
                    false,
                    notice.at,
                    false,
                    notice.media.clone(),
                )]
            } else {
                notice
                    .messages
                    .iter()
                    .map(|m| {
                        (
                            m.sender.clone(),
                            m.text.clone(),
                            m.me,
                            m.at,
                            false,
                            m.media.clone(),
                        )
                    })
                    .collect()
            };
        // Un eco que el chat ya muestra como propio sobra.
        if let Some(echoes) = self.echoes.get_mut(&notice.key) {
            echoes.retain(|(text, _)| {
                !notice
                    .messages
                    .iter()
                    .any(|m| m.me && m.text.trim() == text.trim())
            });
            lines.extend(
                echoes
                    .iter()
                    .map(|(text, at)| (String::new(), text.clone(), true, *at, true, None)),
            );
        }
        let mut previous: Option<(String, bool)> = None;
        lines
            .into_iter()
            .map(|(sender, text, me, at, echo, media)| {
                let first = previous.as_ref() != Some(&(sender.clone(), me));
                previous = Some((sender.clone(), me));
                let media_image = media
                    .as_ref()
                    .and_then(|m| self.media_thumbs.get(&(phone.to_owned(), m.id.clone())))
                    .map(|p| self.images.get(p))
                    .unwrap_or_default();
                ChatBubble {
                    sender: sender.into(),
                    text: text.into(),
                    me,
                    minutes_ago: minutes_since(at, now),
                    first,
                    echo,
                    media_id: media
                        .as_ref()
                        .map(|m| m.id.as_str())
                        .unwrap_or_default()
                        .into(),
                    media_kind: media_kind_of(media.as_ref()),
                    media_image,
                    media_width: media
                        .as_ref()
                        .map_or(0, |m| i32::try_from(m.width).unwrap_or(0)),
                    media_height: media
                        .as_ref()
                        .map_or(0, |m| i32::try_from(m.height).unwrap_or(0)),
                }
            })
            .collect()
    }

    // ── Adjuntos de notificaciones ───────────────────────────────────────────────────────

    fn request_media(&mut self, phone: &str, id: &str, full: bool) {
        if id.is_empty() || !self.active_connected() {
            return;
        }
        let key = (phone.to_owned(), id.to_owned());
        if !full && self.media_thumbs.contains_key(&key) {
            return;
        }
        if full
            && self
                .media_full
                .as_ref()
                .is_some_and(|(cached, _)| cached == &key)
        {
            return;
        }
        let flight = (phone.to_owned(), id.to_owned(), full);
        if self.media_in_flight.contains(&flight) || self.media_failed.contains(&flight) {
            return;
        }
        self.media_in_flight.insert(flight);
        self.order(
            phone,
            Message::NotifMediaRequest(NotifMediaRequest {
                id: id.to_owned(),
                size: if full { "full" } else { "thumb" }.to_owned(),
            }),
            Pending::NotifMedia {
                phone: phone.to_owned(),
                id: id.to_owned(),
                full,
            },
        );
    }

    fn open_media(&mut self, id: &str) {
        let Some(phone) = self.active.clone() else {
            return;
        };
        let key = (phone.clone(), id.to_owned());
        if let Some((_, picture)) = self.media_full.as_ref().filter(|(k, _)| k == &key) {
            let image = self.images.get(picture);
            if let Some(window) = self.window.upgrade() {
                let viewer = window.global::<MediaViewer>();
                viewer.set_image(image);
                viewer.set_loading(false);
            }
            return;
        }
        let failed = self
            .media_failed
            .contains(&(phone.clone(), id.to_owned(), true));
        if failed || !self.active_connected() {
            if let Some(window) = self.window.upgrade() {
                window.global::<MediaViewer>().set_loading(false);
            }
            return;
        }
        self.request_media(&phone, id, true);
    }

    fn close_media(&mut self) {
        self.media_full = None;
        if let Some(window) = self.window.upgrade() {
            let viewer = window.global::<MediaViewer>();
            viewer.set_image(Image::default());
            viewer.set_loading(false);
        }
    }

    fn notif_media_done(&mut self, phone: &str, id: &str, full: bool, result: OrderResult) {
        self.media_in_flight
            .remove(&(phone.to_owned(), id.to_owned(), full));
        let decoded = result
            .map_err(|e| e.to_string())
            .and_then(|value| {
                serde_json::from_value::<NotifMediaResult>(value).map_err(|e| e.to_string())
            })
            .and_then(|res| {
                Picture::from_media_base64(&res.format, &res.image).map_err(|e| e.to_string())
            });
        let is_active = self.active.as_deref() == Some(phone);
        match decoded {
            Ok(picture) => {
                let key = (phone.to_owned(), id.to_owned());
                if full {
                    let image = self.images.get(&picture);
                    self.media_full = Some((key, picture));
                    if is_active && let Some(window) = self.window.upgrade() {
                        let viewer = window.global::<MediaViewer>();
                        if viewer.get_open() && viewer.get_id().as_str() == id {
                            viewer.set_image(image);
                            viewer.set_loading(false);
                        }
                    }
                } else {
                    if is_active && let Some(window) = self.window.upgrade() {
                        let viewer = window.global::<MediaViewer>();
                        if viewer.get_open()
                            && viewer.get_id().as_str() == id
                            && viewer.get_image().size().width == 0
                        {
                            viewer.set_image(self.images.get(&picture));
                        }
                    }
                    self.media_thumbs.insert(key, picture);
                    if is_active {
                        self.refresh();
                    }
                }
            }
            Err(error) => {
                log::info!("no se pudo cargar adjunto de notificación {id}: {error}");
                self.media_failed
                    .insert((phone.to_owned(), id.to_owned(), full));
                if full
                    && is_active
                    && let Some(window) = self.window.upgrade()
                {
                    let viewer = window.global::<MediaViewer>();
                    if viewer.get_open() && viewer.get_id().as_str() == id {
                        viewer.set_loading(false);
                    }
                }
            }
        }
    }

    fn reply_from_page(&mut self, key: &str, text: &str) {
        let Some(phone) = self.active.clone() else {
            return;
        };
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_reply_state(SendState::Sending);
            center.set_reply_problem(SendProblem::None);
        }
        self.reply(&phone, key, text, false);
    }

    fn reply(&mut self, phone: &str, key: &str, text: &str, from_toast: bool) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let title = self
            .inboxes
            .get(phone)
            .and_then(|inbox| inbox.get(key))
            .map(|n| n.title.clone())
            .unwrap_or_default();
        self.order(
            phone,
            Message::NotifReply(Reply {
                key: key.to_owned(),
                text: text.to_owned(),
            }),
            Pending::Reply {
                phone: phone.to_owned(),
                key: key.to_owned(),
                text: text.to_owned(),
                title,
                from_toast,
            },
        );
    }

    // ── Mensaje nuevo ────────────────────────────────────────────────────────────────────

    fn compose_opened(&mut self) {
        let Some(phone) = self.active.clone() else {
            return;
        };
        let connected = self.active_connected();
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_compose_state(SendState::Idle);
            center.set_compose_problem(SendProblem::None);
            if self.directory.is_none() {
                center.set_contacts_state(if connected {
                    ContactsState::Loading
                } else {
                    ContactsState::Failed
                });
            }
        }
        if !connected {
            self.show_results();
            return;
        }
        // Se pide cada vez: si el celular ganó un permiso o un contacto, se nota al momento.
        self.order(
            &phone,
            Message::ContactsList,
            Pending::Contacts {
                phone: phone.clone(),
            },
        );
        self.show_results();
    }

    fn search(&mut self, query: &str) {
        query.clone_into(&mut self.query);
        self.show_results();
    }

    fn show_results(&mut self) {
        let empty = Directory::new(ContactBook::default());
        let directory = self.directory.as_ref().unwrap_or(&empty);
        self.hits = directory.search(&self.query);
        let rows: Vec<ContactRow> = self
            .hits
            .iter()
            .filter_map(|hit| match hit {
                Hit::Contact(index) => directory.contact(*index).map(|c| ContactRow {
                    index: *index as i32,
                    name: c.name.clone().into(),
                    initials: compose::initials(&c.name).into(),
                    detail: c
                        .numbers
                        .first()
                        .map(|n| n.number.clone())
                        .unwrap_or_default()
                        .into(),
                    tint: rgb(compose::tint_for(&c.name)),
                    starred: c.starred,
                }),
                Hit::Loose(number) => Some(ContactRow {
                    index: -1,
                    name: number.clone().into(),
                    initials: "#".into(),
                    detail: number.clone().into(),
                    tint: rgb(compose::tint_for(number)),
                    starred: false,
                }),
            })
            .collect();
        self.results.set_vec(rows);
    }

    fn pick(&mut self, index: i32) {
        let empty = Directory::new(ContactBook::default());
        let directory = self.directory.as_ref().unwrap_or(&empty);
        let (name, numbers, contact) = if index < 0 {
            let Some(Hit::Loose(number)) = self.hits.first() else {
                return;
            };
            (
                number.clone(),
                vec![NumberChoice {
                    number: number.clone().into(),
                    kind: "other".into(),
                    label: "".into(),
                }],
                None,
            )
        } else {
            let Some(contact) = usize::try_from(index)
                .ok()
                .and_then(|i| directory.contact(i))
            else {
                return;
            };
            let numbers = contact
                .numbers
                .iter()
                .map(|n| NumberChoice {
                    number: n.number.clone().into(),
                    kind: n.kind.clone().into(),
                    label: n.label.clone().unwrap_or_default().into(),
                })
                .collect();
            (contact.name.clone(), numbers, Some(contact))
        };
        let offered = directory.channels_for(contact);
        let choices: Vec<ChannelChoice> = offered
            .iter()
            .map(|(channel, direct)| ChannelChoice {
                id: channel.id.clone().into(),
                name: channel.name.clone().into(),
                icon: channel
                    .icon
                    .as_deref()
                    .and_then(|icon| Picture::from_base64_png(icon).ok())
                    .map(|p| self.images.get(&p))
                    .unwrap_or_default(),
                tint: rgb(channel
                    .tint
                    .as_deref()
                    .and_then(crate::notify::parse_tint)
                    .unwrap_or_else(|| compose::tint_for(&channel.id))),
                ready: channel.ready,
                direct: *direct,
            })
            .collect();
        let numbers_model: Vec<NumberChoice> = numbers;
        self.chosen = Some(Chosen {
            name: name.clone(),
            numbers: numbers_model.iter().map(|n| n.number.to_string()).collect(),
            channels: offered.iter().map(|(c, _)| c.id.clone()).collect(),
        });
        self.numbers.set_vec(numbers_model);
        self.channels.set_vec(choices);
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_recipient(Recipient {
                initials: if index < 0 {
                    "#".into()
                } else {
                    compose::initials(&name).into()
                },
                tint: rgb(compose::tint_for(&name)),
                name: name.into(),
                numbers: ModelRc::from(Rc::clone(&self.numbers)),
                loose: index < 0,
            });
            center.set_has_recipient(true);
            center.set_compose_state(SendState::Idle);
            center.set_compose_problem(SendProblem::None);
        }
    }

    fn clear_recipient(&mut self) {
        self.chosen = None;
        self.channels.set_vec(Vec::new());
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_has_recipient(false);
            center.set_compose_state(SendState::Idle);
        }
        self.show_results();
    }

    fn send_new(&mut self, channel: &str, number: i32, text: &str) {
        let (Some(phone), Some(chosen)) = (self.active.clone(), self.chosen.as_ref()) else {
            return;
        };
        let text = text.trim();
        let Some(to) = usize::try_from(number)
            .ok()
            .and_then(|i| chosen.numbers.get(i))
        else {
            return;
        };
        if text.is_empty() || !chosen.channels.iter().any(|c| c == channel) {
            return;
        }
        let name = chosen.name.clone();
        let message = Message::MsgSend(SendMessage {
            channel: channel.to_owned(),
            to: to.clone(),
            text: text.to_owned(),
            name: Some(name.clone()),
        });
        if let Some(window) = self.window.upgrade() {
            let center = window.global::<MessageCenter>();
            center.set_compose_state(SendState::Sending);
            center.set_compose_problem(SendProblem::None);
        }
        let channel_name = self
            .channels
            .iter()
            .find(|c| c.id == channel)
            .map(|c| c.name.to_string())
            .unwrap_or_default();
        self.order(
            &phone,
            message,
            Pending::Send {
                phone: phone.clone(),
                name,
                channel: channel_name,
            },
        );
    }

    // ── Órdenes ──────────────────────────────────────────────────────────────────────────

    fn order(&mut self, phone: &str, message: Message, pending: Pending) {
        let ticket = super::next_ticket();
        self.orders.insert(ticket, pending);
        match &self.link {
            Some(link) => link.send(Command::Order {
                fingerprint: phone.to_owned(),
                message,
                ticket,
            }),
            None => self.order_done(ticket, Err(OrderError::Disconnected)),
        }
    }

    /// Respondió (o no) una orden.
    pub fn order_done(&mut self, ticket: u64, result: OrderResult) {
        let Some(pending) = self.orders.remove(&ticket) else {
            return;
        };
        match pending {
            Pending::Dismiss => {
                if let Err(error) = result {
                    log::info!("el celular no quitó una notificación: {error}");
                }
            }
            Pending::Reply {
                phone,
                key,
                text,
                title,
                from_toast,
            } => self.reply_done(&phone, &key, text, &title, from_toast, result),
            Pending::Contacts { phone } => self.contacts_done(&phone, result),
            Pending::Send {
                phone,
                name,
                channel,
            } => self.send_done(&phone, &name, &channel, result),
            Pending::NotifMedia { phone, id, full } => {
                self.notif_media_done(&phone, &id, full, result);
            }
        }
    }

    fn reply_done(
        &mut self,
        phone: &str,
        key: &str,
        text: String,
        title: &str,
        from_toast: bool,
        result: OrderResult,
    ) {
        let is_active = self.active.as_deref() == Some(phone);
        let window = self.window.upgrade();
        let center = window.as_ref().map(|w| w.global::<MessageCenter>());
        let on_screen = !from_toast
            && is_active
            && center
                .as_ref()
                .is_some_and(|c| c.get_selected().as_str() == key);
        match result {
            Ok(_) => {
                if is_active {
                    self.echoes
                        .entry(key.to_owned())
                        .or_default()
                        .push((text, Instant::now()));
                    self.refresh_thread(Instant::now());
                }
                if let Some(center) = center.filter(|_| on_screen) {
                    center.set_reply_state(SendState::Sent);
                    center.set_reply_done(center.get_reply_done() + 1);
                    self.linger(true);
                }
                // Ya respondido: el aviso de esa notificación sobra.
                self.toaster.close(ToastId {
                    phone: phone.to_owned(),
                    key: key.to_owned(),
                });
            }
            Err(error) => {
                log::info!("no se pudo responder: {error}");
                if let Some(center) = center.filter(|_| on_screen) {
                    center.set_reply_state(SendState::Failed);
                    center.set_reply_problem(problem_of(&error));
                } else if is_active {
                    self.island.borrow_mut().push(
                        IslandActivity {
                            kind: ActivityKind::Failed,
                            title: title.into(),
                            tint: rgb(FAILED_TINT),
                            ..Default::default()
                        },
                        Instant::now(),
                    );
                }
            }
        }
    }

    fn contacts_done(&mut self, phone: &str, result: OrderResult) {
        if self.active.as_deref() != Some(phone) {
            return;
        }
        let state = match result.map_err(|e| problem_of(&e)).and_then(|value| {
            serde_json::from_value::<ContactBook>(value).map_err(|_| SendProblem::Failed)
        }) {
            Ok(book) => {
                let state = if book.access {
                    ContactsState::Ready
                } else {
                    ContactsState::NoAccess
                };
                self.directory = Some(Directory::new(book));
                state
            }
            Err(SendProblem::NoAccess) => ContactsState::NoAccess,
            Err(_) if self.directory.is_some() => ContactsState::Ready,
            Err(_) => ContactsState::Failed,
        };
        if let Some(window) = self.window.upgrade() {
            window.global::<MessageCenter>().set_contacts_state(state);
        }
        self.show_results();
    }

    fn send_done(&mut self, phone: &str, name: &str, channel: &str, result: OrderResult) {
        let is_active = self.active.as_deref() == Some(phone);
        let window = self.window.upgrade();
        let center = window.as_ref().map(|w| w.global::<MessageCenter>());
        let (state, kind, tint) = match &result {
            Ok(value)
                if serde_json::from_value::<Delivery>(value.clone())
                    .is_ok_and(|d| d.delivery == "opened") =>
            {
                (SendState::Prepared, ActivityKind::Prepared, SENT_TINT)
            }
            Ok(_) => (SendState::Sent, ActivityKind::Sent, SENT_TINT),
            Err(_) => (SendState::Failed, ActivityKind::Failed, FAILED_TINT),
        };
        if let Some(center) = center.filter(|_| is_active) {
            center.set_compose_state(state);
            match &result {
                Ok(_) => {
                    center.set_compose_problem(SendProblem::None);
                    center.set_compose_done(center.get_compose_done() + 1);
                    self.linger(false);
                }
                Err(error) => center.set_compose_problem(problem_of(error)),
            }
        }
        if is_active {
            self.island.borrow_mut().push(
                IslandActivity {
                    kind,
                    title: name.into(),
                    detail: channel.into(),
                    tint: rgb(tint),
                    ..Default::default()
                },
                Instant::now(),
            );
        }
    }

    /// «Enviado» se queda un momento y vuelve al reposo.
    fn linger(&self, reply: bool) {
        let timer = if reply {
            &self.reply_reset
        } else {
            &self.compose_reset
        };
        timer.start(TimerMode::SingleShot, STATE_LINGER, move || {
            with_hub(|hub| {
                let Some(window) = hub.window.upgrade() else {
                    return;
                };
                let center = window.global::<MessageCenter>();
                if reply && center.get_reply_state() == SendState::Sent {
                    center.set_reply_state(SendState::Idle);
                }
                let done = matches!(
                    center.get_compose_state(),
                    SendState::Sent | SendState::Prepared
                );
                if !reply && done {
                    center.set_compose_state(SendState::Idle);
                }
            });
        });
    }

    // ── Ventana ──────────────────────────────────────────────────────────────────────────

    /// Trae la ventana al frente (clic en un aviso del sistema).
    fn raise(&self) {
        use slint::winit_030::WinitWindowAccessor;
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let handle = window.window();
        handle.set_minimized(false);
        if let Err(error) = window.show() {
            log::info!("no se pudo mostrar la ventana: {error}");
        }
        handle.with_winit_window(|w| w.focus_window());
    }
}
