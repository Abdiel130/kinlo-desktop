// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Listas de la UI que se actualizan por llave: cada fila conserva su componente mientras
//! exista, así nada salta ni repite su animación de entrada. Lo que desaparece no se quita de
//! golpe: se marca `leaving` para que la UI lo encoja, y se barre después.

use std::collections::HashSet;

use slint::{Model, VecModel};

/// Una fila con llave y con la marca de que se está yendo.
pub trait Keyed: Clone + PartialEq {
    fn key(&self) -> &str;
    fn leaving(&self) -> bool;
    fn set_leaving(&mut self, leaving: bool);
}

/// Deja `model` como `target`, en el mismo orden. Lo que sobra queda marcado `leaving` en su
/// lugar. Devuelve si quedó algo por barrer.
pub fn sync<T: Keyed + 'static>(model: &VecModel<T>, target: &[T]) -> bool {
    let wanted: HashSet<&str> = target.iter().map(Keyed::key).collect();
    let mut leaving = false;
    for row in 0..model.row_count() {
        let Some(mut data) = model.row_data(row) else {
            continue;
        };
        if !wanted.contains(data.key()) {
            leaving = true;
            if !data.leaving() {
                data.set_leaving(true);
                model.set_row_data(row, data);
            }
        }
    }

    let mut cursor = 0;
    for item in target {
        // Las que se van se quedan donde estaban: se saltan.
        while let Some(row) = model.row_data(cursor) {
            if row.leaving() && row.key() != item.key() {
                cursor += 1;
            } else {
                break;
            }
        }
        match position(model, item.key()) {
            Some(at) if at == cursor => {
                if model.row_data(at).as_ref() != Some(item) {
                    model.set_row_data(at, item.clone());
                }
            }
            Some(at) => {
                model.remove(at);
                if at < cursor {
                    cursor -= 1;
                }
                model.insert(cursor, item.clone());
            }
            None => model.insert(cursor, item.clone()),
        }
        cursor += 1;
    }
    leaving
}

/// Quita lo que terminó de irse.
pub fn sweep<T: Keyed + 'static>(model: &VecModel<T>) {
    for row in (0..model.row_count()).rev() {
        if model.row_data(row).is_some_and(|data| data.leaving()) {
            model.remove(row);
        }
    }
}

/// Quita una fila ya, sin animar (la UI ya la animó).
pub fn remove<T: Keyed + 'static>(model: &VecModel<T>, key: &str) {
    if let Some(at) = position(model, key) {
        model.remove(at);
    }
}

fn position<T: Keyed + 'static>(model: &VecModel<T>, key: &str) -> Option<usize> {
    (0..model.row_count()).find(|&row| model.row_data(row).is_some_and(|data| data.key() == key))
}

/// Una lista que solo crece al final (los globos de un chat): actualiza en su lugar las filas
/// que cambiaron (por ejemplo al llegar una miniatura) y agrega lo nuevo sin recrear lo que ya
/// estaba; si se encogió, se reemplaza completa.
pub fn extend_or_replace<T: Clone + PartialEq + 'static>(model: &VecModel<T>, target: Vec<T>) {
    let count = model.row_count();
    if count <= target.len() {
        for (row, item) in target.into_iter().enumerate() {
            if row < count {
                if model.row_data(row).as_ref() != Some(&item) {
                    model.set_row_data(row, item);
                }
            } else {
                model.push(item);
            }
        }
    } else {
        model.set_vec(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    struct Row {
        key: &'static str,
        value: u32,
        leaving: bool,
    }

    impl Keyed for Row {
        fn key(&self) -> &str {
            self.key
        }
        fn leaving(&self) -> bool {
            self.leaving
        }
        fn set_leaving(&mut self, leaving: bool) {
            self.leaving = leaving;
        }
    }

    fn row(key: &'static str, value: u32) -> Row {
        Row {
            key,
            value,
            leaving: false,
        }
    }

    fn keys(model: &VecModel<Row>) -> Vec<(&'static str, bool)> {
        model.iter().map(|r| (r.key, r.leaving)).collect()
    }

    #[test]
    fn missing_rows_leave_in_place_and_are_swept_later() {
        let model = VecModel::from(vec![row("a", 1), row("b", 1), row("c", 1)]);
        let pending = sync(&model, &[row("d", 1), row("a", 1), row("c", 2)]);
        assert!(pending);
        assert_eq!(
            keys(&model),
            [("d", false), ("a", false), ("b", true), ("c", false)]
        );
        assert_eq!(model.row_data(3).map(|r| r.value), Some(2));
        sweep(&model);
        assert_eq!(keys(&model), [("d", false), ("a", false), ("c", false)]);
    }

    #[test]
    fn a_row_that_comes_back_stops_leaving_and_rows_move() {
        let model = VecModel::from(vec![row("a", 1), row("b", 1)]);
        sync(&model, &[row("b", 1)]);
        assert_eq!(keys(&model), [("a", true), ("b", false)]);
        assert!(!sync(&model, &[row("b", 1), row("a", 1)]));
        assert_eq!(keys(&model), [("b", false), ("a", false)]);
        remove(&model, "b");
        assert_eq!(keys(&model), [("a", false)]);
    }

    #[test]
    fn bubbles_grow_without_rebuilding() {
        let model = VecModel::from(vec![1, 2]);
        extend_or_replace(&model, vec![1, 2, 3]);
        assert_eq!(model.iter().collect::<Vec<_>>(), [1, 2, 3]);
        extend_or_replace(&model, vec![7]);
        assert_eq!(model.iter().collect::<Vec<_>>(), [7]);
    }
}
