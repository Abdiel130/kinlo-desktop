// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! La bandeja de un celular: sus notificaciones, de la más reciente a la más vieja, y sus apps.
//! También decide qué merece un aviso del sistema, para no repetir nunca uno.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{AppMeta, Notice, NotifUpdate};

/// Las notificaciones de un celular.
#[derive(Debug, Default)]
pub struct Inbox {
    /// `None`: sin sesión; `Some(false)`: el celular no da permiso de leerlas.
    access: Option<bool>,
    notices: Vec<Notice>,
    apps: HashMap<String, AppMeta>,
}

/// Las notificaciones de una app, como las agrupa Android.
#[derive(Debug, PartialEq)]
pub struct Group<'a> {
    pub app: AppMeta,
    pub notices: Vec<&'a Notice>,
}

impl Inbox {
    pub fn access(&self) -> Option<bool> {
        self.access
    }

    pub fn apply(&mut self, update: NotifUpdate) {
        match update {
            NotifUpdate::Snapshot {
                access,
                items,
                apps,
            } => {
                self.access = Some(access);
                self.notices = items;
                self.sort();
                for app in apps {
                    self.apps.insert(app.app.clone(), app);
                }
            }
            NotifUpdate::Posted { item, .. } => {
                self.notices.retain(|n| n.key != item.key);
                self.notices.push(*item);
                self.sort();
            }
            NotifUpdate::Removed(keys) => self.remove(&keys),
            NotifUpdate::App(app) => {
                self.apps.insert(app.app.clone(), app);
            }
            NotifUpdate::Gone => *self = Self::default(),
        }
    }

    /// Quita sin esperar al celular (al descartar desde la PC).
    pub fn remove(&mut self, keys: &[String]) {
        self.notices.retain(|n| !keys.contains(&n.key));
    }

    fn sort(&mut self) {
        self.notices.sort_by_key(|n| std::cmp::Reverse(n.at));
    }

    pub fn get(&self, key: &str) -> Option<&Notice> {
        self.notices.iter().find(|n| n.key == key)
    }

    pub fn app(&self, app: &str) -> AppMeta {
        self.apps
            .get(app)
            .cloned()
            .unwrap_or_else(|| AppMeta::unknown(app))
    }

    pub fn keys(&self) -> Vec<String> {
        self.notices.iter().map(|n| n.key.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.notices.len()
    }

    /// Agrupadas por app; el grupo con la más reciente va primero.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let mut groups: Vec<Group<'_>> = Vec::new();
        for notice in &self.notices {
            match groups.iter_mut().find(|g| g.app.app == notice.app) {
                Some(group) => group.notices.push(notice),
                None => groups.push(Group {
                    app: self.app(&notice.app),
                    notices: vec![notice],
                }),
            }
        }
        groups
    }

    /// Los chats (lo que se atiende en «Mensajes»), del más reciente al más viejo.
    pub fn chats(&self) -> Vec<&Notice> {
        self.notices.iter().filter(|n| n.is_chat()).collect()
    }
}

/// Dos avisos de la misma notificación con menos de esto entre sí son el mismo.
const SAME_MOMENT: Duration = Duration::from_millis(1500);

/// Decide qué notificaciones se avisan en el sistema. Recuerda lo ya avisado mientras la app
/// sigue abierta, también entre sesiones: reconectar nunca vuelve a avisar lo mismo.
#[derive(Debug, Default)]
pub struct Herald {
    announced: HashMap<(String, String), Instant>,
}

impl Herald {
    pub fn should_announce(&mut self, phone: &str, notice: &Notice, alert: bool) -> bool {
        if !alert {
            return false;
        }
        let id = (phone.to_owned(), notice.key.clone());
        let repeated = self.announced.get(&id).is_some_and(|before| {
            let gap = if *before > notice.at {
                *before - notice.at
            } else {
                notice.at - *before
            };
            gap < SAME_MOMENT
        });
        self.announced.insert(id, notice.at);
        !repeated
    }

    /// La notificación se fue del celular: si vuelve, es otra.
    pub fn forget(&mut self, phone: &str, key: &str) {
        self.announced.remove(&(phone.to_owned(), key.to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(key: &str, app: &str, at: Instant) -> Notice {
        Notice {
            key: key.into(),
            app: app.into(),
            title: "Ana".into(),
            text: key.into(),
            at,
            conversation: app == "chat",
            can_reply: false,
            avatar: None,
            media: None,
            messages: Vec::new(),
        }
    }

    #[test]
    fn groups_follow_the_newest_notice_of_each_app() {
        let t = Instant::now();
        let mut inbox = Inbox::default();
        inbox.apply(NotifUpdate::Snapshot {
            access: true,
            items: vec![
                notice("a", "mail", t),
                notice("b", "chat", t + Duration::from_secs(1)),
                notice("c", "mail", t + Duration::from_secs(2)),
            ],
            apps: vec![AppMeta::unknown("mail")],
        });
        let groups = inbox.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].app.app, "mail");
        assert_eq!(
            groups[0]
                .notices
                .iter()
                .map(|n| n.key.as_str())
                .collect::<Vec<_>>(),
            ["c", "a"]
        );
        assert_eq!(inbox.chats().len(), 1);

        // Una nueva del chat lo sube al principio; una actualización reemplaza a la vieja.
        inbox.apply(NotifUpdate::Posted {
            item: Box::new(notice("b", "chat", t + Duration::from_secs(3))),
            alert: true,
        });
        assert_eq!(inbox.groups()[0].app.app, "chat");
        assert_eq!(inbox.len(), 3);
    }

    #[test]
    fn losing_the_session_empties_everything() {
        let mut inbox = Inbox::default();
        assert_eq!(inbox.access(), None);
        inbox.apply(NotifUpdate::Snapshot {
            access: true,
            items: vec![notice("a", "mail", Instant::now())],
            apps: vec![],
        });
        assert_eq!(inbox.access(), Some(true));
        inbox.apply(NotifUpdate::Removed(vec!["nadie".into()]));
        assert_eq!(inbox.len(), 1);
        inbox.apply(NotifUpdate::Gone);
        assert_eq!(inbox.access(), None);
        assert_eq!(inbox.len(), 0);
        assert_eq!(inbox.app("mail").name, "Mail");
    }

    #[test]
    fn the_herald_never_repeats_itself() {
        let t = Instant::now();
        let mut herald = Herald::default();
        let first = notice("a", "chat", t);
        assert!(!herald.should_announce("cel", &first, false));
        assert!(herald.should_announce("cel", &first, true));
        // La misma, otra vez (por ejemplo, tras reconectar): silencio.
        assert!(!herald.should_announce("cel", &first, true));
        // Un mensaje nuevo en el mismo chat sí se avisa.
        let newer = notice("a", "chat", t + Duration::from_secs(5));
        assert!(herald.should_announce("cel", &newer, true));
        // Otro celular con la misma llave es otra notificación.
        assert!(herald.should_announce("otro", &newer, true));
        herald.forget("cel", "a");
        assert!(herald.should_announce("cel", &newer, true));
    }
}
