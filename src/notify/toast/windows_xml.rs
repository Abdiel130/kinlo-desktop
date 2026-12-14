// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! El aviso de Windows en su formato XML. Está aparte del resto del backend para que sus pruebas
//! también corran en Linux.

use std::path::Path;

use super::{Toast, Words, clip, escape_markup};

const MAX_TITLE: usize = 120;
const MAX_BODY: usize = 600;
pub const REPLY_INPUT: &str = "reply";
pub const ACTION_REPLY: &str = "reply";
pub const ACTION_OPEN: &str = "open";

/// El aviso completo: quién y qué dice, de qué app y celular viene, su imagen y sus botones.
///
/// - Un chat lleva la foto del remitente en círculo, como lo muestra Windows en sus apps de
///   mensajes, y suena como mensaje (`Notification.IM`), no como aviso cualquiera.
/// - Si el chat se responde, el campo para escribir y «Enviar» van en el propio aviso.
/// - «Abrir» siempre lleva a Kinlo; un clic en el aviso, también.
pub fn toast_xml(toast: &Toast, words: &Words, image: Option<&Path>) -> String {
    let title = escape_markup(&clip(&toast.title, MAX_TITLE));
    let body = escape_markup(&clip(&toast.body, MAX_BODY));
    let origin = escape_markup(&format!("{} · {}", toast.app, toast.phone_name));
    let image = image.map_or_else(String::new, |path| {
        let crop = if toast.chat {
            r#" hint-crop="circle""#
        } else {
            ""
        };
        format!(
            r#"<image placement="appLogoOverride"{crop} src="{}"/>"#,
            escape_markup(&file_uri(path))
        )
    });
    let reply = if toast.can_reply {
        format!(
            r#"<input id="{REPLY_INPUT}" type="text" placeHolderContent="{}"/><action content="{}" arguments="{ACTION_REPLY}" activationType="foreground" hint-inputId="{REPLY_INPUT}"/>"#,
            escape_markup(&words.reply_placeholder),
            escape_markup(&words.send),
        )
    } else {
        String::new()
    };
    let open = format!(
        r#"<action content="{}" arguments="{ACTION_OPEN}" activationType="foreground"/>"#,
        escape_markup(&words.open)
    );
    let audio = if toast.chat {
        r#"<audio src="ms-winsoundevent:Notification.IM"/>"#
    } else {
        ""
    };
    format!(
        r#"<toast launch="{ACTION_OPEN}" activationType="foreground"><visual><binding template="ToastGeneric"><text hint-maxLines="1">{title}</text><text>{body}</text><text placement="attribution">{origin}</text>{image}</binding></visual><actions>{reply}{open}</actions>{audio}</toast>"#
    )
}

/// `C:\Users\Ana\…\x.png` → `file:///C:/Users/Ana/…/x.png`, como lo pide Windows a las apps
/// sin paquete.
fn file_uri(path: &Path) -> String {
    format!("file:///{}", path.to_string_lossy().replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::Picture;
    use crate::notify::toast::ToastId;

    fn words() -> Words {
        Words {
            open: "Abrir".into(),
            reply: "Responder".into(),
            reply_placeholder: "Escribe una respuesta…".into(),
            send: "Enviar".into(),
        }
    }

    fn toast(chat: bool, can_reply: bool) -> Toast {
        Toast {
            id: ToastId {
                phone: "cel".into(),
                key: "k".into(),
            },
            app: "WhatsApp".into(),
            phone_name: "Pixel <8>".into(),
            title: "Ana & Luis".into(),
            body: "¿Vienes?".into(),
            image: Some(Picture {
                width: 1,
                height: 1,
                rgba: vec![0; 4].into(),
            }),
            can_reply,
            chat,
        }
    }

    #[test]
    fn a_chat_has_round_photo_im_sound_reply_and_open() {
        let path = Path::new(r"C:\Users\Ana Pérez\AppData\Local\Temp\Kinlo\a.png");
        let xml = toast_xml(&toast(true, true), &words(), Some(path));
        assert!(xml.contains(
            r#"<image placement="appLogoOverride" hint-crop="circle" src="file:///C:/Users/Ana Pérez/AppData/Local/Temp/Kinlo/a.png"/>"#
        ));
        assert!(xml.contains("Notification.IM"));
        assert!(xml.contains(r#"placeHolderContent="Escribe una respuesta…""#));
        assert!(xml.contains(r#"<action content="Enviar" arguments="reply""#));
        assert!(xml.contains(r#"<action content="Abrir" arguments="open""#));
        assert!(xml.contains("<text hint-maxLines=\"1\">Ana &amp; Luis</text>"));
        assert!(xml.contains("WhatsApp · Pixel &lt;8&gt;"));
    }

    #[test]
    fn a_plain_notice_has_square_icon_default_sound_and_only_open() {
        let path = Path::new(r"C:\Temp\b.png");
        let xml = toast_xml(&toast(false, false), &words(), Some(path));
        assert!(
            xml.contains(r#"<image placement="appLogoOverride" src="file:///C:/Temp/b.png"/>"#)
        );
        assert!(!xml.contains("<audio"));
        assert!(!xml.contains("<input"));
        assert!(xml.contains("<actions><action content=\"Abrir\""));
    }

    #[test]
    fn without_a_file_there_is_no_image() {
        let xml = toast_xml(&toast(true, false), &words(), None);
        assert!(!xml.contains("<image"));
    }
}
