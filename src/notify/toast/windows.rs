// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Avisos en Windows (los del centro de notificaciones), con respuesta escrita en el propio aviso
//! cuando el chat lo permite.
//!
//! Kinlo es un solo `.exe` sin instalador, así que se presenta a Windows registrando su nombre
//! de app en `HKCU\Software\Classes\AppUserModelId`, sin permisos de administrador. Los clics y
//! las respuestas llegan mientras Kinlo está abierto, que es cuando hay sesión con el celular.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::process::CommandExt;
use std::sync::Arc;

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, IInspectable, Interface, Ref};

use super::{Backend, OnAction, Toast, ToastAction, ToastId, Words, clip, escape_markup};

/// Con qué nombre conoce Windows a Kinlo.
const APP_ID: &str = "Kinlo.Desktop";
const APP_NAME: &str = "Kinlo";
/// Sin esto, registrar el nombre abriría una consola por un instante.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_TITLE: usize = 120;
const MAX_BODY: usize = 600;
const REPLY_INPUT: &str = "reply";
const ACTION_REPLY: &str = "reply";
const ACTION_OPEN: &str = "open";

pub struct WindowsToasts {
    notifier: ToastNotifier,
    app_id: HSTRING,
    words: Words,
    on_action: Arc<OnAction>,
    shown: HashSet<ToastId>,
}

impl WindowsToasts {
    pub fn connect(words: Words, on_action: OnAction) -> Option<Self> {
        // WinRT necesita COM en este hilo; los eventos llegan en hilos del sistema.
        if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
            log::info!("no se pudo preparar COM para avisar: {error}");
            return None;
        }
        register_app();
        let app_id = HSTRING::from(APP_ID);
        let notifier = match ToastNotificationManager::CreateToastNotifierWithId(&app_id) {
            Ok(notifier) => notifier,
            Err(error) => {
                log::info!("Windows no deja avisar a Kinlo: {error}");
                return None;
            }
        };
        // Lo que haya quedado de una vez que Kinlo se cerró de golpe.
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&app_id);
        }
        Some(Self {
            notifier,
            app_id,
            words,
            on_action: Arc::new(on_action),
            shown: HashSet::new(),
        })
    }

    fn try_show(&mut self, toast: &Toast) -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(self.xml(toast)))?;
        let notification = ToastNotification::CreateToastNotification(&document)?;
        let (tag, group) = tag_of(&toast.id);
        notification.SetTag(&tag)?;
        notification.SetGroup(&group)?;
        let id = toast.id.clone();
        let on_action = Arc::clone(&self.on_action);
        notification.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, args: Ref<IInspectable>| {
                let Some(args) = args.as_ref() else {
                    return Ok(());
                };
                let args: ToastActivatedEventArgs = args.cast()?;
                if args.Arguments()?.to_string_lossy() == ACTION_REPLY {
                    let value = args.UserInput()?.Lookup(&HSTRING::from(REPLY_INPUT))?;
                    let text = value
                        .cast::<IPropertyValue>()?
                        .GetString()?
                        .to_string_lossy();
                    if !text.trim().is_empty() {
                        on_action(ToastAction::Reply(id.clone(), text));
                    }
                } else {
                    on_action(ToastAction::Open(id.clone()));
                }
                Ok(())
            },
        ))?;
        self.notifier.Show(&notification)?;
        self.shown.insert(toast.id.clone());
        Ok(())
    }

    /// El aviso en el formato de Windows: título, texto, de qué app y celular viene y, si es un
    /// chat que se responde, un campo para escribir.
    fn xml(&self, toast: &Toast) -> String {
        let title = escape_markup(&clip(&toast.title, MAX_TITLE));
        let body = escape_markup(&clip(&toast.body, MAX_BODY));
        let origin = escape_markup(&format!("{} · {}", toast.app, toast.phone_name));
        let actions = if toast.can_reply {
            format!(
                r#"<actions><input id="{REPLY_INPUT}" type="text" placeHolderContent="{}"/><action content="{}" arguments="{ACTION_REPLY}" activationType="foreground" hint-inputId="{REPLY_INPUT}"/></actions>"#,
                escape_markup(&self.words.reply_placeholder),
                escape_markup(&self.words.send),
            )
        } else {
            String::new()
        };
        format!(
            r#"<toast launch="{ACTION_OPEN}" activationType="foreground"><visual><binding template="ToastGeneric"><text hint-maxLines="1">{title}</text><text>{body}</text><text placement="attribution">{origin}</text></binding></visual>{actions}</toast>"#
        )
    }

    fn remove(&self, id: &ToastId) {
        let (tag, group) = tag_of(id);
        if let Ok(history) = ToastNotificationManager::History()
            && let Err(error) = history.RemoveGroupedTagWithId(&tag, &group, &self.app_id)
        {
            log::info!("no se pudo retirar un aviso: {error}");
        }
    }
}

impl Backend for WindowsToasts {
    fn show(&mut self, toast: &Toast) {
        // Mismo tag y grupo: Windows reemplaza el aviso anterior de esa notificación.
        if let Err(error) = self.try_show(toast) {
            log::info!("no se pudo avisar: {error}");
        }
    }

    fn close(&mut self, id: &ToastId) {
        if self.shown.remove(id) {
            self.remove(id);
        }
    }

    fn close_phone(&mut self, phone: &str) {
        let (_, group) = tag_of(&ToastId {
            phone: phone.to_owned(),
            key: String::new(),
        });
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupWithId(&group, &self.app_id);
        }
        self.shown.retain(|id| id.phone != phone);
    }

    fn close_all(&mut self) {
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&self.app_id);
        }
        self.shown.clear();
    }
}

/// Windows limita el tag y el grupo a 64 caracteres: la llave de Android es más larga, así que
/// se resume. El grupo es el celular.
fn tag_of(id: &ToastId) -> (HSTRING, HSTRING) {
    let mut hasher = DefaultHasher::new();
    id.key.hash(&mut hasher);
    let group: String = id.phone.chars().take(16).collect();
    (
        HSTRING::from(format!("{:016x}", hasher.finish())),
        HSTRING::from(group),
    )
}

/// Le dice a Windows cómo se llama la app que avisa. Es por usuario: no pide administrador.
fn register_app() {
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
    let result = std::process::Command::new("reg")
        .args([
            "add",
            &key,
            "/v",
            "DisplayName",
            "/t",
            "REG_SZ",
            "/d",
            APP_NAME,
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match result {
        Ok(output) if output.status.success() => {}
        Ok(output) => log::info!(
            "no se pudo registrar el nombre de Kinlo para avisar: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ),
        Err(error) => log::info!("no se pudo registrar el nombre de Kinlo para avisar: {error}"),
    }
}
