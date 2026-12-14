// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Avisos del sistema para las notificaciones del celular: el servicio de notificaciones de
//! freedesktop en Linux y los avisos de Windows. Corren en su propio hilo, que duerme mientras no
//! hay nada que mostrar, así la UI nunca espera al sistema.
//!
//! Kinlo recuerda cada aviso que mostró para poder retirarlo: al quitarse la notificación en el
//! celular, al perder la sesión y al cerrar la app.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;
#[cfg(any(windows, test))]
mod windows_xml;

use std::sync::mpsc;
use std::time::Duration;

use super::Picture;

/// Un aviso: de qué celular y qué notificación.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToastId {
    pub phone: String,
    pub key: String,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: ToastId,
    /// Nombre de la app del celular («WhatsApp»).
    pub app: String,
    /// Nombre del celular.
    pub phone_name: String,
    pub title: String,
    pub body: String,
    pub image: Option<Picture>,
    pub can_reply: bool,
    pub chat: bool,
}

/// Los textos de los avisos. Vienen de la UI (`ToastWords` en Slint): en Rust no hay texto
/// visible.
#[derive(Debug, Clone, Default)]
pub struct Words {
    pub open: String,
    /// El botón que despliega el campo para responder (KDE) o abre el chat (GNOME). Windows no
    /// lo necesita: su aviso ya trae el campo a la vista, con «Enviar» al lado.
    #[cfg_attr(windows, allow(dead_code))]
    pub reply: String,
    pub reply_placeholder: String,
    pub send: String,
}

/// Lo que la persona hizo con un aviso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToastAction {
    Open(ToastId),
    Reply(ToastId, String),
}

pub type OnAction = Box<dyn Fn(ToastAction) + Send + Sync>;

/// Un sistema de avisos. Cada plataforma tiene el suyo; si no hay ninguno, no se avisa nada.
trait Backend {
    fn show(&mut self, toast: &Toast);
    fn close(&mut self, id: &ToastId);
    fn close_phone(&mut self, phone: &str);
    fn close_all(&mut self);
}

enum Command {
    Show(Box<Toast>),
    Close(ToastId),
    ClosePhone(String),
    /// Retira todo y avisa cuando terminó.
    CloseAll(mpsc::Sender<()>),
}

/// Al cerrar la app, cuánto se espera a que el sistema retire los avisos.
const CLOSE_ALL_BUDGET: Duration = Duration::from_millis(800);

pub struct Toaster {
    commands: Option<mpsc::Sender<Command>>,
}

impl Toaster {
    /// Arranca el hilo de avisos. Si el sistema no tiene dónde avisar, el `Toaster` no hace nada.
    pub fn start(words: Words, on_action: OnAction) -> Self {
        let (tx, rx) = mpsc::channel::<Command>();
        let spawned = std::thread::Builder::new()
            .name("kinlo-toast".into())
            .spawn(move || {
                let Some(mut backend) = backend(words, on_action) else {
                    log::info!("este sistema no tiene servicio de notificaciones");
                    return;
                };
                // El hilo duerme en `recv` hasta que hay algo que hacer.
                for command in rx {
                    match command {
                        Command::Show(toast) => backend.show(&toast),
                        Command::Close(id) => backend.close(&id),
                        Command::ClosePhone(phone) => backend.close_phone(&phone),
                        Command::CloseAll(done) => {
                            backend.close_all();
                            let _ = done.send(());
                        }
                    }
                }
                backend.close_all();
            });
        match spawned {
            Ok(_) => Self { commands: Some(tx) },
            Err(error) => {
                log::error!("no se pudo iniciar el hilo de avisos: {error}");
                Self { commands: None }
            }
        }
    }

    /// Uno que nunca avisa (pruebas, o sin hilo).
    #[cfg(test)]
    pub fn silent() -> Self {
        Self { commands: None }
    }

    fn send(&self, command: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(command);
        }
    }

    pub fn show(&self, toast: Toast) {
        self.send(Command::Show(Box::new(toast)));
    }

    pub fn close(&self, id: ToastId) {
        self.send(Command::Close(id));
    }

    pub fn close_phone(&self, phone: &str) {
        self.send(Command::ClosePhone(phone.to_owned()));
    }
}

impl Drop for Toaster {
    /// Al cerrar Kinlo no queda ningún aviso del celular en el sistema.
    fn drop(&mut self) {
        let Some(tx) = self.commands.take() else {
            return;
        };
        let (done, wait) = mpsc::channel();
        if tx.send(Command::CloseAll(done)).is_ok() {
            let _ = wait.recv_timeout(CLOSE_ALL_BUDGET);
        }
    }
}

#[cfg(target_os = "linux")]
fn backend(words: Words, on_action: OnAction) -> Option<Box<dyn Backend>> {
    linux::Freedesktop::connect(words, on_action).map(|b| Box::new(b) as Box<dyn Backend>)
}

#[cfg(windows)]
fn backend(words: Words, on_action: OnAction) -> Option<Box<dyn Backend>> {
    windows::WindowsToasts::connect(words, on_action).map(|b| Box::new(b) as Box<dyn Backend>)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn backend(_words: Words, _on_action: OnAction) -> Option<Box<dyn Backend>> {
    None
}

/// Texto plano para servicios que entienden marcado: `&`, `<` y `>` se escriben como entidades.
#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
fn escape_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Un aviso no necesita un libro: el sistema lo recorta igual y así se mueve menos memoria.
#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_escaped_and_long_text_clipped() {
        assert_eq!(
            escape_markup("<b>Tom & Jerry</b>"),
            "&lt;b&gt;Tom &amp; Jerry&lt;/b&gt;"
        );
        assert_eq!(clip("ñandú", 3), "ñan…");
        assert_eq!(clip("hola", 10), "hola");
    }

    #[test]
    fn a_silent_toaster_accepts_everything() {
        let toaster = Toaster::silent();
        let id = ToastId {
            phone: "cel".into(),
            key: "k".into(),
        };
        toaster.show(Toast {
            id: id.clone(),
            app: "WhatsApp".into(),
            phone_name: "Pixel".into(),
            title: "Ana".into(),
            body: "Hola".into(),
            image: None,
            can_reply: true,
            chat: true,
        });
        toaster.close(id);
        toaster.close_phone("cel");
    }
}
