// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Datos de la pantalla «Acerca de»: cómo es esta PC para Kinlo y todo lo de terceros que viaja
//! dentro del binario, con su licencia.
//!
//! El listado de terceros lo genera `scripts/third-party.py` en `assets/third-party.json` y se
//! embebe aquí (un solo binario). Una prueba avisa si `Cargo.lock` cambió y no se regeneró.

use std::path::Path;

use serde::Deserialize;

use crate::identity::Fingerprint;
use crate::{discovery, store, system};

const THIRD_PARTY: &str = include_str!("../assets/third-party.json");
/// La licencia de Kinlo, para mostrarla completa.
pub const OWN_LICENSE: &str = include_str!("../LICENSE");
const CERT_FILE: &str = "identity.crt";

/// Plataforma de este binario, como la anota el listado.
const PLATFORM: &str = if cfg!(windows) { "windows" } else { "linux" };

#[derive(Debug, thiserror::Error)]
pub enum AboutError {
    #[error("el listado de licencias de terceros está dañado: {0}")]
    Corrupt(#[from] serde_json::Error),
}

#[derive(Debug, Deserialize)]
struct Listing {
    #[cfg_attr(not(test), allow(dead_code))]
    lock_sha256: String,
    components: Vec<Component>,
    texts: Vec<String>,
}

/// Algo de terceros que va dentro del binario.
#[derive(Debug, Clone, Deserialize)]
pub struct Component {
    pub name: String,
    pub version: String,
    /// Expresión SPDX tal como la declara el autor.
    pub license: String,
    /// `crate`, `runtime`, `c-library` o `font`; la UI decide cómo se ve.
    pub kind: String,
    pub platforms: Vec<String>,
    pub authors: String,
    pub url: String,
    texts: Vec<usize>,
}

/// Lo de terceros que trae este binario, con los textos de sus licencias.
pub struct ThirdParty {
    pub components: Vec<Component>,
    texts: Vec<String>,
}

impl ThirdParty {
    /// El listado embebido, solo con lo que se enlaza en esta plataforma.
    pub fn load() -> Result<Self, AboutError> {
        let listing: Listing = serde_json::from_str(THIRD_PARTY)?;
        let components = listing
            .components
            .into_iter()
            .filter(|c| c.platforms.iter().any(|p| p == PLATFORM))
            .collect();
        Ok(Self {
            components,
            texts: listing.texts,
        })
    }

    /// Listado vacío, por si el embebido no se pudiera leer: la app sigue abriendo.
    pub fn empty() -> Self {
        Self {
            components: Vec::new(),
            texts: Vec::new(),
        }
    }

    /// Los componentes cuyo nombre o licencia contienen `query` (sin importar mayúsculas).
    pub fn search(&self, query: &str) -> Vec<(usize, &Component)> {
        let query = query.trim().to_lowercase();
        self.components
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                query.is_empty()
                    || c.name.to_lowercase().contains(&query)
                    || c.license.to_lowercase().contains(&query)
            })
            .collect()
    }

    /// Los textos de licencia de un componente, uno tras otro.
    pub fn text_of(&self, index: usize) -> Option<String> {
        let component = self.components.get(index)?;
        let parts: Vec<&str> = component
            .texts
            .iter()
            .filter_map(|&i| self.texts.get(i).map(String::as_str))
            .collect();
        Some(reflow(
            &parts.join("\n\n────────────────────────────────────────\n\n"),
        ))
    }

    /// Versión de Slint que va dentro, para los créditos.
    pub fn version_of(&self, name: &str) -> Option<&str> {
        self.components
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.version.as_str())
    }
}

/// Cómo es esta PC para Kinlo. Todo son datos: las palabras las pone la UI.
pub struct SystemFacts {
    pub host: String,
    pub os_name: String,
    pub arch: &'static str,
    /// Direcciones locales con su prefijo, separadas por « · ».
    pub networks: String,
    /// Huella completa en grupos de cuatro, o vacío si aún no hay identidad.
    pub fingerprint: String,
    pub data_dir: String,
}

pub fn system_facts() -> SystemFacts {
    let dir = store::config_dir().ok();
    let fingerprint = dir
        .as_deref()
        .and_then(saved_fingerprint)
        .map(|fp| grouped(&fp.hex().to_uppercase()))
        .unwrap_or_default();
    let networks = discovery::local_networks()
        .iter()
        .map(|net| format!("{}/{}", net.ip, net.prefix))
        .collect::<Vec<_>>()
        .join(" · ");
    SystemFacts {
        host: system::host_name(),
        os_name: system::os_name(),
        arch: std::env::consts::ARCH,
        networks,
        fingerprint,
        data_dir: dir.map(|d| d.display().to_string()).unwrap_or_default(),
    }
}

/// La huella de esta PC, sin crear la identidad si todavía no existe.
fn saved_fingerprint(dir: &Path) -> Option<Fingerprint> {
    let der = store::read_file(&dir.join(CERT_FILE)).ok()??;
    Some(Fingerprint::of_cert(&der))
}

/// Une los renglones que el texto original cortó a mano (unos 72 caracteres), para que la
/// pantalla los acomode a su ancho. Los títulos cortos, las listas y los párrafos se respetan:
/// solo cambian saltos de línea por espacios, nunca el texto.
pub fn reflow(text: &str) -> String {
    /// Un renglón más corto que esto no viene de un corte manual: es un título o un dato.
    const WRAPPED_LINE: usize = 50;
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        out.push_str(if out.ends_with(' ') {
            line.trim_start()
        } else {
            line
        });
        let Some(next) = lines.get(i + 1) else { break };
        let joins = !line.trim().is_empty()
            && !next.trim().is_empty()
            && line.trim_end().chars().count() >= WRAPPED_LINE
            && !starts_an_item(next.trim_start());
        if joins {
            out.truncate(out.trim_end().len());
            out.push(' ');
        } else {
            out.push('\n');
        }
    }
    out
}

