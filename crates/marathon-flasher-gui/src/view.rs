// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The window. Colours, type and spacing follow `docs/UI_DESIGN_SYSTEM.md`:
//! the dark surface ladder, one teal accent on the active path, sharp corners.

use std::path::PathBuf;

use async_channel::Sender;
use gpui::{
    div, prelude::*, px, relative, rgb, AnyElement, Context, Div, FontWeight, PathPromptOptions,
    SharedString, Stateful, Task, Window,
};
use marathon_flasher::device::{Manifest, Protocol};
use marathon_flasher::gpt::Partition;
use marathon_flasher::human_size;
use marathon_flasher::mtk::brom::{chip, Identity};
use marathon_flasher::usb::hex;

use crate::state::{manifest_for, Model, Note, Status};
use crate::worker::{self, Command, Event};

pub const SANS: &str = "Source Sans 3";
pub const MONO: &str = "JetBrains Mono";

const FLOOR: u32 = 0x0004_0404;
const SURFACE: u32 = 0x000d_0d0e;
const ELEVATED: u32 = 0x0016_1718;
const LINE: u32 = 0x0028_2829;
const TEXT: u32 = 0x00f5_f5f5;
const SECONDARY: u32 = 0x009a_9a9a;
const HINT: u32 = 0x005a_5a5a;
const ACCENT: u32 = 0x001d_e9b6;
const ERROR: u32 = 0x00ef_4444;

pub struct Flasher {
    manifests: Vec<Manifest>,
    selected: usize,
    agent: Option<PathBuf>,
    model: Model,
    commands: Sender<Command>,
    _events: Task<()>,
}

impl Flasher {
    pub fn new(manifests: Vec<Manifest>, agent: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let (commands, events) = worker::spawn(agent.clone());
        let events = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |this, cx| this.apply(event, cx)).is_err() {
                    break;
                }
            }
        });
        // The first this flasher can talk to.
        let selected = manifests
            .iter()
            .position(|m| m.install.protocol == Protocol::MtkDa)
            .unwrap_or(0);
        Self {
            manifests,
            selected,
            agent,
            model: Model::default(),
            commands,
            _events: events,
        }
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        if let Event::Identified(id) = &event {
            if let Some(i) = manifest_for(&self.manifests, id.hwcode) {
                self.selected = i;
            }
        }
        self.model.apply(event);
        cx.notify();
    }

    fn command(&self, command: Command) {
        // The worker stops only once the window has gone.
        self.commands.send_blocking(command).ok();
    }

    fn choose_agent(cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| {
                match picked {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            this.command(Command::Agent(path.clone()));
                            this.agent = Some(path);
                        }
                    }
                    Ok(Err(e)) => {
                        this.model.note = Some(Note::Failed(format!("the file chooser: {e:#}")));
                    }
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn back_up(partition: Partition, cx: &mut Context<Self>) {
        let dir = std::env::home_dir().unwrap_or_default();
        let picked = cx.prompt_for_new_path(&dir, Some(&format!("{}.img", partition.name)));
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| {
                match picked {
                    Ok(Ok(Some(path))) => {
                        this.model.start_reading(&partition);
                        this.command(Command::Backup { partition, path });
                    }
                    Ok(Err(e)) => {
                        this.model.note = Some(Note::Failed(format!("the file chooser: {e:#}")));
                    }
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Flasher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(FLOOR))
            .text_color(rgb(TEXT))
            .font_family(SANS)
            .font_weight(FontWeight::LIGHT)
            .text_size(px(15.))
            .child(self.header())
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .id("main")
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_y_scroll()
                            .p(px(24.))
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .child(self.phone())
                            .when(
                                !self.model.partitions.is_empty()
                                    || self.model.status == Status::StartingAgent,
                                |d| d.child(self.partitions(cx)),
                            )
                            .child(self.plan()),
                    ),
            )
            .children(self.note())
    }
}

