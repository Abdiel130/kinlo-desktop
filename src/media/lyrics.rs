// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Motor de letras: interpreta LRC sincronizado y letra simple, encuentra la línea actual con
//! búsqueda binaria y calcula cuándo cambia la línea siguiente para el reloj único.

/// Una línea de letra lista para mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    /// Instante en milisegundos si la letra está sincronizada; `None` en letra simple.
    pub time_ms: Option<u64>,
    pub text: String,
}

/// Letra de la canción actual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lyrics {
    Synced {
        lines: Vec<LyricLine>,
        /// Marcas ordenadas en milisegundos (mismo orden que `lines`) para el reloj.
        marks: Vec<u64>,
        source: Option<String>,
    },
    Plain {
        lines: Vec<LyricLine>,
        source: Option<String>,
    },
    Instrumental {
        source: Option<String>,
    },
    None,
}

impl Lyrics {
    /// Construye la letra desde los campos crudos de `media.lyrics`.
    pub fn from_raw(kind: &str, text: Option<&str>, source: Option<String>) -> Self {
        match kind {
            "synced" => {
                let raw = text.unwrap_or_default();
                let lines = parse_lrc(raw);
                if lines.is_empty() {
                    let plain = parse_plain(raw);
                    if plain.is_empty() {
                        Self::None
                    } else {
                        Self::Plain {
                            lines: plain,
                            source,
                        }
                    }
                } else {
                    let marks = lines.iter().filter_map(|l| l.time_ms).collect();
                    Self::Synced {
                        lines,
                        marks,
                        source,
                    }
                }
            }
            "plain" => {
                let lines = parse_plain(text.unwrap_or_default());
                if lines.is_empty() {
                    Self::None
                } else {
                    Self::Plain { lines, source }
                }
            }
            "instrumental" => Self::Instrumental { source },
            _ => Self::None,
        }
    }

    pub fn lines(&self) -> &[LyricLine] {
        match self {
            Self::Synced { lines, .. } | Self::Plain { lines, .. } => lines,
            Self::Instrumental { .. } | Self::None => &[],
        }
    }

    pub fn source(&self) -> Option<&str> {
        match self {
            Self::Synced { source, .. }
            | Self::Plain { source, .. }
            | Self::Instrumental { source } => source.as_deref(),
            Self::None => None,
        }
    }

    #[cfg(test)]
    pub fn is_synced(&self) -> bool {
        matches!(self, Self::Synced { .. })
    }

    #[cfg(test)]
    pub fn is_plain(&self) -> bool {
        matches!(self, Self::Plain { .. })
    }

    /// Índice de la línea que corresponde a `position_ms`.
    pub fn active_line(&self, position_ms: u64, duration_ms: u64) -> Option<usize> {
        match self {
            Self::Synced { marks, .. } => {
                if marks.is_empty() {
                    return None;
                }
                let idx = marks.partition_point(|&t| t <= position_ms);
                idx.checked_sub(1)
            }
            Self::Plain { lines, .. } => {
                if lines.is_empty() || duration_ms == 0 {
                    return None;
                }
                let ratio = (position_ms as f64 / duration_ms as f64).clamp(0.0, 1.0);
                let idx = (ratio * lines.len() as f64).floor() as usize;
                Some(idx.min(lines.len() - 1))
            }
            Self::Instrumental { .. } | Self::None => None,
        }
    }

    /// Marcas de cambio de línea para despertar el reloj único cuando corresponda.
    pub fn marks(&self) -> &[u64] {
        match self {
            Self::Synced { marks, .. } => marks,
            Self::Plain { .. } | Self::Instrumental { .. } | Self::None => &[],
        }
    }
}

