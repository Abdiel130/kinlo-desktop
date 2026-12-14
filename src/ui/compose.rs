// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! «Mensaje nuevo» sin UI: buscar en la libreta del celular (aquí, sin volver a preguntarle) y
//! decidir por qué canales se le puede escribir a cada quien.

use crate::protocol::message::{ChannelInfo, ContactBook, ContactInfo};

use super::launcher::normalize;

/// Cuántos resultados se muestran a la vez.
pub const MAX_RESULTS: usize = 40;
/// Desde cuántos dígitos lo escrito se ofrece como número suelto.
const LOOSE_MIN_DIGITS: usize = 5;

/// Un resultado: un contacto de la libreta o el número tal como se escribió.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    Contact(usize),
    Loose(String),
}

/// La libreta lista para buscar.
pub struct Directory {
    pub book: ContactBook,
    entries: Vec<Entry>,
}

struct Entry {
    name: String,
    words: Vec<String>,
    digits: Vec<String>,
}

fn digits_of(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// Lo escrito parece un número de teléfono: solo dígitos, espacios y signos de marcar.
fn as_number(query: &str) -> Option<String> {
    let trimmed = query.trim();
    let phone_like = trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || " +-().".contains(c));
    let digits = digits_of(trimmed);
    (phone_like && digits.len() >= LOOSE_MIN_DIGITS).then(|| {
        let plus = if trimmed.starts_with('+') { "+" } else { "" };
        format!("{plus}{digits}")
    })
}

impl Directory {
    pub fn new(book: ContactBook) -> Self {
        let entries = book
            .items
            .iter()
            .map(|contact| {
                let name = normalize(&contact.name);
                Entry {
                    words: name
                        .split(|c: char| !c.is_alphanumeric())
                        .filter(|w| !w.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    name,
                    digits: contact
                        .numbers
                        .iter()
                        .map(|n| digits_of(&n.number))
                        .collect(),
                }
            })
            .collect();
        Self { book, entries }
    }

    /// Quienes coinciden con lo escrito: primero los que empiezan igual, luego los favoritos y
    /// luego en el orden de la libreta. Sin búsqueda, los primeros de la libreta (favoritos
    /// primero, como los manda el celular).
    pub fn search(&self, query: &str) -> Vec<Hit> {
        let normalized = normalize(query.trim());
        let terms: Vec<&str> = normalized
            .split(|c: char| !c.is_alphanumeric() && c != '+')
            .filter(|t| !t.is_empty())
            .collect();
        let mut hits: Vec<Hit> = Vec::new();
        // Un número escrito con espacios o guiones se busca entero, no por pedazos.
        let typed = as_number(query);
        if let Some(number) = &typed {
            hits.push(Hit::Loose(number.clone()));
        }
        let typed_digits = typed.as_deref().map(digits_of);
        let mut scored: Vec<(usize, u32)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let by_number = typed_digits
                    .as_deref()
                    .is_some_and(|digits| entry.digits.iter().any(|d| d.contains(digits)));
                let score = if by_number {
                    1
                } else {
                    entry.score(&normalized, &terms)?
                };
                let starred = self.book.items.get(index).is_some_and(|c| c.starred);
                Some((index, score * 2 + u32::from(starred)))
            })
            .collect();
        scored.sort_by_key(|hit| std::cmp::Reverse(hit.1));
        hits.extend(scored.into_iter().map(|(index, _)| Hit::Contact(index)));
        hits.truncate(MAX_RESULTS);
        hits
    }

    pub fn contact(&self, index: usize) -> Option<&ContactInfo> {
        self.book.items.get(index)
    }

    /// Por dónde se le puede escribir a un contacto (o a un número suelto, con `None`). Primero
    /// los chats que ya están abiertos en el celular (se mandan sin tocarlo); luego el resto en
    /// el orden del celular.
    pub fn channels_for(&self, contact: Option<&ContactInfo>) -> Vec<(ChannelInfo, bool)> {
        // Si ningún contacto trae cuentas de una app, el celular no las sabe (la app no
        // sincroniza la libreta): no se puede descartar a nadie por eso.
        let known = |id: &str| {
            self.book
                .items
                .iter()
                .any(|c| c.channels.iter().any(|ch| ch == id))
        };
        let mut picked: Vec<(ChannelInfo, bool)> = self
            .book
            .channels
            .iter()
            .filter_map(|channel| {
                let id = channel.id.as_str();
                let direct = contact.is_some_and(|c| c.direct.iter().any(|d| d == id));
                let has_account = contact.is_some_and(|c| c.channels.iter().any(|ch| ch == id));
                let offered = match id {
                    "sms" => true,
                    "whatsapp" | "whatsapp_business" => {
                        contact.is_none() || direct || has_account || !known(id)
                    }
                    "telegram" | "signal" => {
                        contact.is_some() && (direct || has_account || !known(id))
                    }
                    _ => false,
                };
                offered.then(|| (channel.clone(), direct || id == "sms"))
            })
            .collect();
        // Estable: lo directo (no SMS) primero, lo demás como lo ordena el celular.
        picked.sort_by_key(|(channel, direct)| !(*direct && channel.id != "sms"));
        picked
    }
}

