// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Temporizador de pausa contado en la PC: pausa en 15/30/60 minutos o al terminar la canción
//! actual. Usa un solo `slint::Timer` cancelable; cuando está apagado no consume nada.

use std::time::{Duration, Instant};

use slint::{Timer, TimerMode};

use crate::{SleepTimerKind, SleepTimerState};

/// Modo activo del temporizador de pausa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SleepMode {
    Off,
    Until(Instant),
    EndOfTrack { track_key: String },
}

pub struct SleepTimer {
    mode: SleepMode,
    timer: Timer,
}

impl Default for SleepTimer {
    fn default() -> Self {
        Self {
            mode: SleepMode::Off,
            timer: Timer::default(),
        }
    }
}

impl SleepTimer {
    pub fn cancel(&mut self) {
        self.mode = SleepMode::Off;
        self.timer.stop();
    }

    pub fn set_minutes(
        &mut self,
        minutes: u64,
        on_fire: impl Fn() + 'static,
        on_refresh: impl Fn() + 'static,
    ) {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(minutes.saturating_mul(60));
        self.mode = SleepMode::Until(deadline);
        self.schedule_next(now, on_fire, on_refresh);
    }

    pub fn set_end_of_track(&mut self, track_key: String) {
        self.timer.stop();
        self.mode = SleepMode::EndOfTrack { track_key };
    }

    /// Revisa si cambió la canción mientras esperaba «al terminar la canción».
    /// Devuelve `true` si corresponde pausar ahora.
    pub fn on_track_changed(&mut self, new_track_key: &str) -> bool {
        if let SleepMode::EndOfTrack { track_key } = &self.mode
            && track_key != new_track_key
        {
            self.cancel();
            return true;
        }
        false
    }

    /// Revisa si la canción llegó al final mientras esperaba «al terminar la canción».
    pub fn on_track_finished(&mut self) -> bool {
        if matches!(self.mode, SleepMode::EndOfTrack { .. }) {
            self.cancel();
            return true;
        }
        false
    }

    /// Estado listo para la UI.
    pub fn ui_state(&self, now: Instant) -> SleepTimerState {
        match &self.mode {
            SleepMode::Off => SleepTimerState {
                kind: SleepTimerKind::Off,
                minutes_left: 0,
            },
            SleepMode::Until(deadline) => {
                let left_secs = deadline.saturating_duration_since(now).as_secs();
                let mins = left_secs.div_ceil(60).max(1);
                SleepTimerState {
                    kind: SleepTimerKind::Minutes,
                    minutes_left: i32::try_from(mins).unwrap_or(i32::MAX),
                }
            }
            SleepMode::EndOfTrack { .. } => SleepTimerState {
                kind: SleepTimerKind::EndOfTrack,
                minutes_left: 0,
            },
        }
    }

    /// Reprograma el temporizador tras un minuto o dispara `on_fire` al vencer.
    pub fn tick(
        &mut self,
        now: Instant,
        on_fire: impl Fn() + 'static,
        on_refresh: impl Fn() + 'static,
    ) -> bool {
        let SleepMode::Until(deadline) = self.mode else {
            self.timer.stop();
            return false;
        };
        if now >= deadline {
            self.cancel();
            on_fire();
            return true;
        }
        self.schedule_next(now, on_fire, on_refresh);
        false
    }

    fn schedule_next(
        &self,
        now: Instant,
        on_fire: impl Fn() + 'static,
        on_refresh: impl Fn() + 'static,
    ) {
        let SleepMode::Until(deadline) = self.mode else {
            self.timer.stop();
            return;
        };
        let remaining = deadline.saturating_duration_since(now);
        if remaining.is_zero() {
            on_fire();
            return;
        }
        // Despierta al cambiar el minuto restante, o al vencerse si queda menos de un minuto.
        let step = remaining.min(Duration::from_secs(60));
        self.timer.start(TimerMode::SingleShot, step, on_refresh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_of_track_triggers_once_when_song_changes() {
        let mut sleep = SleepTimer::default();
        sleep.set_end_of_track("a".into());
        assert!(!sleep.on_track_changed("a"));
        assert!(sleep.on_track_changed("b"));
        // Ya se apagó al dispararse.
        assert!(!sleep.on_track_changed("c"));
    }

    #[test]
    fn ui_state_reports_remaining_minutes() {
        let mut sleep = SleepTimer::default();
        let now = Instant::now();
        sleep.mode = SleepMode::Until(now + Duration::from_secs(90));
        let state = sleep.ui_state(now);
        assert_eq!(state.kind, SleepTimerKind::Minutes);
        assert_eq!(state.minutes_left, 2);
    }
}
