// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Figura del código QR con la forma de Kinlo.
//!
//! Los módulos oscuros de cada fila se funden en píldoras y se entregan como comandos de trazo
//! SVG en centésimas de módulo. Los tres ojos y el centro (donde va el logo) se dejan fuera: la UI
//! los dibuja como anillos redondeados.

use std::fmt::Write as _;

use qrcode::{Color, EcLevel, QrCode};

/// Tamaño de un ojo del QR, en módulos.
const EYE: usize = 7;
/// Hueco vertical y en las puntas de cada píldora, en módulos.
const INSET: f32 = 0.1;
/// Unidades de trazo por módulo: con curvas tan chicas el renderizador usa pocos segmentos; en
/// centésimas de módulo salen redondas.
const SCALE: f32 = 100.0;
/// Distancia de los controles de una Bézier que aproxima un cuarto de círculo, por radio.
const CIRCLE_HANDLE: f32 = 0.552_284_8;
/// El logo ocupa cerca de este ancho del código; con corrección Q el código se sigue leyendo.
const BADGE_RATIO: f32 = 0.19;

#[derive(Debug, thiserror::Error)]
pub enum QrError {
    #[error("el contenido no cabe en un código QR: {0}")]
    Encode(#[from] qrcode::types::QrError),
}

/// Lo que la UI necesita para dibujar el código.
#[derive(Debug, Clone, PartialEq)]
pub struct QrShape {
    /// Comandos de trazo SVG de los módulos (sin ojos ni centro), en centésimas de módulo.
    pub commands: String,
    /// Módulos por lado.
    pub modules: usize,
    /// Lado del hueco central para el logo, en módulos (siempre impar para quedar centrado).
    pub badge_modules: usize,
}

pub fn shape(payload: &str) -> Result<QrShape, QrError> {
    let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::Q)?;
    let modules = code.width();
    let colors = code.to_colors();
    let badge_modules = badge_size(modules);
    let badge_start = (modules - badge_modules) / 2;
    let in_badge = |x: usize, y: usize| {
        (badge_start..badge_start + badge_modules).contains(&x)
            && (badge_start..badge_start + badge_modules).contains(&y)
    };
    let is_dark = |x: usize, y: usize| {
        colors[y * modules + x] == Color::Dark && !in_eye(x, y, modules) && !in_badge(x, y)
    };

    let mut commands = String::new();
    for y in 0..modules {
        let mut x = 0;
        while x < modules {
            if !is_dark(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while x < modules && is_dark(x, y) {
                x += 1;
            }
            push_pill(&mut commands, start, x, y);
        }
    }

    Ok(QrShape {
        commands,
        modules,
        badge_modules,
    })
}

fn badge_size(modules: usize) -> usize {
    let size = (modules as f32 * BADGE_RATIO).round() as usize;
    size | 1
}

fn in_eye(x: usize, y: usize, modules: usize) -> bool {
    let near = |v: usize| v < EYE;
    let far = |v: usize| v >= modules - EYE;
    (near(x) && near(y)) || (far(x) && near(y)) || (near(x) && far(y))
}

/// Píldora de la columna `start` a la `end` (exclusiva) en la fila `y`.
///
/// Las puntas son cuartos de círculo con curvas Bézier, que el renderizador aproxima bien aun en
/// tamaños tan chicos.
fn push_pill(out: &mut String, start: usize, end: usize, y: usize) {
    let radius = (0.5 - INSET) * SCALE;
    let handle = radius * CIRCLE_HANDLE;
    let left = (start as f32 + INSET) * SCALE + radius;
    let right = (end as f32 - INSET) * SCALE - radius;
    let top = (y as f32 + INSET) * SCALE;
    let middle = (y as f32 + 0.5) * SCALE;
    let bottom = (y as f32 + 1.0 - INSET) * SCALE;
    let n = |value: f32| num(value);
    // En un módulo suelto no hay tramo recto: un segmento de largo cero deja una punta en el
    // suavizado de bordes.
    let (to_right, to_left) = match end - start {
        1 => (String::new(), String::new()),
        _ => (format!("H{}", n(right)), format!("H{}", n(left))),
    };
    // Escribir en un String no falla.
    let _ = write!(
        out,
        "M{l} {t}{to_right}C{rh} {t} {ro} {mt} {ro} {m}C{ro} {mb} {rh} {b} {r} {b}\
         {to_left}C{lh} {b} {lo} {mb} {lo} {m}C{lo} {mt} {lh} {t} {l} {t}Z",
        l = n(left),
        r = n(right),
        t = n(top),
        m = n(middle),
        b = n(bottom),
        rh = n(right + handle),
        lh = n(left - handle),
        ro = n(right + radius),
        lo = n(left - radius),
        mt = n(middle - handle),
        mb = n(middle + handle),
    );
}

/// Número corto: sin ceros de más, para que la cadena no crezca de balde.
fn num(value: f32) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_skips_eyes_and_badge() {
        let shape = shape("KINLO:1:PRUEBA").expect("debe codificar");
        assert!(shape.modules >= 21);
        assert_eq!(shape.badge_modules % 2, 1);
        assert!(shape.commands.starts_with('M'));
        // Ninguna píldora empieza dentro del ojo de arriba a la izquierda.
        assert!(!shape.commands.contains("M50 10H"));
    }

    #[test]
    fn single_module_is_a_circle() {
        let mut out = String::new();
        push_pill(&mut out, 3, 4, 2);
        assert!(out.starts_with("M350 210C372.09 210 390 227.91 390 250"));
        assert!(!out.contains('H'));
        assert!(out.ends_with("Z"));
    }

    #[test]
    fn short_numbers() {
        assert_eq!(num(3.0), "3");
        assert_eq!(num(2.10), "2.1");
        assert_eq!(num(0.4), "0.4");
    }
}