impl Flasher {
    fn header(&self) -> Div {
        let (dot, status): (u32, SharedString) = match self.model.status {
            Status::Waiting => (HINT, "Waiting for a phone".into()),
            Status::Connected(mode) => (ACCENT, format!("Connected to the {}", mode.name()).into()),
            Status::StartingAgent => (ACCENT, "Starting the download agent".into()),
            Status::Ready => (ACCENT, "Ready".into()),
            Status::Reading => (ACCENT, "Reading".into()),
            Status::Ended => (SECONDARY, "Disconnect the phone".into()),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(24.))
            .py(px(16.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(div().text_size(px(24.)).child("Marathon Flasher"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(rgb(SECONDARY))
                    .child(div().size(px(8.)).rounded(px(999.)).bg(rgb(dot)))
                    .child(status),
            )
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let devices = self.manifests.iter().enumerate().map(|(i, m)| {
            let on = i == self.selected;
            let protocol = match m.install.protocol {
                Protocol::MtkDa => "MediaTek download mode",
                Protocol::Fastboot => "fastboot",
            };
            div()
                .id(("device", i))
                .px(px(12.))
                .py(px(8.))
                .border_l_2()
                .border_color(rgb(if on { ACCENT } else { SURFACE }))
                .when(on, |d| d.bg(rgb(ELEVATED)))
                .hover(|s| s.bg(rgb(ELEVATED)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    cx.notify();
                }))
                .child(
                    div()
                        .text_color(rgb(if on { ACCENT } else { TEXT }))
                        .child(m.name.clone()),
                )
                .child(small(format!("{} · {protocol}", m.soc)))
        });
        let agent = self.agent.as_ref().map_or_else(
            || small("None chosen. Without one the phone is only identified; its partitions need the agent, such as mtkclient's MTK_DA_V6.bin."),
            |p| {
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .child(p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())),
                    )
                    .child(small(p.parent().map_or_else(String::new, |d| d.display().to_string())))
            },
        );
        div()
            .w(px(280.))
            .flex_shrink_0()
            .bg(rgb(SURFACE))
            .border_r_1()
            .border_color(rgb(LINE))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(section("Device"))
                    .children(devices),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section("Download agent"))
                    .child(agent)
                    .child(
                        button("choose-agent", "Choose file", true)
                            .on_click(cx.listener(|_, _, _, cx| Self::choose_agent(cx))),
                    ),
            )
    }

    fn phone(&self) -> Div {
        let Some(id) = &self.model.identity else {
            let manifest = &self.manifests[self.selected];
            let how: AnyElement = if manifest.install.protocol == Protocol::MtkDa {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_color(rgb(SECONDARY))
                    .child("1. Connect the phone over USB and leave the cable in.")
                    .child("2. Hold both volume keys, and keep holding them.")
                    .child("3. Also hold power until the phone restarts, then let go of power.")
                    .child("4. Keep holding the volume keys until it connects here.")
                    .into_any_element()
            } else {
                div()
                    .text_color(rgb(SECONDARY))
                    .child(format!(
                        "The {} installs over fastboot, which this flasher does not speak yet. Its plan is below.",
                        manifest.name
                    ))
                    .into_any_element()
            };
            let title = match self.model.status {
                Status::Connected(mode) => format!("Talking to the {}", mode.name()),
                _ => "Waiting for a phone in download mode".into(),
            };
            return card()
                .child(div().text_size(px(20.)).child(title))
                .child(how);
        };
        card()
            .child(div().text_size(px(20.)).child("Phone"))
            .child(identity(id, &self.manifests))
    }

    fn partitions(&self, cx: &mut Context<Self>) -> Div {
        let can = self.model.can_back_up();
        let reading = self.model.reading.as_ref().map(|r| r.0.clone());
        let rows = self.model.partitions.iter().enumerate().map(|(i, p)| {
            let p = p.clone();
            let action = if reading.as_deref() == Some(p.name.as_str()) {
                div()
                    .text_color(rgb(ACCENT))
                    .child("Reading")
                    .into_any_element()
            } else {
                button(("back-up", i), "Back up", can)
                    .when(can, |b| {
                        b.on_click(cx.listener(move |_, _, _, cx| Self::back_up(p.clone(), cx)))
                    })
                    .into_any_element()
            };
            let p = &self.model.partitions[i];
            row()
                .child(div().flex_1().child(p.name.clone()))
                .child(mono(format!("{:#x}", p.offset)).w(px(140.)))
                .child(div().w(px(100.)).child(human_size(p.size)))
                .child(div().w(px(90.)).flex().justify_end().child(action))
        });
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(20.))
                    .child(if self.model.partitions.is_empty() {
                        "Reading the partition table".to_owned()
                    } else {
                        format!("Partitions ({})", self.model.partitions.len())
                    }),
            )
            .when(self.model.status == Status::Ready, |d| {
                d.child(
                    button("restart", "Restart the phone", true)
                        .on_click(cx.listener(|this, _, _, _| this.command(Command::Restart))),
                )
            });
        card()
            .child(head)
            .children(self.progress())
            .when(!self.model.partitions.is_empty(), |d| {
                d.child(
                    row()
                        .text_color(rgb(SECONDARY))
                        .text_size(px(13.))
                        .child(div().flex_1().child("Name"))
                        .child(div().w(px(140.)).child("Offset"))
                        .child(div().w(px(100.)).child("Size"))
                        .child(div().w(px(90.))),
                )
                .children(rows)
            })
    }

    fn progress(&self) -> Option<Div> {
        let (name, done, total) = self.model.reading.as_ref()?;
        let fraction = self.model.fraction()?;
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(small(format!(
                    "Backing up {name}: {} of {}",
                    human_size(*done),
                    human_size(*total)
                )))
                .child(
                    div()
                        .h(px(4.))
                        .w_full()
                        .bg(rgb(LINE))
                        .child(div().h_full().w(relative(fraction)).bg(rgb(ACCENT))),
                ),
        )
    }

    fn plan(&self) -> Div {
        let m = &self.manifests[self.selected];
        let i = &m.install;
        let how = match i.protocol {
            Protocol::MtkDa => format!(
                "MediaTek download mode, chip {:#06x}",
                i.hwcode.unwrap_or_default()
            ),
            Protocol::Fastboot => {
                format!("fastboot, product {}", i.product.as_deref().unwrap_or("?"))
            }
        };
        let mut steps = Vec::new();
        for (n, writes) in i.sessions().iter().enumerate() {
            if n > 0 {
                steps.push(small(format!(
                    "Restart the phone into the same mode, {} s off",
                    i.session_gap_secs
                )));
            }
            steps.push(
                div()
                    .pt(px(8.))
                    .text_color(rgb(SECONDARY))
                    .child(format!("Session {}", n + 1)),
            );
            for w in *writes {
                steps.push(
                    row()
                        .gap(px(16.))
                        .child(div().w(px(144.)).child(format!("Write {}", w.partition)))
                        .child(mono(w.file.clone()).text_color(rgb(SECONDARY)))
                        .when(w.splice.is_some(), |r| {
                            r.child(small("spliced into the phone's own lk"))
                        }),
                );
            }
        }
        if let Some(slot) = &i.set_active {
            steps.push(div().pt(px(8.)).child(format!("Make slot {slot} active")));
        }
        card()
            .child(
                div()
                    .text_size(px(20.))
                    .child(format!("Install plan: {}", m.name)),
            )
            .child(small(how))
            .when(!i.backup.is_empty(), |d| {
                d.child(
                    div()
                        .pt(px(8.))
                        .text_color(rgb(SECONDARY))
                        .child("Back up first"),
                )
                .child(div().child(i.backup.join(", ")))
            })
            .children(steps)
            .child(
                div()
                    .pt(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(button("flash", "Flash", false))
                    .child(small("Not yet available: writes come with device testing.")),
            )
    }

    fn note(&self) -> Option<Div> {
        let (colour, text) = match self.model.note.as_ref()? {
            Note::Saved { path, bytes } => (
                SECONDARY,
                format!("Saved {} to {}.", human_size(*bytes), path.display()),
            ),
            Note::Restarted => (SECONDARY, "The phone restarts.".to_owned()),
            Note::NeedsAgent => (
                SECONDARY,
                "Identified. Choose a download agent file, then reconnect the phone to read its partitions."
                    .to_owned(),
            ),
            Note::Failed(e) => (ERROR, e.clone()),
        };
        Some(
            div()
                .px(px(24.))
                .py(px(12.))
                .border_t_1()
                .border_color(rgb(LINE))
                .bg(rgb(SURFACE))
                .text_color(rgb(colour))
                .child(text),
        )
    }
}

