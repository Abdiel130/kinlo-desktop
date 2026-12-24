// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Notificaciones del celular en la PC: lo que llega por el protocolo ya decodificado, la bandeja
//! de cada celular y los avisos del sistema (Linux y Windows).
//!
//! El celular es la fuente de verdad. Aquí nada se guarda en disco y todo se borra al perder la
//! sesión, incluidos los avisos que quedaron en el sistema.

pub mod inbox;
pub mod picture;
pub mod toast;

use std::time::{Duration, Instant};

use crate::protocol::message::{NotifApp, NotifItem, NotifMedia, NotifState};
pub use picture::{Picture, parse_tint};

/// Tipo de adjunto visual en una notificación o mensaje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Sticker,
}

/// Referencia a una imagen o sticker que vive en el celular y se pide bajo demanda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaRef {
    pub id: String,
    pub kind: MediaKind,
    pub width: u32,
    pub height: u32,
}

impl MediaRef {
    fn from_protocol(media: NotifMedia) -> Option<Self> {
        if media.id.trim().is_empty() {
            return None;
        }
        let kind = match media.kind.as_str() {
            "sticker" => MediaKind::Sticker,
            _ => MediaKind::Image,
        };
        Some(Self {
            id: media.id,
            kind,
            width: media.width,
            height: media.height,
        })
    }
}

/// Un mensaje de un chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    pub sender: String,
    pub text: String,
    pub at: Instant,
    pub me: bool,
    pub media: Option<MediaRef>,
}

/// Una notificación del celular.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub key: String,
    /// Paquete de la app.
    pub app: String,
    pub title: String,
    pub text: String,
    /// Cuándo llegó, según el reloj de esta PC (el celular manda cuánto hace).
    pub at: Instant,
    pub conversation: bool,
    pub can_reply: bool,
    pub avatar: Option<Picture>,
    pub media: Option<MediaRef>,
    pub messages: Vec<ChatLine>,
}

/// Una app del celular.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppMeta {
    pub app: String,
    pub name: String,
    pub icon: Option<Picture>,
    pub tint: Option<(u8, u8, u8)>,
}

impl AppMeta {
    /// Lo que se sabe de una app que el celular aún no presentó.
    pub fn unknown(app: &str) -> Self {
        let name = app.rsplit('.').next().unwrap_or(app);
        let mut chars = name.chars();
        let name = match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => app.to_owned(),
        };
        Self {
            app: app.to_owned(),
            name,
            icon: None,
            tint: None,
        }
    }
}

/// Lo que cambió en las notificaciones de un celular.
#[derive(Debug, Clone, PartialEq)]
pub enum NotifUpdate {
    /// La foto completa al conectar (o al cambiar el permiso en el celular). Nunca avisa.
    Snapshot {
        access: bool,
        items: Vec<Notice>,
        apps: Vec<AppMeta>,
    },
    /// Nueva o actualizada. `alert`: el celular la avisó con sonido o vibración.
    Posted {
        item: Box<Notice>,
        alert: bool,
    },
    Removed(Vec<String>),
    App(AppMeta),
    /// Se perdió la sesión: no queda nada que mostrar.
    Gone,
}

fn picture(text: Option<&str>) -> Option<Picture> {
    let text = text?;
    match Picture::from_base64_png(text) {
        Ok(picture) => Some(picture),
        Err(error) => {
            log::info!("imagen del celular descartada: {error}");
            None
        }
    }
}

fn earlier(now: Instant, age_ms: u64) -> Instant {
    now.checked_sub(Duration::from_millis(age_ms))
        .unwrap_or(now)
}

