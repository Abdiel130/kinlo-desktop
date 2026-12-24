// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Datos de esta PC tal como se muestran al vincular y en «Acerca de».

/// Nombre con el que se reconoce esta PC en la red.
pub fn host_name() -> String {
    let from_env = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME"));
    let name = from_env
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_default();
    name.trim().to_owned()
}

/// Sistema operativo en minúsculas ("linux", "windows"…); la UI decide cómo se ve.
pub fn os_id() -> &'static str {
    std::env::consts::OS
}

/// Nombre y versión del sistema tal como los da el propio sistema ("Debian GNU/Linux 13 (trixie)",
/// "Windows 11 23H2 (22631)"). Si no se puede saber, el nombre corto de la plataforma.
pub fn os_name() -> String {
    detailed_os_name().unwrap_or_else(|| match std::env::consts::OS {
        "windows" => "Windows".to_owned(),
        "linux" => "Linux".to_owned(),
        other => other.to_owned(),
    })
}

#[cfg(target_os = "linux")]
fn detailed_os_name() -> Option<String> {
    let release = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    os_release_value(&release, "PRETTY_NAME")
}

#[cfg(windows)]
fn detailed_os_name() -> Option<String> {
    use std::os::windows::process::CommandExt;
    // Sin esto, cada consulta abriría una consola por un instante.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let mut parts = line.split_whitespace();
            (parts.next()? == key).then(|| parts.skip(1).collect::<Vec<_>>().join(" "))
        })
    };
    let build: u32 = value("CurrentBuild")?.parse().ok()?;
    // El registro dice «Windows 10» también en Windows 11: lo que manda es el número de build.
    let edition = if build >= 22_000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    Some(match value("DisplayVersion") {
        Some(version) if !version.is_empty() => format!("{edition} {version} ({build})"),
        _ => format!("{edition} ({build})"),
    })
}

#[cfg(not(any(target_os = "linux", windows)))]
fn detailed_os_name() -> Option<String> {
    None
}

/// Copia texto UTF-8 al portapapeles de esta PC. Devuelve `true` si se pudo escribir.
pub fn copy_to_clipboard(text: &str) -> bool {
    copy_platform(text)
}

#[cfg(target_os = "linux")]
fn copy_platform(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let candidates: &[(&str, &[&str])] = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        &[
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ]
    } else {
        &[
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
            ("wl-copy", &[]),
        ]
    };
    for &(program, args) in candidates {
        let Ok(mut child) = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take()
            && stdin.write_all(text.as_bytes()).is_ok()
        {
            drop(stdin);
            if child.wait().is_ok_and(|s| s.success()) {
                return true;
            }
        }
    }
    false
}

#[cfg(windows)]
fn copy_platform(text: &str) -> bool {
    use std::ptr;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    use windows_sys::Win32::System::Ole::CF_UNICODETEXT;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len().saturating_mul(std::mem::size_of::<u16>());
    // SAFETY: llamadas directas a la API Win32 de portapapeles con memoria global válida.
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return false;
        }
        let mut ok = false;
        if EmptyClipboard() != 0 {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if !mem.is_null() {
                let dst = GlobalLock(mem).cast::<u16>();
                if !dst.is_null() {
                    ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                    GlobalUnlock(mem);
                    if !SetClipboardData(u32::from(CF_UNICODETEXT), mem).is_null() {
                        ok = true;
                    } else {
                        GlobalFree(mem);
                    }
                } else {
                    GlobalFree(mem);
                }
            }
        }
        CloseClipboard();
        ok
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn copy_platform(_text: &str) -> bool {
    false
}

/// Valor de una clave de `/etc/os-release`, sin comillas.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn os_release_value(release: &str, key: &str) -> Option<String> {
    release.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix('=')?;
        let value = value.trim().trim_matches('"').trim_matches('\'');
        (!value.is_empty()).then(|| value.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pretty_name_from_os_release() {
        let release = "NAME=\"Debian GNU/Linux\"\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n";
        assert_eq!(
            os_release_value(release, "PRETTY_NAME").as_deref(),
            Some("Debian GNU/Linux 13 (trixie)")
        );
        assert_eq!(os_release_value(release, "VERSION_ID"), None);
    }

    #[test]
    fn os_name_is_never_empty() {
        assert!(!os_name().is_empty());
    }
}