/// Interpreta texto LRC (`[mm:ss.xx] línea`), incluyendo varias marcas por línea y `[offset:ms]`.
pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    let mut entries: Vec<(u64, usize, String)> = Vec::new();
    let mut order = 0usize;

    for raw_line in raw.lines() {
        let mut rest = raw_line.trim();
        if rest.is_empty() {
            continue;
        }
        let mut times = Vec::new();
        while let Some(after_open) = rest.strip_prefix('[') {
            let Some((tag, tail)) = after_open.split_once(']') else {
                break;
            };
            if let Some(time) = parse_timestamp(tag) {
                times.push(time);
                rest = tail;
            } else if let Some(val) = tag
                .strip_prefix("offset:")
                .or_else(|| tag.strip_prefix("OFFSET:"))
            {
                if let Ok(parsed) = val.trim().parse::<i64>() {
                    offset_ms = parsed;
                }
                rest = tail;
                break;
            } else {
                // Etiqueta de metadatos ([ar:...], [ti:...]) u otra no temporal.
                rest = tail;
                if times.is_empty() {
                    break;
                }
            }
        }
        if times.is_empty() {
            continue;
        }
        let text = rest.trim();
        if text.is_empty() {
            continue;
        }
        for time in times {
            let adjusted = (time as i64).saturating_sub(offset_ms).max(0) as u64;
            entries.push((adjusted, order, text.to_owned()));
            order += 1;
        }
    }

    entries.sort_by_key(|(time, seq, _)| (*time, *seq));
    entries
        .into_iter()
        .map(|(time, _, text)| LyricLine {
            time_ms: Some(time),
            text,
        })
        .collect()
}

/// Interpreta letra simple (sin marcas de tiempo).
pub fn parse_plain(raw: &str) -> Vec<LyricLine> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| LyricLine {
            time_ms: None,
            text: line.to_owned(),
        })
        .collect()
}

/// Parsea `mm:ss`, `mm:ss.xx` o `mm:ss.xxx` (también con `:` en lugar de `.`).
fn parse_timestamp(tag: &str) -> Option<u64> {
    let tag = tag.trim();
    let (min_str, sec_part) = tag.split_once(':')?;
    let minutes: u64 = min_str.parse().ok()?;
    let (sec_str, frac_ms) = match sec_part
        .split_once('.')
        .or_else(|| sec_part.split_once(':'))
    {
        Some((s, f)) => {
            let ms = match f.len() {
                0 => 0,
                1 => f.parse::<u64>().ok()? * 100,
                2 => f.parse::<u64>().ok()? * 10,
                _ => f[..3].parse::<u64>().ok()?,
            };
            (s, ms)
        }
        None => (sec_part, 0),
    };
    let seconds: u64 = sec_str.parse().ok()?;
    Some(minutes * 60_000 + seconds * 1_000 + frac_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_with_multiple_tags_and_sorts() {
        let raw = "\
[ti:Luz de neón]
[00:12.50][01:02.00] Coro repetido
[00:05.2] Primera línea
[00:20.125] Tercera línea
";
        let lyrics = Lyrics::from_raw("synced", Some(raw), Some("LRCLIB".into()));
        assert!(lyrics.is_synced());
        assert_eq!(lyrics.source(), Some("LRCLIB"));
        assert_eq!(lyrics.lines().len(), 4);
        assert_eq!(lyrics.lines()[0].time_ms, Some(5_200));
        assert_eq!(lyrics.lines()[0].text, "Primera línea");
        assert_eq!(lyrics.lines()[1].time_ms, Some(12_500));
        assert_eq!(lyrics.lines()[2].time_ms, Some(20_125));
        assert_eq!(lyrics.lines()[3].time_ms, Some(62_000));

        assert_eq!(lyrics.active_line(1_000, 120_000), None);
        assert_eq!(lyrics.active_line(5_200, 120_000), Some(0));
        assert_eq!(lyrics.active_line(19_999, 120_000), Some(1));
        assert_eq!(lyrics.active_line(65_000, 120_000), Some(3));
    }

    #[test]
    fn plain_lyrics_advance_proportionally() {
        let raw = "Línea uno\n\nLínea dos\nLínea tres\nLínea cuatro\n";
        let lyrics = Lyrics::from_raw("plain", Some(raw), Some("LRCLIB".into()));
        assert!(lyrics.is_plain());
        assert_eq!(lyrics.lines().len(), 4);
        assert_eq!(lyrics.active_line(0, 100_000), Some(0));
        assert_eq!(lyrics.active_line(25_000, 100_000), Some(1));
        assert_eq!(lyrics.active_line(55_000, 100_000), Some(2));
        assert_eq!(lyrics.active_line(99_000, 100_000), Some(3));
        assert_eq!(lyrics.active_line(50_000, 0), None);
    }

    #[test]
    fn instrumental_and_empty_are_handled() {
        let inst = Lyrics::from_raw("instrumental", None, Some("LRCLIB".into()));
        assert!(matches!(inst, Lyrics::Instrumental { .. }));
        assert_eq!(inst.active_line(10_000, 100_000), None);

        let none = Lyrics::from_raw("none", None, None);
        assert_eq!(none, Lyrics::None);
    }
}
