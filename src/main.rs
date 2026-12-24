// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
// En release no se abre una consola junto a la ventana en Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod discovery;
mod identity;
mod link;
mod logging;
mod media;
mod notify;
mod pairing;
mod presence;
mod protocol;
mod store;
mod system;
mod transport;
mod ui;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    logging::init();
    let window = AppWindow::new()?;
    let _controller = ui::attach(&window);
    window.run()
}
