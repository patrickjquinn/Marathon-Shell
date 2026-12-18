// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! Marathon Flash's desktop app: finds a phone in `MediaTek` download mode,
//! identifies it, reads its partition table and backs its startup partitions
//! up, and shows a device's install plan. Writing comes later.

mod phones;
mod state;
mod ui;
mod view;
mod worker;

use std::borrow::Cow;
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use gpui::{
    px, size, App, AppContext as _, Bounds, Task, TitlebarOptions, WindowBounds, WindowHandle,
    WindowOptions,
};
use marathon_flash::device::{self, Manifest};

const FONTS: [&[u8]; 5] = [
    include_bytes!("../../../marathon-fonts/source-sans-3/SourceSans3-ExtraLight.ttf"),
    include_bytes!("../../../marathon-fonts/source-sans-3/SourceSans3-Light.ttf"),
    include_bytes!("../../../marathon-fonts/source-sans-3/SourceSans3-Regular.ttf"),
    include_bytes!("../../../marathon-fonts/source-sans-3/SourceSans3-Semibold.ttf"),
    include_bytes!("../../../shell/resources/fonts/JetBrainsMono-Regular.ttf"),
];

/// The window's icon (X11; Wayland takes it from the desktop file's app id).
const ICON: &[u8] = include_bytes!("../../../docs/brand/assets/app/marathon-flash-icon-256.png");

#[allow(
    clippy::print_stderr,
    reason = "errors before or instead of the window"
)]
fn main() -> ExitCode {
    let manifests = match device::manifests() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let agent = env::var_os("MARATHON_FLASH_DA").map(PathBuf::from);
    gpui_platform::application().run(move |cx: &mut App| match open(cx, manifests, agent) {
        Ok(window) => cx
            .spawn(async move |cx| {
                if let Err(e) = window.await {
                    eprintln!("error: opening the window: {e:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach(),
        Err(e) => {
            eprintln!("error: {e:#}");
            cx.quit();
        }
    });
    ExitCode::SUCCESS
}

fn open(
    cx: &mut App,
    manifests: Vec<Manifest>,
    agent: Option<PathBuf>,
) -> Result<Task<Result<WindowHandle<view::MarathonFlash>>>> {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect())
        .context("loading the fonts")?;
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
    let window = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1040.), px(720.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Marathon Flash".into()),
                ..TitlebarOptions::default()
            }),
            app_id: Some("marathon-flash".into()),
            icon: image::load_from_memory(ICON)
                .ok()
                .map(|i| Arc::new(i.into_rgba8())),
            ..WindowOptions::default()
        },
        |_, cx| cx.new(|cx| view::MarathonFlash::new(manifests, agent, cx)),
    );
    cx.activate(true);
    Ok(window)
}
