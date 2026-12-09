// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Búsqueda del lanzador del tablero. Los textos de cada acción viven en `ActionCatalog` (Slint);
//! aquí solo se ordenan según lo que se escribe. Cada mosaico conserva su fila en el modelo y
//! solo cambia su lugar (`slot`), así la UI lo desliza a su nuevo sitio en vez de recrearlo.

use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::{ActionCatalog, ActionId, ActionTile, AppWindow};

/// Los mosaicos del lanzador y el índice para buscarlos.
pub struct Launcher {
    tiles: Rc<VecModel<ActionTile>>,
    order: Rc<VecModel<ActionId>>,
    index: SearchIndex,
}

impl Launcher {
    /// Lee el catálogo de la UI, pone todas las acciones en su lugar y atiende la búsqueda.
    pub fn attach(window: &AppWindow) -> Rc<Self> {
        let catalog = window.global::<ActionCatalog>().get_items();
        let defs: Vec<_> = catalog.iter().collect();
        let index = SearchIndex::new(
            defs.iter()
                .map(|def| (def.title.as_str(), def.keywords.as_str())),
        );
        let tiles: Vec<ActionTile> = defs
            .iter()
            .enumerate()
            .map(|(slot, def)| ActionTile {
                def: def.clone(),
                slot: slot as i32,
                badge: 0,
            })
            .collect();
        let order: Vec<ActionId> = defs.iter().map(|def| def.id).collect();

        let launcher = Rc::new(Self {
            tiles: Rc::new(VecModel::from(tiles)),
            order: Rc::new(VecModel::from(order)),
            index,
        });
        window.set_action_tiles(ModelRc::from(Rc::clone(&launcher.tiles)));
        window.set_action_order(ModelRc::from(Rc::clone(&launcher.order)));

        let from = Rc::clone(&launcher);
        window.on_search_actions(move |query| from.search(&query));
        launcher
    }

    /// Reacomoda los mosaicos según la búsqueda: los que coinciden, en orden de relevancia.
    fn search(&self, query: &str) {
        let ranked = self.index.rank(query);
        for row in 0..self.tiles.row_count() {
            let Some(mut tile) = self.tiles.row_data(row) else {
                continue;
            };
            let slot = ranked
                .iter()
                .position(|&hit| hit == row)
                .map_or(-1, |slot| slot as i32);
            if tile.slot != slot {
                tile.slot = slot;
                self.tiles.set_row_data(row, tile);
            }
        }
        let order: Vec<ActionId> = ranked
            .iter()
            .filter_map(|&row| self.tiles.row_data(row).map(|tile| tile.def.id))
            .collect();
        self.order.set_vec(order);
    }

    /// Cuántas cosas nuevas tiene una acción (mensajes, archivos recibidos).
    pub fn set_badge(&self, id: ActionId, count: i32) {
        for row in 0..self.tiles.row_count() {
            if let Some(mut tile) = self.tiles.row_data(row) {
                if tile.def.id == id && tile.badge != count {
                    tile.badge = count;
                    self.tiles.set_row_data(row, tile);
                }
            }
        }
    }
}

/// Texto de cada acción listo para comparar: sin mayúsculas ni acentos y partido en palabras.
struct SearchIndex {
    entries: Vec<Entry>,
}

struct Entry {
    title: String,
    title_words: Vec<String>,
    keywords: Vec<String>,
}

impl SearchIndex {
    fn new<'a>(items: impl Iterator<Item = (&'a str, &'a str)>) -> Self {
        let entries = items
            .map(|(title, keywords)| {
                let title = normalize(title);
                Entry {
                    title_words: words(&title),
                    title,
                    keywords: words(&normalize(keywords)),
                }
            })
            .collect();
        Self { entries }
    }

    /// Índices de las acciones que coinciden, de la más a la menos relevante. Sin búsqueda,
    /// todas en el orden del catálogo.
    fn rank(&self, query: &str) -> Vec<usize> {
        let query = normalize(query);
        let terms = words(&query);
        if terms.is_empty() {
            return (0..self.entries.len()).collect();
        }
        let mut hits: Vec<(usize, u32)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.score(&query, &terms).map(|score| (index, score)))
            .collect();
        // Estable: a igual relevancia, se respeta el orden del catálogo.
        hits.sort_by_key(|hit| std::cmp::Reverse(hit.1));
        hits.into_iter().map(|(index, _)| index).collect()
    }
}

impl Entry {
    /// Relevancia de la acción para la búsqueda; `None` si alguna palabra no aparece.
    fn score(&self, query: &str, terms: &[String]) -> Option<u32> {
        let mut score = if self.title.starts_with(query) { 10 } else { 0 };
        for term in terms {
            score += if self
                .title_words
                .iter()
                .any(|w| w.starts_with(term.as_str()))
            {
                4
            } else if self.keywords.iter().any(|w| w.starts_with(term.as_str())) {
                2
            } else if self.title.contains(term.as_str()) {
                1
            } else {
                return None;
            };
        }
        Some(score)
    }
}

/// Minúsculas y sin acentos, para que «musica» encuentre «Música».
pub(super) fn normalize(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> SearchIndex {
        SearchIndex::new(
            [
                ("Spotify", "música canción reproducir"),
                ("Enviar archivos", "subir mandar compartir"),
                ("Recibidos", "descargas archivos"),
                ("Mensajes", "sms whatsapp chat"),
            ]
            .into_iter(),
        )
    }

    #[test]
    fn sin_busqueda_quedan_todas_en_su_orden() {
        assert_eq!(index().rank(""), vec![0, 1, 2, 3]);
        assert_eq!(index().rank("   "), vec![0, 1, 2, 3]);
    }

    #[test]
    fn ignora_mayusculas_y_acentos() {
        assert_eq!(index().rank("MUSICA"), vec![0]);
        assert_eq!(index().rank("canción"), vec![0]);
    }

    #[test]
    fn el_titulo_pesa_mas_que_las_palabras_clave() {
        // «archivos» está en el título de Enviar y en las palabras clave de Recibidos.
        assert_eq!(index().rank("archivos"), vec![1, 2]);
    }

    #[test]
    fn todas_las_palabras_deben_aparecer() {
        assert_eq!(index().rank("enviar arch"), vec![1]);
        assert!(index().rank("enviar spotify").is_empty());
    }

    #[test]
    fn el_inicio_del_titulo_gana() {
        assert_eq!(index().rank("re")[0], 2);
    }
}