fn identity(id: &Identity, manifests: &[Manifest]) -> Div {
    let t = id.target;
    let on = |b: bool| if b { "on" } else { "off" };
    let name = chip(id.hwcode).map_or("unknown to this flasher", |c| c.description);
    let mut fields = vec![
        ("Chip", format!("{:#06x} ({name})", id.hwcode), false),
        (
            "Answering",
            (if id.is_brom { "boot ROM" } else { "preloader" }).to_owned(),
            false,
        ),
        (
            "Versions",
            format!(
                "hw sub {:#06x}, hw {:#06x}, sw {:#06x}, bl {:#04x}, brom {:#04x}",
                id.hw_sub_code, id.hwver, id.swver, id.blver, id.bromver
            ),
            false,
        ),
        (
            "Security",
            format!(
                "secure boot {}, SLA {}, DAA {}",
                on(t.sbc()),
                on(t.sla()),
                on(t.daa())
            ),
            false,
        ),
        (
            "ME ID",
            id.meid.as_deref().map_or_else(|| "not given".into(), hex),
            true,
        ),
        (
            "SoC ID",
            id.socid.as_deref().map_or_else(|| "not given".into(), hex),
            true,
        ),
    ];
    if let Some(i) = manifest_for(manifests, id.hwcode) {
        fields.push(("Installs as", manifests[i].name.clone(), false));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(fields.into_iter().map(|(k, v, is_mono)| {
            div()
                .flex()
                .child(
                    div()
                        .w(px(120.))
                        .flex_shrink_0()
                        .text_color(rgb(SECONDARY))
                        .child(k),
                )
                .child(if is_mono { mono(v) } else { div().child(v) })
        }))
}

fn card() -> Div {
    div()
        .bg(rgb(SURFACE))
        .rounded(px(4.))
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(8.))
}

fn row() -> Div {
    div()
        .flex()
        .items_center()
        .py(px(4.))
        .border_b_1()
        .border_color(rgb(ELEVATED))
}

fn section(text: &'static str) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(SECONDARY))
        .pb(px(4.))
        .child(text)
}

fn small(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(SECONDARY))
        .child(text.into())
}

fn mono(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(MONO)
        .text_size(px(13.))
        .child(text.into())
}

fn button(id: impl Into<gpui::ElementId>, label: &'static str, enabled: bool) -> Stateful<Div> {
    let b = div()
        .id(id)
        .px(px(12.))
        .py(px(4.))
        .rounded(px(4.))
        .bg(rgb(ELEVATED))
        .child(label);
    if enabled {
        b.text_color(rgb(ACCENT))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(LINE)))
    } else {
        b.text_color(rgb(HINT))
    }
}