impl Entry {
    fn score(&self, query: &str, terms: &[&str]) -> Option<u32> {
        if terms.is_empty() {
            return Some(0);
        }
        let mut score = u32::from(self.name.starts_with(query)) * 3;
        for term in terms {
            let numeric = term.chars().all(|c| c.is_ascii_digit() || c == '+');
            score += if self.words.iter().any(|w| w.starts_with(term)) {
                2
            } else if numeric
                && term.trim_start_matches('+').len() >= 3
                && self
                    .digits
                    .iter()
                    .any(|d| d.contains(term.trim_start_matches('+')))
            {
                1
            } else {
                return None;
            };
        }
        Some(score)
    }
}

/// Iniciales para la cara de un contacto: dos palabras como mucho.
pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Un color estable para cada nombre, de una paleta que se lee bien en claro y en oscuro.
pub fn tint_for(seed: &str) -> (u8, u8, u8) {
    const PALETTE: [(u8, u8, u8); 8] = [
        (0x7C, 0xB8, 0xFF),
        (0xFF, 0x9F, 0x7A),
        (0x9B, 0xE1, 0x5D),
        (0xC9, 0x9B, 0xFF),
        (0xFF, 0xC8, 0x57),
        (0x5E, 0xD6, 0xD1),
        (0xFF, 0x8A, 0xB8),
        (0xB8, 0xC4, 0x7A),
    ];
    // FNV-1a: estable entre ejecuciones (el hasher de la biblioteca no lo es).
    let hash = seed.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    PALETTE[hash as usize % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::message::ContactNumber;

    fn contact(name: &str, number: &str, channels: &[&str], direct: &[&str]) -> ContactInfo {
        ContactInfo {
            id: name.into(),
            name: name.into(),
            starred: name.starts_with('Z'),
            numbers: vec![ContactNumber {
                number: number.into(),
                kind: "mobile".into(),
                label: None,
            }],
            channels: channels.iter().map(|s| (*s).to_owned()).collect(),
            direct: direct.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    fn channel(id: &str) -> ChannelInfo {
        ChannelInfo {
            id: id.into(),
            app: id.into(),
            name: id.into(),
            icon: None,
            tint: None,
            ready: true,
        }
    }

    fn directory() -> Directory {
        Directory::new(ContactBook {
            access: true,
            channels: ["sms", "whatsapp", "telegram"].map(channel).to_vec(),
            items: vec![
                contact("Zoé Ramírez", "+52 55 1234 5678", &["whatsapp"], &[]),
                contact(
                    "Ana López",
                    "+52 55 8765 4321",
                    &["whatsapp", "telegram"],
                    &["telegram"],
                ),
                contact("Mamá", "+52 33 1111 2222", &[], &[]),
            ],
        })
    }

    #[test]
    fn finds_by_name_without_accents_and_by_digits() {
        let dir = directory();
        assert_eq!(dir.search("mama"), [Hit::Contact(2)]);
        assert_eq!(dir.search("ram"), [Hit::Contact(0)]);
        assert_eq!(dir.search("lopez ana"), [Hit::Contact(1)]);
        assert_eq!(dir.search("8765"), [Hit::Contact(1)]);
        assert!(dir.search("nadie").is_empty());
        // Sin búsqueda, toda la libreta en su orden.
        assert_eq!(dir.search(" ").len(), 3);
    }

    #[test]
    fn a_typed_number_is_offered_first() {
        let dir = directory();
        assert_eq!(
            dir.search("+52 (33) 1111"),
            [Hit::Loose("+52331111".into()), Hit::Contact(2)]
        );
        assert_eq!(
            dir.search("55 8765 4321")[..2],
            [Hit::Loose("5587654321".into()), Hit::Contact(1)]
        );
        assert_eq!(dir.search("123"), [Hit::Contact(0)]);
        assert_eq!(dir.search("999"), []);
    }

    #[test]
    fn channels_follow_what_the_phone_knows() {
        let dir = directory();
        let ids = |contact: Option<&ContactInfo>| -> Vec<(String, bool)> {
            dir.channels_for(contact)
                .into_iter()
                .map(|(c, direct)| (c.id, direct))
                .collect()
        };
        // Con un chat abierto en Telegram, ese va primero y es directo.
        assert_eq!(
            ids(dir.contact(1)),
            [
                ("telegram".into(), true),
                ("sms".into(), true),
                ("whatsapp".into(), false)
            ]
        );
        // Mamá no tiene WhatsApp según el celular (que sí sabe de otros): solo SMS.
        assert_eq!(ids(dir.contact(2)), [("sms".into(), true)]);
        // Un número suelto: SMS y WhatsApp, nunca Telegram.
        assert_eq!(
            ids(None),
            [("sms".into(), true), ("whatsapp".into(), false)]
        );
    }

    #[test]
    fn faces_have_initials_and_stable_colors() {
        assert_eq!(initials("ana maría lópez"), "AM");
        assert_eq!(initials("  "), "");
        assert_eq!(tint_for("Ana"), tint_for("Ana"));
    }
}
