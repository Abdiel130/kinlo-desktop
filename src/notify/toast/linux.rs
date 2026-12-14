// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Avisos en Linux por el servicio de notificaciones de freedesktop (KDE, GNOME, XFCE…).
//!
//! Dos conexiones a D-Bus: una manda y retira avisos (este hilo); la otra solo escucha qué hizo
//! la persona con ellos, bloqueada hasta que llega algo. Ninguna despierta sin motivo.
//! En KDE Plasma se puede responder un chat escribiendo en el propio aviso; donde no se puede
//! (GNOME, XFCE…), «Responder» abre el chat en Kinlo con el cursor listo.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use dbus::arg::{PropMap, RefArg, Variant};
use dbus::blocking::Connection;
use dbus::message::MatchRule;

use super::{Backend, OnAction, Toast, ToastAction, ToastId, Words, clip, escape_markup};

const DEST: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const IFACE: &str = "org.freedesktop.Notifications";
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
/// Cada cuánto despierta el hilo que escucha, solo para revisar que la conexión sigue viva.
const LISTEN_SLICE: Duration = Duration::from_secs(600);
const MAX_TITLE: usize = 120;
const MAX_BODY: usize = 600;
/// Acción por omisión: clic en el aviso.
const DEFAULT_ACTION: &str = "default";
/// Acción de KDE Plasma para responder escribiendo en el aviso.
const INLINE_REPLY: &str = "inline-reply";
/// Botón «Responder» donde no se puede escribir en el aviso: abre el chat en Kinlo.
const OPEN_REPLY: &str = "open-reply";
/// Motivo de cierre de `NotificationClosed`: se acabó su tiempo en pantalla.
const EXPIRED: u32 = 1;

/// Qué avisos mostró Kinlo: el número que dio el servicio y a qué notificación corresponde.
type Shown = Arc<Mutex<HashMap<u32, ToastId>>>;

/// Dónde se anotan los números de los avisos a la vista, para retirarlos al volver a abrir si
/// Kinlo se cerró de golpe. Solo números, sin contenido; vive en la carpeta de la sesión (en
/// memoria, se borra al salir de la sesión), igual que los números, que solo valen en ella.
fn leftovers_file() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(dir).join("kinlo-toasts"))
}

pub struct Freedesktop {
    conn: Connection,
    words: Words,
    shown: Shown,
    markup: bool,
    inline_reply: bool,
    actions: bool,
    /// KDE muestra de qué equipo viene un aviso aparte; los demás, solo en el nombre de la app.
    kde: bool,
}

impl Freedesktop {
    pub fn connect(words: Words, on_action: OnAction) -> Option<Self> {
        let conn = match Connection::new_session() {
            Ok(conn) => conn,
            Err(error) => {
                log::info!("sin bus de sesión para avisar: {error}");
                return None;
            }
        };
        let caps: Vec<String> = match conn.with_proxy(DEST, PATH, CALL_TIMEOUT).method_call(
            IFACE,
            "GetCapabilities",
            (),
        ) {
            Ok((caps,)) => caps,
            Err(error) => {
                log::info!("no hay servicio de notificaciones: {error}");
                return None;
            }
        };
        let has = |cap: &str| caps.iter().any(|c| c == cap);
        let info: Result<(String, String, String, String), dbus::Error> = conn
            .with_proxy(DEST, PATH, CALL_TIMEOUT)
            .method_call(IFACE, "GetServerInformation", ());
        let kde = info.is_ok_and(|(name, vendor, _, _)| vendor == "KDE" || name == "Plasma");
        let shown: Shown = Arc::default();
        listen(Arc::clone(&shown), on_action);
        withdraw_leftovers(&conn);
        Some(Self {
            conn,
            words,
            shown,
            markup: has("body-markup"),
            inline_reply: has("inline-reply"),
            actions: has("actions"),
            kde,
        })
    }