impl Notice {
    pub fn from_protocol(item: NotifItem, now: Instant) -> Self {
        Self {
            avatar: picture(item.avatar.as_deref()),
            media: item.media.and_then(MediaRef::from_protocol),
            at: earlier(now, item.age_ms),
            messages: item
                .messages
                .into_iter()
                .map(|m| ChatLine {
                    sender: m.sender,
                    text: m.text,
                    at: earlier(now, m.age_ms),
                    me: m.me,
                    media: m.media.and_then(MediaRef::from_protocol),
                })
                .collect(),
            key: item.key,
            app: item.app,
            title: item.title,
            text: item.text,
            conversation: item.conversation,
            can_reply: item.can_reply,
        }
    }

    /// El adjunto más reciente de la notificación (el del último mensaje con media o la foto
    /// propia de la notificación).
    pub fn latest_media(&self) -> Option<&MediaRef> {
        self.messages
            .iter()
            .rev()
            .find_map(|m| m.media.as_ref())
            .or(self.media.as_ref())
    }

    /// Todos los ids de adjuntos referenciados por esta notificación.
    pub fn media_ids(&self) -> impl Iterator<Item = &str> {
        self.media
            .iter()
            .chain(self.messages.iter().filter_map(|m| m.media.as_ref()))
            .map(|m| m.id.as_str())
    }

    /// Lo que se ve en una línea: el último mensaje o el texto.
    pub fn preview(&self) -> &str {
        self.messages
            .last()
            .map_or(self.text.as_str(), |m| m.text.as_str())
    }

    /// Es un chat que se atiende en «Mensajes».
    pub fn is_chat(&self) -> bool {
        self.conversation || self.can_reply
    }
}

impl AppMeta {
    pub fn from_protocol(app: NotifApp) -> Self {
        Self {
            icon: picture(app.icon.as_deref()),
            tint: app.tint.as_deref().and_then(parse_tint),
            name: if app.name.trim().is_empty() {
                AppMeta::unknown(&app.app).name
            } else {
                app.name
            },
            app: app.app,
        }
    }
}

impl NotifUpdate {
    pub fn snapshot(state: NotifState, now: Instant) -> Self {
        Self::Snapshot {
            access: state.access,
            items: state
                .items
                .into_iter()
                .map(|item| Notice::from_protocol(item, now))
                .collect(),
            apps: state.apps.into_iter().map(AppMeta::from_protocol).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::message::NotifMessage;

    #[test]
    fn ages_become_local_instants_and_previews_prefer_the_last_message() {
        let now = Instant::now();
        let notice = Notice::from_protocol(
            NotifItem {
                key: "k".into(),
                app: "com.whatsapp".into(),
                title: "Ana".into(),
                text: "2 mensajes".into(),
                age_ms: 60_000,
                conversation: true,
                can_reply: true,
                avatar: Some("no es una imagen".into()),
                media: None,
                messages: vec![NotifMessage {
                    sender: "Ana".into(),
                    text: "¿Vienes?".into(),
                    age_ms: 1_000,
                    me: false,
                    media: Some(NotifMedia {
                        id: "st1".into(),
                        kind: "sticker".into(),
                        width: 512,
                        height: 512,
                    }),
                }],
            },
            now,
        );
        assert!(now.duration_since(notice.at) >= Duration::from_secs(60));
        assert_eq!(notice.preview(), "¿Vienes?");
        // Una foto dañada no tumba la notificación: llega sin foto.
        assert!(notice.avatar.is_none());
        assert!(notice.is_chat());
        assert_eq!(
            notice.latest_media().map(|m| (m.id.as_str(), m.kind)),
            Some(("st1", MediaKind::Sticker))
        );
    }

    #[test]
    fn unknown_apps_get_a_readable_name() {
        assert_eq!(AppMeta::unknown("com.google.android.gm").name, "Gm");
        assert_eq!(AppMeta::unknown("whatsapp").name, "Whatsapp");
        let meta = AppMeta::from_protocol(NotifApp {
            app: "org.telegram.messenger".into(),
            name: " ".into(),
            icon: None,
            tint: Some("#2AABEE".into()),
        });
        assert_eq!(meta.name, "Messenger");
        assert_eq!(meta.tint, Some((0x2A, 0xAB, 0xEE)));
    }
}
