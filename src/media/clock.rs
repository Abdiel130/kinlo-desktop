// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Reloj de eventos visibles de la música: dice cuánto tiempo real falta hasta que cambie el
//! segundo mostrado o la línea de la letra. Un solo temporizador atiende ambos, sin despertar por
//! cuadro.

use std::time::Duration;

/// Piso mínimo para no programar un temporizador de 0 ms por redondeo.
const MIN_WAIT_MS: u64 = 16;

/// Cuánto falta en la canción para que cambie el segundo mostrado (a velocidad 1×).
#[cfg(test)]
pub fn until_next_second(position_ms: u64) -> Duration {
    Duration::from_millis(1_000 - position_ms % 1_000)
}

/// Tiempo real hasta el próximo cambio visible: el siguiente segundo de la canción o la siguiente
/// marca ordenada en `markers` (por ejemplo, una línea de letra), ajustado a la velocidad `speed`.
pub fn next_wakeup(position_ms: u64, speed: f32, markers: &[u64]) -> Duration {
    let next_second = (position_ms / 1_000)
        .saturating_add(1)
        .saturating_mul(1_000);
    let next_marker = markers
        .partition_point(|&m| m <= position_ms)
        .checked_sub(0)
        .and_then(|idx| markers.get(idx).copied());
    let target = match next_marker {
        Some(marker) => next_second.min(marker),
        None => next_second,
    };
    let delta_track = target.saturating_sub(position_ms);
    let rate = if speed.is_finite() && speed > 0.05 {
        f64::from(speed)
    } else {
        1.0
    };
    let real_ms = ((delta_track as f64) / rate).ceil() as u64;
    Duration::from_millis(real_ms.max(MIN_WAIT_MS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wakes_up_when_the_second_changes() {
        assert_eq!(until_next_second(83_250), Duration::from_millis(750));
        assert_eq!(until_next_second(0), Duration::from_millis(1_000));
        assert_eq!(next_wakeup(83_250, 1.0, &[]), Duration::from_millis(750));
    }

    #[test]
    fn wakes_up_early_for_an_upcoming_marker() {
        let markers = [1_000, 1_450, 3_200];
        assert_eq!(
            next_wakeup(1_100, 1.0, &markers),
            Duration::from_millis(350)
        );
        // Pasada la marca de 1450, el próximo evento visible es el segundo 2000.
        assert_eq!(
            next_wakeup(1_450, 1.0, &markers),
            Duration::from_millis(550)
        );
    }

    #[test]
    fn adjusts_real_wait_to_playback_speed() {
        assert_eq!(next_wakeup(1_000, 2.0, &[]), Duration::from_millis(500));
        assert_eq!(next_wakeup(1_000, 0.5, &[]), Duration::from_millis(2_000));
        assert_eq!(
            next_wakeup(1_000, 2.0, &[1_400]),
            Duration::from_millis(200)
        );
    }
}