    fn shown(&self) -> std::sync::MutexGuard<'_, HashMap<u32, ToastId>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn id_of(&self, id: &ToastId) -> Option<u32> {
        self.shown()
            .iter()
            .find_map(|(number, shown)| (shown == id).then_some(*number))
    }

    fn close_number(&self, number: u32) {
        let result: Result<(), dbus::Error> = self
            .conn
            .with_proxy(DEST, PATH, CALL_TIMEOUT)
            .method_call(IFACE, "CloseNotification", (number,));
        if let Err(error) = result {
            log::info!("no se pudo retirar un aviso: {error}");
        }
        self.shown().remove(&number);
        self.remember();
    }

    /// Anota qué números siguen a la vista (o borra la nota si no queda ninguno).
    fn remember(&self) {
        let Some(path) = leftovers_file() else {
            return;
        };
        let numbers: Vec<String> = self.shown().keys().map(u32::to_string).collect();
        let result = if numbers.is_empty() {
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        } else {
            std::fs::write(&path, numbers.join("\n"))
        };
        if let Err(error) = result {
            log::info!("no se pudo anotar los avisos a la vista: {error}");
        }
    }

    fn hints(&self, toast: &Toast) -> PropMap {
        let mut hints = PropMap::new();
        let text = |s: &str| Variant(Box::new(s.to_owned()) as Box<dyn RefArg>);
        if let Some(image) = &toast.image {
            let (w, h) = (image.width as i32, image.height as i32);
            let data: Vec<u8> = image.rgba.to_vec();
            hints.insert(
                "image-data".into(),
                Variant(Box::new((w, h, w * 4, true, 8i32, 4i32, data)) as Box<dyn RefArg>),
            );
        }
        // KDE muestra de qué celular viene, como lo hace KDE Connect.
        hints.insert("x-kde-origin-name".into(), text(&toast.phone_name));
        if toast.chat {
            hints.insert("category".into(), text("im.received"));
        }
        if toast.can_reply && self.inline_reply {
            hints.insert(
                "x-kde-reply-placeholder-text".into(),
                text(&self.words.reply_placeholder),
            );
            hints.insert(
                "x-kde-reply-submit-button-text".into(),
                text(&self.words.send),
            );
        }
        hints
    }
}

impl Backend for Freedesktop {
    fn show(&mut self, toast: &Toast) {
        let body = clip(&toast.body, MAX_BODY);
        let body = if self.markup {
            escape_markup(&body)
        } else {
            body
        };
        let mut actions: Vec<&str> = Vec::new();
        if self.actions {
            actions.extend([DEFAULT_ACTION, self.words.open.as_str()]);
            if toast.can_reply && self.inline_reply {
                actions.extend([INLINE_REPLY, self.words.reply.as_str()]);
            } else if toast.can_reply {
                actions.extend([OPEN_REPLY, self.words.reply.as_str()]);
            }
        }
        // «WhatsApp · Pixel 8»: de qué app y de qué celular, donde no hay lugar aparte.
        let app_name = if self.kde {
            toast.app.clone()
        } else {
            format!("{} · {}", toast.app, toast.phone_name)
        };
        // La misma notificación se actualiza en su lugar en vez de apilarse.
        let replaces = self.id_of(&toast.id).unwrap_or(0);
        let result: Result<(u32,), dbus::Error> =
            self.conn.with_proxy(DEST, PATH, CALL_TIMEOUT).method_call(
                IFACE,
                "Notify",
                (
                    app_name.as_str(),
                    replaces,
                    "",
                    clip(&toast.title, MAX_TITLE),
                    body,
                    actions,
                    self.hints(toast),
                    -1i32,
                ),
            );
        match result {
            Ok((number,)) => {
                {
                    let mut shown = self.shown();
                    shown.remove(&replaces);
                    shown.insert(number, toast.id.clone());
                }
                self.remember();
            }
            Err(error) => log::info!("no se pudo avisar: {error}"),
        }
    }

    fn close(&mut self, id: &ToastId) {
        if let Some(number) = self.id_of(id) {
            self.close_number(number);
        }
    }

    fn close_phone(&mut self, phone: &str) {
        let numbers: Vec<u32> = self
            .shown()
            .iter()
            .filter(|(_, id)| id.phone == phone)
            .map(|(number, _)| *number)
            .collect();
        for number in numbers {
            self.close_number(number);
        }
    }

    fn close_all(&mut self) {
        let numbers: Vec<u32> = self.shown().keys().copied().collect();
        for number in numbers {
            self.close_number(number);
        }
    }
}

/// Retira lo que dejó una vez anterior que Kinlo se cerró de golpe.
fn withdraw_leftovers(conn: &Connection) {
    let Some(path) = leftovers_file() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    for number in text
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
    {
        let _: Result<(), dbus::Error> = conn.with_proxy(DEST, PATH, CALL_TIMEOUT).method_call(
            IFACE,
            "CloseNotification",
            (number,),
        );
    }
    let _ = std::fs::remove_file(&path);
}

