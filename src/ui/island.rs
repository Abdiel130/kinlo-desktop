// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! La fila de la Isla: lo que pasa de verdad (una notificación, un mensaje enviado) se cuenta
//! por turnos, cada cosa unos segundos. Quien pinta la Isla pregunta qué toca ahora.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::IslandActivity;

/// Cuánto se queda cada cosa en la Isla.
pub const SHOW_FOR: Duration = Duration::from_millis(4600);
/// Más de esto esperando ya no es noticia: se cuentan solo las más nuevas.
const MAX_WAITING: usize = 3;

#[derive(Default)]
pub struct IslandQueue {
    current: Option<(IslandActivity, Instant)>,
    waiting: VecDeque<IslandActivity>,
}

impl IslandQueue {
    /// Agrega algo que contar. Si es de la misma llave que lo que se muestra (otro mensaje del
    /// mismo chat), lo reemplaza en su lugar en vez de hacer fila.
    pub fn push(&mut self, activity: IslandActivity, now: Instant) {
        if let Some((current, until)) = &mut self.current
            && !activity.key.is_empty()
            && current.key == activity.key
            && current.kind == activity.kind
        {
            *current = activity;
            *until = now + SHOW_FOR;
            return;
        }
        self.waiting
            .retain(|w| activity.key.is_empty() || w.key != activity.key);
        self.waiting.push_back(activity);
        while self.waiting.len() > MAX_WAITING {
            self.waiting.pop_front();
        }
    }

    /// Lo que toca mostrar en este momento, si hay algo.
    pub fn current(&mut self, now: Instant) -> Option<&IslandActivity> {
        if self
            .current
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
        {
            self.current = None;
        }
        if self.current.is_none()
            && let Some(next) = self.waiting.pop_front()
        {
            self.current = Some((next, now + SHOW_FOR));
        }
        self.current.as_ref().map(|(activity, _)| activity)
    }

    /// Olvida lo que hable de esta llave (la notificación se fue).
    pub fn forget(&mut self, key: &str) {
        self.waiting.retain(|w| w.key != key);
        if self.current.as_ref().is_some_and(|(c, _)| c.key == key) {
            self.current = None;
        }
    }

    pub fn clear(&mut self) {
        self.current = None;
        self.waiting.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ActivityKind;

    fn activity(key: &str, title: &str) -> IslandActivity {
        IslandActivity {
            kind: ActivityKind::Notification,
            title: title.into(),
            key: key.into(),
            ..Default::default()
        }
    }

    #[test]
    fn takes_turns_and_merges_the_same_chat() {
        let t = Instant::now();
        let mut queue = IslandQueue::default();
        assert!(queue.current(t).is_none());
        queue.push(activity("a", "1"), t);
        queue.push(activity("b", "2"), t);
        assert_eq!(
            queue.current(t).map(|a| a.title.to_string()),
            Some("1".into())
        );
        // Otro mensaje del chat que se muestra lo reemplaza sin hacer fila.
        queue.push(activity("a", "3"), t);
        assert_eq!(
            queue.current(t).map(|a| a.title.to_string()),
            Some("3".into())
        );
        let later = t + SHOW_FOR + SHOW_FOR / 2;
        assert_eq!(
            queue.current(later).map(|a| a.title.to_string()),
            Some("2".into())
        );
        queue.forget("b");
        assert!(queue.current(later).is_none());
    }

    #[test]
    fn only_the_newest_wait() {
        let t = Instant::now();
        let mut queue = IslandQueue::default();
        for key in ["a", "b", "c", "d", "e"] {
            queue.push(activity(key, key), t);
        }
        assert_eq!(
            queue.current(t).map(|a| a.key.to_string()),
            Some("c".into())
        );
        queue.clear();
        assert!(queue.current(t).is_none());
    }
}