/// El renglón abre un elemento de lista («-», «*», «1.», «a)», «(b)»…), no sigue el anterior.
fn starts_an_item(line: &str) -> bool {
    if line.starts_with(['-', '*', '•']) {
        return true;
    }
    let marker: String = line.chars().take_while(|c| *c != ' ').collect();
    let bare = marker.trim_start_matches('(');
    let body = bare.trim_end_matches(['.', ')']);
    marker.len() <= 5
        && bare.len() > body.len()
        && !body.is_empty()
        && (body.chars().all(|c| c.is_ascii_digit())
            || (body.chars().count() == 1 && body.chars().all(|c| c.is_ascii_lowercase())))
}

fn grouped(hex: &str) -> String {
    hex.as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Abre un enlace público en el navegador de la persona. Solo `https://`: Kinlo no navega, solo
/// le pasa el enlace al sistema cuando la persona lo pide con un clic.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") || url.chars().any(char::is_whitespace) {
        return;
    }
    let result = if cfg!(windows) {
        std::process::Command::new("explorer").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(error) = result {
        log::warn!("no se pudo abrir el enlace: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// Cargo.lock sin la versión de Kinlo, igual que `scripts/third-party.py`: subir de
    /// versión con `up-version.sh` no cambia a los terceros y no debe romper esta prueba.
    fn without_own_version(lock: &str) -> String {
        const OWN: &str = "name = \"kinlo\"\nversion = \"";
        let Some(start) = lock.find(OWN).map(|at| at + OWN.len()) else {
            return lock.to_owned();
        };
        let end = lock[start..].find('"').map_or(start, |len| start + len);
        format!("{}{}", &lock[..start], &lock[end..])
    }

    #[test]
    fn listing_matches_the_lock_file() {
        let listing: Listing = serde_json::from_str(THIRD_PARTY).expect("listado");
        let lock = without_own_version(include_str!("../Cargo.lock"));
        let lock = data_encoding::HEXLOWER.encode(&Sha256::digest(lock.as_bytes()));
        assert_eq!(
            listing.lock_sha256, lock,
            "Cargo.lock cambió: corre `python3 scripts/third-party.py`"
        );
    }

    #[test]
    fn version_bump_keeps_the_listing_valid() {
        let lock = "[[package]]\nname = \"kinlo\"\nversion = \"0.1.0\"\n";
        let bumped = lock.replace("0.1.0", "0.2.0");
        assert_eq!(without_own_version(lock), without_own_version(&bumped));
        assert_eq!(
            without_own_version(lock),
            "[[package]]\nname = \"kinlo\"\nversion = \"\"\n"
        );
    }

    #[test]
    fn every_component_has_its_license_text() {
        let listing: Listing = serde_json::from_str(THIRD_PARTY).expect("listado");
        for component in &listing.components {
            assert!(!component.texts.is_empty(), "{} sin texto", component.name);
            assert!(component.texts.iter().all(|&i| i < listing.texts.len()));
        }
    }

    #[test]
    fn this_platform_ships_slint_rust_and_the_fonts() {
        let third = ThirdParty::load().expect("listado");
        for name in ["slint", "Rust std", "Geist", "Instrument Serif"] {
            assert!(third.version_of(name).is_some(), "falta {name}");
        }
        let slint = third.search("slint").into_iter().next().expect("slint");
        assert!(
            third
                .text_of(slint.0)
                .expect("texto")
                .contains("GNU GENERAL PUBLIC LICENSE")
        );
    }

    #[test]
    fn search_ignores_case_and_matches_licenses() {
        let third = ThirdParty::load().expect("listado");
        assert_eq!(third.search("").len(), third.components.len());
        assert!(!third.search("TOKIO").is_empty());
        assert!(
            third
                .search("mpl-2.0")
                .iter()
                .all(|(_, c)| c.license.contains("MPL"))
        );
    }

    #[test]
    fn reflow_joins_wrapped_lines_and_keeps_structure() {
        let text = "  The GNU General Public License is a free, copyleft license for\nsoftware and other kinds of works.\n\n                Preamble\n\n  0. Definitions.\n    a) The work must carry prominent notices stating that you modified\n    it, and giving a relevant date.\n    b) Another item.\nCopyright (c) 2014 Foo\nBar Baz";
        let flowed = reflow(text);
        assert!(flowed.contains("copyleft license for software and other kinds of works."));
        assert!(flowed.contains("\n\n                Preamble\n\n"));
        assert!(
            flowed.contains("you modified it, and giving a relevant date.\n    b) Another item.")
        );
        assert!(flowed.contains("Copyright (c) 2014 Foo\nBar Baz"));
        // Solo cambian espacios y saltos de línea, nunca las palabras.
        let words = |t: &str| t.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(words(&flowed), words(text));
    }

    #[test]
    fn whole_gpl_keeps_every_word() {
        let words = |t: &str| t.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(words(&reflow(OWN_LICENSE)), words(OWN_LICENSE));
        assert!(reflow(OWN_LICENSE).lines().count() < OWN_LICENSE.lines().count() / 2);
    }

    #[test]
    fn fingerprint_is_grouped_by_four() {
        assert_eq!(grouped("ABCDEF0123"), "ABCD EF01 23");
    }
}