/// Escucha en su propia conexión qué hizo la persona con los avisos de Kinlo.
fn listen(shown: Shown, on_action: OnAction) {
    let spawned = std::thread::Builder::new()
        .name("kinlo-toast-events".into())
        .spawn(move || {
            let conn = match Connection::new_session() {
                Ok(conn) => conn,
                Err(error) => {
                    log::info!("no se podrán atender los clics en los avisos: {error}");
                    return;
                }
            };
            let on_action = Arc::new(on_action);
            let lookup = {
                let shown = Arc::clone(&shown);
                move |number: u32| {
                    shown
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get(&number)
                        .cloned()
                }
            };

            let (find, act) = (lookup.clone(), Arc::clone(&on_action));
            let invoked = conn.add_match(
                MatchRule::new_signal(IFACE, "ActionInvoked"),
                move |(number, action): (u32, String), _, _| {
                    if (action == DEFAULT_ACTION || action == OPEN_REPLY)
                        && let Some(id) = find(number)
                    {
                        act(ToastAction::Open(id));
                    }
                    true
                },
            );
            let (find, act) = (lookup.clone(), Arc::clone(&on_action));
            let replied = conn.add_match(
                MatchRule::new_signal(IFACE, "NotificationReplied"),
                move |(number, text): (u32, String), _, _| {
                    if let Some(id) = find(number)
                        && !text.trim().is_empty()
                    {
                        act(ToastAction::Reply(id, text));
                    }
                    true
                },
            );
            let forget = Arc::clone(&shown);
            let closed = conn.add_match(
                MatchRule::new_signal(IFACE, "NotificationClosed"),
                move |(number, reason): (u32, u32), _, _| {
                    // Uno que solo expiró puede seguir en el historial del sistema (KDE lo
                    // guarda): se recuerda para poder retirarlo al perder la sesión.
                    if reason != EXPIRED {
                        forget
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .remove(&number);
                    }
                    true
                },
            );
            if let Some(error) = [invoked, replied, closed].into_iter().find_map(Result::err) {
                log::info!("no se pudo escuchar a los avisos: {error}");
                return;
            }
            while conn.process(LISTEN_SLICE).is_ok() {}
            log::info!("se perdió la conexión con el servicio de notificaciones");
        });
    if let Err(error) = spawned {
        log::error!("no se pudo iniciar el hilo de eventos de avisos: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::Picture;

    /// Contra el servicio de notificaciones real de esta sesión: muestra un aviso, lo actualiza
    /// en su lugar y lo retira. Se corre a mano (`cargo test live_toast -- --ignored`): pinta un
    /// aviso de verdad por un par de segundos.
    #[test]
    #[ignore = "necesita una sesión gráfica con servicio de notificaciones"]
    fn live_toast_is_shown_replaced_and_withdrawn() {
        let words = Words {
            open: "Abrir".into(),
            reply: "Responder".into(),
            reply_placeholder: "Escribe una respuesta…".into(),
            send: "Enviar".into(),
        };
        let mut backend = Freedesktop::connect(words, Box::new(|_| {})).expect("servicio");
        let rgba: Vec<u8> = (0..64 * 64)
            .flat_map(|_| [0x25, 0xD3, 0x66, 0xFF])
            .collect();
        let mut toast = Toast {
            id: ToastId {
                phone: "prueba".into(),
                key: "k".into(),
            },
            app: "WhatsApp".into(),
            phone_name: "Pixel de prueba".into(),
            title: "Kinlo · prueba".into(),
            body: "Este aviso se retira solo en un momento <b>& sin marcado</b>".into(),
            image: Some(Picture {
                width: 64,
                height: 64,
                rgba: rgba.into(),
            }),
            can_reply: true,
            chat: true,
        };
        backend.show(&toast);
        assert_eq!(backend.shown().len(), 1);
        let first = backend.id_of(&toast.id).expect("número");
        std::thread::sleep(Duration::from_millis(1200));
        toast.body = "Actualizado en su lugar".into();
        backend.show(&toast);
        assert_eq!(backend.shown().len(), 1, "se reemplaza, no se apila");
        assert_eq!(backend.id_of(&toast.id), Some(first));
        std::thread::sleep(Duration::from_millis(1200));
        backend.close_phone("prueba");
        assert!(backend.shown().is_empty());
    }
}
