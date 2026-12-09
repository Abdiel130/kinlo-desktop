// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Avisos en Windows (los del centro de notificaciones), con respuesta escrita en el propio aviso
//! cuando el chat lo permite.
//!
//! Kinlo es un solo `.exe` sin instalador, así que se presenta a Windows registrando su nombre
//! de app en `HKCU\Software\Classes\AppUserModelId`, sin permisos de administrador. Los clics y
//! las respuestas llegan mientras Kinlo está abierto, que es cuando hay sesión con el celular.
//!
//! Windows solo acepta la imagen de un aviso como archivo: las fotos se escriben como PNG en una
//! carpeta temporal de Kinlo y se borran al retirar el aviso, al perder la sesión y al cerrar.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::Arc;

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, IInspectable, Interface, Ref};

use super::windows_xml::{ACTION_REPLY, REPLY_INPUT, toast_xml};
use super::{Backend, OnAction, Toast, ToastAction, ToastId, Words};
use crate::notify::Picture;

/// Con qué nombre conoce Windows a Kinlo.
const APP_ID: &str = "Kinlo.Desktop";
const APP_NAME: &str = "Kinlo";
/// Sin esto, registrar el nombre abriría una consola por un instante.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Dónde quedan las imágenes de los avisos a la vista. Está en la carpeta temporal del usuario.
fn images_dir() -> PathBuf {
    std::env::temp_dir().join("Kinlo").join("toast-images")
}

pub struct WindowsToasts {
    notifier: ToastNotifier,
    app_id: HSTRING,
    words: Words,
    on_action: Arc<OnAction>,
    /// Los avisos a la vista y el archivo de su imagen, si tienen.
    shown: HashMap<ToastId, Option<PathBuf>>,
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
        let _ = std::fs::remove_dir_all(images_dir());
        Some(Self {
            notifier,
            app_id,
            words,
            on_action: Arc::new(on_action),
            shown: HashMap::new(),
        })
    }

    fn try_show(&mut self, toast: &Toast) -> windows::core::Result<()> {
        // Una actualización trae su propia imagen: la anterior ya no hace falta.
        self.forget(&toast.id);
        let image = toast.image.as_ref().and_then(write_image);
        // Se anota ya: si algo falla, su imagen igual se borra al retirarlo.
        self.shown.insert(toast.id.clone(), image.clone());
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(toast_xml(
            toast,
            &self.words,
            image.as_deref(),
        )))?;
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
        self.notifier.Show(&notification)
    }

    /// Olvida un aviso y borra su imagen si ningún otro aviso a la vista la usa (la foto de un
    /// mismo contacto se comparte).
    fn forget(&mut self, id: &ToastId) -> bool {
        let Some(image) = self.shown.remove(id) else {
            return false;
        };
        if let Some(path) = image
            && !self.shown.values().flatten().any(|other| *other == path)
        {
            let _ = std::fs::remove_file(path);
        }
        true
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
        if self.forget(id) {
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
        let ids: Vec<ToastId> = self
            .shown
            .keys()
            .filter(|id| id.phone == phone)
            .cloned()
            .collect();
        for id in ids {
            self.forget(&id);
        }
    }

    fn close_all(&mut self) {
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&self.app_id);
        }
        self.shown.clear();
        let _ = std::fs::remove_dir_all(images_dir());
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

/// Escribe la imagen de un aviso como PNG. El nombre sale de su contenido: la misma foto se
/// escribe una sola vez. Si no se puede, el aviso sale sin imagen.
fn write_image(picture: &Picture) -> Option<PathBuf> {
    let mut hasher = DefaultHasher::new();
    (picture.width, picture.height, &*picture.rgba).hash(&mut hasher);
    let dir = images_dir();
    let path = dir.join(format!("{:016x}.png", hasher.finish()));
    if path.is_file() {
        return Some(path);
    }
    let written = picture
        .to_png()
        .map_err(|error| error.to_string())
        .and_then(|png| {
            std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&path, png))
                .map_err(|error| error.to_string())
        });
    match written {
        Ok(()) => Some(path),
        Err(error) => {
            log::info!("no se pudo preparar la imagen de un aviso: {error}");
            None
        }
    }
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
