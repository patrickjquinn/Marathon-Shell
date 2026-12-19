// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The window: docs/design/flash's five steps and its agent screen. What
//! the core cannot do yet keeps its place on screen, disabled and labelled.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_channel::Sender;
use gpui::{
    div, prelude::*, px, relative, rgb, Animation, AnimationExt as _, AnyElement, Context, Div,
    FontWeight, HighlightStyle, PathPromptOptions, SharedString, StyledText, Task, Window,
};
use marathon_flash::device::{Manifest, Protocol};
use marathon_flash::mtk::brom::chip;
use marathon_flash::release;
use marathon_flash::usb::{hex, FirstStart};

use crate::phones::{self, Phone, PHONES};
use crate::state::{Kind, Model, Note, Status, Transfer};
use crate::ui::{
    self, ascent, ease_out, icon, link, mono, mono_ascent, phone_drawing, pill, primary, rail_item,
    secondary, spaced, text, title, Icon, Mark, Pill, ACCENT, AMBER, AMBER_FLOOR, AMBER_TEXT,
    ELEVATED, ERROR, FLOOR, HINT, RING, SANS, SECONDARY, SURFACE, TEXT,
};
use crate::worker::{self, Command, Event, Job, Written};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Screen {
    Choose,
    Ready,
    Download,
    Install,
    FirstStart,
    Agent,
}

const STEPS: [(Screen, &str); 5] = [
    (Screen::Choose, "Choose your phone"),
    (Screen::Ready, "Get it ready"),
    (Screen::Download, "Download and check"),
    (Screen::Install, "Install"),
    (Screen::FirstStart, "First start"),
];

const RAIL: f32 = 304.;

pub struct MarathonFlash {
    manifests: Vec<Manifest>,
    selected: usize,
    screen: Screen,
    /// Where the agent screen goes back to.
    before_agent: Screen,
    agent: Option<PathBuf>,
    model: Model,
    commands: Sender<Command>,
    _events: Task<()>,
    /// The release download, while one runs.
    fetching: Option<Task<()>>,
    /// Set to pause the download.
    stop: Arc<AtomicBool>,
    /// What waits for the user to allow erasing the phone.
    confirm: Option<Kind>,
    /// `ModemManager` is running, and would take the phone's USB port.
    modem_manager: bool,
}

impl MarathonFlash {
    pub fn new(manifests: Vec<Manifest>, agent: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let (commands, events) = worker::spawn(agent.clone());
        let events = cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |this, cx| this.apply(event, cx)).is_err() {
                    break;
                }
            }
        });
        Self {
            manifests,
            selected: 0,
            screen: Screen::Choose,
            before_agent: Screen::Choose,
            agent,
            model: Model::default(),
            commands,
            _events: events,
            fetching: None,
            stop: Arc::new(AtomicBool::new(false)),
            confirm: None,
            modem_manager: std::process::Command::new("systemctl")
                .args(["is-active", "--quiet", "ModemManager"])
                .status()
                .is_ok_and(|s| s.success()),
        }
    }

    /// Downloads and checks the phone's release, unless that is done or
    /// under way.
    fn fetch(&mut self, cx: &mut Context<Self>) {
        if self.fetching.is_some() || self.model.prepared.is_some() || self.manifest().is_none() {
            return;
        }
        let url =
            std::env::var("MARATHON_FLASH_RELEASES").unwrap_or_else(|_| release::RELEASES.into());
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .map_or_else(
                || std::env::home_dir().unwrap_or_default().join(".cache"),
                PathBuf::from,
            )
            .join("marathon-flash");
        self.stop.store(false, Ordering::Relaxed);
        self.model.download_failed = None;
        let events = worker::download(url, self.phone().id.into(), cache, Arc::clone(&self.stop));
        self.fetching = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |this, cx| this.apply(event, cx)).is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.fetching = None;
                cx.notify();
            })
            .ok();
        }));
    }

    fn pause(&mut self, cx: &mut Context<Self>) {
        self.stop.store(true, Ordering::Relaxed);
        cx.notify();
    }

    /// Starts what the user allowed.
    fn allow(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.confirm.take() else {
            return;
        };
        let device = self.phone().id.to_owned();
        let job = match (kind, &self.model.prepared) {
            (Kind::Install, Some(p)) => Job::Install {
                device,
                prepared: Arc::clone(p),
                anyway: self.stock_missing(),
            },
            (Kind::Install, None) => return,
            (Kind::Restore, _) => Job::Restore { device },
        };
        self.command(Command::Start {
            job,
            root: Self::backups_root(),
            tag: self.phone().tag.into(),
        });
        self.model.start_job(kind);
        self.go(Screen::Install, cx);
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match &event {
            Event::Identified(id) if self.screen <= Screen::Ready => {
                if let Some(i) = phones::by_hwcode(&self.manifests, id.hwcode) {
                    self.selected = i;
                }
            }
            Event::Partitions(_) if self.screen == Screen::Ready => {
                self.screen = Screen::Download;
                self.fetch(cx);
            }
            Event::Finished if self.model.job == Some(Kind::Install) => {
                self.screen = Screen::FirstStart;
            }
            _ => {}
        }
        self.model.apply(event);
        cx.notify();
    }

    fn command(&self, command: Command) {
        // The worker stops only once the window has gone.
        self.commands.send_blocking(command).ok();
    }

    fn phone(&self) -> &'static Phone {
        &PHONES[self.selected]
    }

    fn manifest(&self) -> Option<&Manifest> {
        phones::manifest(&self.manifests, self.phone())
    }

    /// The phone on USB, once identified, if it is one of ours.
    fn connected_phone(&self) -> Option<usize> {
        let id = self.model.identity.as_ref()?;
        phones::by_hwcode(&self.manifests, id.hwcode)
    }

    fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen == Screen::Agent && self.screen != Screen::Agent {
            self.before_agent = self.screen;
        }
        self.screen = screen;
        if screen == Screen::Download {
            self.fetch(cx);
        }
        cx.notify();
    }

    fn backups_root() -> PathBuf {
        std::env::home_dir()
            .unwrap_or_default()
            .join("Marathon/backups")
    }

    fn back_up(&mut self, cx: &mut Context<Self>) {
        let Some(names) = self.manifest().map(|m| m.install.backup.clone()) else {
            return;
        };
        let root = Self::backups_root();
        self.command(Command::Backup {
            names,
            root: root.clone(),
            tag: self.phone().tag.into(),
        });
        self.model.start_backup(root);
        cx.notify();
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
}

impl Render for MarathonFlash {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.screen {
            Screen::FirstStart => self.first_start(cx).into_any_element(),
            Screen::Agent => self.agent_mode(cx).into_any_element(),
            screen => {
                let width = f32::from(window.viewport_size().width);
                let main = match screen {
                    Screen::Choose => self.choose(width, cx),
                    Screen::Ready => self.get_ready(cx),
                    Screen::Download => self.download(cx),
                    _ => self.install(cx),
                };
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(self.rail(cx))
                    .child(
                        main.id("main")
                            .flex_1()
                            .min_w(px(0.))
                            .relative()
                            .overflow_y_scroll()
                            .pt(px(32.))
                            .px(px(40.))
                            .pb(px(40.))
                            .flex()
                            .flex_col()
                            .with_animation(
                                ("enter", screen as usize),
                                Animation::new(Duration::from_millis(350)),
                                |d, t| {
                                    let t = ease_out(t);
                                    d.opacity(t).top(px(8. * (1. - t)))
                                },
                            ),
                    )
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(FLOOR))
            .text_color(rgb(TEXT))
            .font_family(SANS)
            .font_weight(FontWeight::LIGHT)
            .line_height(relative(ui::LINE_HEIGHT))
            .text_size(px(15.))
            .child(ui::header(pill(self.pill())))
            .child(body)
    }
}

impl MarathonFlash {
    fn pill(&self) -> Pill {
        let plain = |dot: u32, label: SharedString| Pill {
            dot,
            pulse: false,
            label,
            detail: None,
            floor: SURFACE,
            colour: TEXT,
        };
        if self.screen == Screen::Agent {
            return Pill {
                detail: Some("MCP".into()),
                ..plain(HINT, "No agent connected".into())
            };
        }
        let name = self.connected_phone().map_or("A phone", |i| PHONES[i].name);
        let writing = self.model.writing.as_ref().is_some_and(|w| !w.finished());
        if let (Screen::FirstStart, Some(release)) = (self.screen, &self.model.started) {
            return plain(
                ACCENT,
                format!("{} started Marathon {release}", self.phone().short).into(),
            );
        }
        match self.model.status {
            _ if writing => Pill {
                floor: AMBER_FLOOR,
                colour: AMBER_TEXT,
                ..plain(AMBER, "Writing · keep the cable in".into())
            },
            Status::Reading => Pill {
                floor: AMBER_FLOOR,
                colour: AMBER_TEXT,
                ..plain(AMBER, "Backing up · keep the cable in".into())
            },
            Status::Writing => Pill {
                floor: AMBER_FLOOR,
                colour: AMBER_TEXT,
                ..plain(AMBER, "Checking · keep the cable in".into())
            },
            Status::Ended | Status::Waiting if self.model.job.is_some() && !self.model.finished => {
                plain(AMBER, "Put the phone in download mode again".into())
            }
            Status::Connected(_) | Status::StartingAgent | Status::Ready
                if self.screen == Screen::Choose =>
            {
                Pill {
                    pulse: true,
                    detail: Some("USB · download mode".into()),
                    ..plain(ACCENT, format!("{name} connected").into())
                }
            }
            Status::Connected(_) | Status::StartingAgent | Status::Ready => {
                plain(ACCENT, format!("{name} · download mode").into())
            }
            Status::Ended if self.model.note == Some(Note::Restarted) => {
                plain(SECONDARY, "The phone is restarting".into())
            }
            Status::Ended => plain(AMBER, "Unplug the phone and plug it in again".into()),
            Status::Waiting
                if self.screen == Screen::Ready
                    && self
                        .manifest()
                        .is_some_and(|m| m.install.protocol == Protocol::MtkDa) =>
            {
                plain(AMBER, "Waiting for download mode".into())
            }
            Status::Waiting => plain(HINT, "No phone connected".into()),
        }
    }

    fn rail(&self, cx: &mut Context<Self>) -> Div {
        let installs = self.manifest().is_some();
        let items = STEPS.iter().enumerate().map(|(i, &(screen, label))| {
            let checked = self.model.download.as_ref().filter(|d| d.finished());
            let done: Option<SharedString> = match screen {
                Screen::Choose if self.screen > Screen::Choose => Some(self.phone().name.into()),
                Screen::Ready if self.screen > Screen::Ready && self.model.identity.is_some() => {
                    Some("Ready".into())
                }
                Screen::Download if self.screen > Screen::Download => {
                    checked.map(|d| format!("{}, checked", d.release).into())
                }
                _ => None,
            };
            let (mark, label): (Mark, SharedString) = if let Some(done) = done {
                (Mark::Done, done)
            } else if screen == self.screen {
                (Mark::Active, label.into())
            } else {
                (Mark::Pending, label.into())
            };
            rail_item(i, i + 1, label, mark).when(installs || i == 0, |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go(screen, cx)))
            })
        });
        div()
            .w(px(RAIL))
            .flex_shrink_0()
            .p(px(32.))
            .pb(px(40.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(items)
            .child(
                div().mt_auto().child(
                    link("agent-mode", 15., HINT, "Agent mode (MCP)")
                        .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Agent, cx))),
                ),
            )
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn choose(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let inner = width - RAIL - 80.;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a small column count"
        )]
        let cols = ((inner + 16.) / 216.).floor().max(1.) as u16;
        let connected = self.connected_phone();
        let cards = PHONES.iter().enumerate().map(|(i, p)| {
            let on = i == self.selected;
            let installs = phones::manifest(&self.manifests, p).is_some();
            let (status, colour) = if connected == Some(i) {
                let state = match self.model.status {
                    Status::Ready | Status::Reading | Status::Writing => "ready",
                    Status::Connected(mode) => mode.name(),
                    _ => "starting",
                };
                (format!("Connected · {state}"), ACCENT)
            } else if installs {
                (format!("Supported · {}", p.how), SECONDARY)
            } else {
                ("Not yet supported".to_owned(), SECONDARY)
            };
            let delay = 50 * i as u64;
            div()
                .id(("phone", i))
                .relative()
                .bg(rgb(if on { ELEVATED } else { SURFACE }))
                .border_1()
                .border_color(rgb(if on { ACCENT } else { ui::CARD_LINE }))
                .when(!on, |d| d.hover(|s| s.border_color(rgb(RING))))
                .rounded(px(6.))
                .p(px(20.))
                .flex()
                .flex_col()
                .gap(px(14.))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.selected = i;
                    cx.notify();
                }))
                .child(phone_drawing(p.drawing, 1., on))
                .child(text(20., TEXT, p.name))
                .child(text(14., colour, status))
                .with_animation(
                    ("rise", i),
                    Animation::new(Duration::from_millis(500 + delay)),
                    move |d, t| {
                        #[allow(clippy::cast_precision_loss, reason = "milliseconds")]
                        let (total, delay) = ((500 + delay) as f32, delay as f32);
                        let t = ease_out(((t * total - delay) / 500.).clamp(0., 1.));
                        d.opacity(t).top(px(12. * (1. - t)))
                    },
                )
        });
        let found = match (self.model.identity.as_ref(), connected) {
            (Some(_), Some(i)) => format!(
                "We found a {} on USB. Plug in a different phone and it shows up here on its own.",
                PHONES[i].name
            ),
            (Some(id), None) => format!(
                "The phone on USB has a chip Marathon Flash does not know ({:#06x}).",
                id.hwcode
            ),
            (None, _) if self.model.connected() => "A phone is on USB; looking at it now.".into(),
            (None, _) => {
                "A Zinwa Q25 in download mode shows up here on its own. Choose any other phone below."
                    .into()
            }
        };
        let p = self.phone();
        let installs = self.manifest().is_some();
        let (warning, warning_colour) = match &self.model.note {
            Some(Note::Failed(e)) => (e.clone(), ERROR),
            _ if installs => (
                "Installing erases everything on the phone. The next steps say exactly what to back up."
                    .into(),
                SECONDARY,
            ),
            _ => (
                format!("Marathon Flash cannot install the {} yet.", p.name),
                SECONDARY,
            ),
        };
        div()
            .gap(px(24.))
            .child(title("Which phone are you installing on?", found, 640.))
            .child(div().grid().grid_cols(cols).gap(px(16.)).children(cards))
            .child(
                footer()
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(rgb(ELEVATED))
                    .child(text(15., warning_colour, warning).flex_1())
                    .child(
                        primary(
                            "continue",
                            format!("Continue with the {}", p.short),
                            installs,
                        )
                        .when(installs, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.go(Screen::Ready, cx)))
                        }),
                    ),
            )
    }

    fn get_ready(&self, cx: &mut Context<Self>) -> Div {
        let p = self.phone();
        let mtk = self
            .manifest()
            .is_some_and(|m| m.install.protocol == Protocol::MtkDa);
        let back = link("back", 17., SECONDARY, "Back")
            .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Choose, cx)));
        if !mtk {
            return div()
                .gap(px(28.))
                .child(title(
                    format!("Get the {} ready", p.short),
                    format!(
                        "The {} installs over fastboot, which Marathon Flash cannot speak yet. Step 4 shows what the install will write.",
                        p.name
                    ),
                    640.,
                ))
                .child(
                    div()
                        .flex()
                        .gap(px(40.))
                        .items_center()
                        .child(figure(phone_drawing(p.drawing, 3., false)))
                        .child(div().flex_1().min_w(px(0.)).child(numbered(
                            "01",
                            text(
                                19.,
                                TEXT,
                                "Nothing to do yet. Fastboot support is not yet available in Marathon Flash.",
                            ),
                        ))),
                )
                .child(checks(vec![check(
                    Icon::Next,
                    "Talking fastboot to the phone".into(),
                    text(14., SECONDARY, "not yet available"),
                )]))
                .child(
                    footer().child(back).child(
                        link("to-plan", 15., SECONDARY, "See the install plan")
                            .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Install, cx))),
                    ),
                );
        }
        let side = if self.model.identity.is_some() {
            self.details(cx)
        } else {
            self.steps(cx)
        };
        div()
            .gap(px(28.))
            .child(title(
                format!("Put the {} in download mode", p.short),
                "You don't need to unlock anything. Marathon Flash saves the phone's own startup files to this computer first, so you can go back to Android later.",
                640.,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(40.))
                    .items_center()
                    .child(figure(ui::download_mode_drawing()))
                    .child(side.flex_1().min_w(px(0.))),
            )
            .child(self.checks())
            .child(footer().child(back).child(
                if self.model.status == Status::Ready && !self.model.partitions.is_empty() {
                    primary("continue", "Continue", true)
                        .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Download, cx)))
                        .into_any_element()
                } else {
                    text(15., SECONDARY, "Continues by itself when the phone appears")
                        .into_any_element()
                },
            ))
    }

    fn steps(&self, cx: &mut Context<Self>) -> Div {
        let (said, action) = match &self.agent {
            Some(path) => (format!("Download agent: {}.", file_name(path)), "Change"),
            None => (
                "Choose the download agent file, mtkclient's MTK_DA_V6.bin.".to_owned(),
                "Choose file",
            ),
        };
        let agent = ui::baseline([
            (ascent(19.), text(19., TEXT, said).into_any_element()),
            (
                ascent(17.),
                link("choose-agent", 17., ACCENT, action)
                    .on_click(cx.listener(|_, _, _, cx| Self::choose_agent(cx)))
                    .into_any_element(),
            ),
        ])
        .flex_wrap()
        .gap(px(8.));
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(numbered("01", agent))
            .child(numbered(
                "02",
                text(19., TEXT, "Plug the phone into this computer and leave the cable in."),
            ))
            .child(numbered(
                "03",
                bold(
                    "Hold both volume keys, then also hold power until the phone restarts. Let go of power only.",
                    &["both volume keys", "power"],
                ),
            ))
            .child(numbered(
                "04",
                text(
                    19.,
                    TEXT,
                    "Keep holding the volume keys until the phone shows up here. The screen stays dark; that's expected.",
                ),
            ))
    }

    /// What the phone said about itself, where the steps were.
    #[allow(clippy::too_many_lines, reason = "one panel's layout")]
    fn details(&self, cx: &mut Context<Self>) -> Div {
        let Some(id) = &self.model.identity else {
            return div();
        };
        let t = id.target;
        let on = |b: bool| if b { "on" } else { "off" };
        let chip_name = chip(id.hwcode).map_or("unknown to Marathon Flash", |c| c.description);
        let row = |k: &'static str, (a, v): (f32, AnyElement)| {
            ui::baseline([
                (
                    ascent(15.),
                    text(15., SECONDARY, k)
                        .w(px(96.))
                        .flex_shrink_0()
                        .into_any_element(),
                ),
                (a, div().min_w(px(0.)).child(v).into_any_element()),
            ])
            .gap(px(16.))
        };
        let plain = |s: String| (ascent(17.), text(17., TEXT, s).into_any_element());
        let code = |s: String| mono(13., TEXT, s).into_any_element();
        let partitions = match self.model.status {
            Status::StartingAgent => "Reading the partition table…".to_owned(),
            _ if !self.model.partitions.is_empty() => {
                format!("{} in the partition table", self.model.partitions.len())
            }
            _ if self.agent.is_none() => "Need the download agent to read them".into(),
            _ => "Not read".into(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(row(
                "Chip",
                plain(format!("{chip_name} · {:#06x}", id.hwcode)),
            ))
            .child(row(
                "Answering",
                plain((if id.is_brom { "boot ROM" } else { "preloader" }).into()),
            ))
            .child(row(
                "Security",
                plain(format!(
                    "secure boot {}, SLA {}, DAA {}",
                    on(t.sbc()),
                    on(t.sla()),
                    on(t.daa())
                )),
            ))
            .child(row(
                "ME ID",
                (
                    mono_ascent(13.),
                    code(id.meid.as_deref().map_or_else(|| "not given".into(), hex)),
                ),
            ))
            .child(row(
                "SoC ID",
                // Two even lines, not a ragged wrap.
                (
                    mono_ascent(13.),
                    div()
                        .flex()
                        .flex_col()
                        .children(
                            id.socid
                                .as_deref()
                                .map_or_else(
                                    || vec!["not given".into()],
                                    |b| b.chunks(16).map(hex).collect(),
                                )
                                .into_iter()
                                .map(code),
                        )
                        .into_any_element(),
                ),
            ))
            .child(row("Partitions", plain(partitions)))
            .child(
                div()
                    .mt(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .when(self.agent.is_none(), |d| {
                        d.child(
                            link(
                                "choose-agent",
                                17.,
                                ACCENT,
                                "Choose the download agent file",
                            )
                            .on_click(cx.listener(|_, _, _, cx| Self::choose_agent(cx))),
                        )
                    })
                    .when(self.model.status == Status::Ready, |d| {
                        d.child(
                            link("restart", 17., ACCENT, "Restart the phone").on_click(
                                cx.listener(|this, _, _, _| this.command(Command::Restart)),
                            ),
                        )
                    }),
            )
    }

    fn checks(&self) -> Div {
        let found = self.model.identity.is_some();
        let p = self.phone();
        let phone = match (&self.model.status, &self.model.note) {
            (Status::Waiting, _) => check(
                Icon::Busy,
                "Looking for the phone in download mode…".into(),
                mono(14., SECONDARY, "0e8d:0003 · 0e8d:2000"),
            ),
            (Status::Connected(mode), _) => check(
                Icon::Busy,
                "Talking to the phone…".into(),
                mono(14., SECONDARY, mode.name()),
            ),
            (Status::StartingAgent, _) => check(
                Icon::Busy,
                "Starting the download agent…".into(),
                mono(14., SECONDARY, "MTK_DA"),
            ),
            (Status::Ready | Status::Reading | Status::Writing, _) => check(
                Icon::Done,
                format!("Found the {} in download mode", p.short).into(),
                text(14., SECONDARY, "ready"),
            ),
            (Status::Ended, Some(Note::Failed(e))) => check(
                Icon::Failed,
                e.clone().into(),
                text(14., SECONDARY, "unplug to try again"),
            ),
            (Status::Ended, Some(Note::Restarted)) => check(
                Icon::Done,
                "The phone is restarting".into(),
                text(14., SECONDARY, "unplug it"),
            ),
            (Status::Ended, _) => check(
                Icon::Done,
                "Found the phone. Choose the download agent, then plug it in again".into(),
                text(14., SECONDARY, "unplug it"),
            ),
        };
        checks(vec![
            check(
                if found { Icon::Done } else { Icon::Next },
                "This computer may talk to the phone over USB".into(),
                text(
                    14.,
                    SECONDARY,
                    if found {
                        "set up"
                    } else {
                        "checked when the phone appears"
                    },
                ),
            ),
            if self.modem_manager {
                check(
                    Icon::Failed,
                    "ModemManager is running and takes the phone's USB port".into(),
                    mono(14., SECONDARY, "sudo systemctl stop ModemManager"),
                )
            } else {
                check(
                    Icon::Done,
                    "ModemManager is not running".into(),
                    text(14., SECONDARY, "set up"),
                )
            },
            phone,
        ])
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn download(&self, cx: &mut Context<Self>) -> Div {
        let d = self.model.download.as_ref();
        let prepared = self.model.prepared.is_some();
        let running = self.fetching.is_some();
        let checked = |f: &str| self.model.checked.iter().any(|(c, _)| c == f);
        let mut rows = vec![match d {
            Some(_) if checked("SHA256SUMS") => file_row(
                Icon::Done,
                text(17., TEXT, "Release list"),
                text(14., ACCENT, "Signature good · Marathon OS updates"),
            ),
            _ if self.model.unsigned => file_row(
                Icon::Failed,
                text(17., TEXT, "Release list"),
                text(14., ERROR, "Signature missing or bad · not installing"),
            ),
            _ if running => file_row(
                Icon::Live,
                text(17., TEXT, "Release list"),
                text(14., SECONDARY, "asking Marathon OS updates"),
            ),
            _ => file_row(
                Icon::Next,
                text(17., SECONDARY, "Release list"),
                text(14., SECONDARY, "Marathon OS updates"),
            ),
        }];
        for w in self.writes() {
            let file = self
                .model
                .prepared
                .as_ref()
                .and_then(|p| p.0.get(&w.file))
                .map_or_else(|| w.file.clone(), file_name);
            rows.push(match d {
                _ if checked(&w.file) && (prepared || !w.is_system()) => file_row(
                    Icon::Done,
                    text(17., TEXT, w.download_label()),
                    mono(
                        14.,
                        SECONDARY,
                        format!("{} · sha256 ok", self.file_size(&w.file)),
                    ),
                ),
                _ if checked(&w.file) && self.model.download_failed.is_some() => file_row(
                    Icon::Failed,
                    text(17., TEXT, w.download_label()),
                    text(14., ERROR, "the image does not read through"),
                ),
                _ if checked(&w.file) => file_row(
                    Icon::Live,
                    text(17., TEXT, w.download_label()),
                    text(14., SECONDARY, "reading the image through once"),
                ),
                Some(d) if w.is_system() && running => file_row(
                    Icon::Live,
                    text(17., TEXT, w.download_label()),
                    mono(14., TEXT, format!("{} / {} GB", gb(d.done), gb(d.total))),
                ),
                _ => file_row(
                    Icon::Next,
                    text(17., SECONDARY, w.download_label()),
                    mono(14., SECONDARY, file),
                ),
            });
        }
        rows.push(self.backup_row(cx));
        let n = rows.len();
        let finished = d.is_some_and(Transfer::finished);
        let (heading, release, amount) = match d {
            Some(d) => (
                if prepared {
                    "Marathon is downloaded"
                } else {
                    "Downloading Marathon"
                },
                mono(48., TEXT, d.release.clone()),
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.))
                    .child(
                        ui::baseline([
                            (
                                ascent(32.),
                                text(32., TEXT, gb(d.done))
                                    .font_weight(FontWeight::EXTRA_LIGHT)
                                    .into_any_element(),
                            ),
                            (
                                ascent(18.),
                                text(18., SECONDARY, format!("of {} GB", gb(d.total)))
                                    .into_any_element(),
                            ),
                        ])
                        .gap(px(5.)),
                    )
                    .children(
                        self.model
                            .download_meter
                            .and_then(|m| m.pace(d))
                            .filter(|_| !finished && running)
                            .map(|(rate, left)| {
                                text(
                                    15.,
                                    SECONDARY,
                                    format!("{:.1} MB/s · {}", rate / 1e6, time_left(left)),
                                )
                            }),
                    ),
            ),
            None => (
                "Download Marathon",
                mono(48., RING, "--------"),
                div().flex().flex_col().items_end().gap(px(4.)).child(text(
                    15.,
                    SECONDARY,
                    if running {
                        "Looking for the newest release"
                    } else {
                        "Starts when the phone is ready"
                    },
                )),
            ),
        };
        let left: AnyElement = match &self.model.download_failed {
            Some(e) => ui::baseline([
                (ascent(15.), text(15., ERROR, e.clone()).into_any_element()),
                (
                    ascent(15.),
                    link("retry", 15., ACCENT, "Try again")
                        .on_click(cx.listener(|this, _, _, cx| this.fetch(cx)))
                        .into_any_element(),
                ),
            ])
            .gap(px(12.))
            .flex_1()
            .into_any_element(),
            None if running && !finished => link("pause", 17., SECONDARY, "Pause")
                .on_click(cx.listener(|this, _, _, cx| this.pause(cx)))
                .into_any_element(),
            None if !prepared && d.is_some() => link("resume", 17., ACCENT, "Resume")
                .on_click(cx.listener(|this, _, _, cx| this.fetch(cx)))
                .into_any_element(),
            None if prepared => div().into_any_element(),
            None => text(17., HINT, "Pause").into_any_element(),
        };
        let right: AnyElement = if self.model.can_install() {
            primary("install", "Install Marathon", true)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.confirm = Some(Kind::Install);
                    cx.notify();
                }))
                .into_any_element()
        } else if prepared {
            text(15., SECONDARY, "Install continues once the phone is ready").into_any_element()
        } else {
            text(15., SECONDARY, "A cut connection resumes where it stopped").into_any_element()
        };
        div()
            .gap(px(28.))
            .child(title(
                heading,
                "Every file is checked against the release's checksums before anything touches your phone.",
                640.,
            ))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(24.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(text(14., SECONDARY, "Release"))
                            .child(release),
                    )
                    .child(amount),
            )
            .child(ui::progress(
                6.,
                d.map_or(0., Transfer::fraction),
                running && !finished,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .children(rows.into_iter().enumerate().map(|(i, r)| {
                        r.when(i + 1 < n, |r| r.border_b_1().border_color(rgb(ELEVATED)))
                    })),
            )
            .child(match self.confirm {
                Some(kind) => self.confirm_card(kind, cx).mt_auto(),
                None => footer().child(left).child(right),
            })
    }

    /// The size of the release file for PATTERN, once checked.
    fn file_size(&self, pattern: &str) -> String {
        self.model
            .checked
            .iter()
            .find(|(f, _)| f == pattern)
            .map_or_else(|| pattern.to_owned(), |(_, n)| size(*n))
    }

    /// Neither Android slot holds the modem software Marathon copies.
    fn stock_missing(&self) -> bool {
        self.model.stock.as_ref().is_some_and(|p| !p.is_empty())
    }

    /// Asks before anything erases the phone.
    fn confirm_card(&self, kind: Kind, cx: &mut Context<Self>) -> Div {
        let p = self.phone();
        let (heading, body, action) = match kind {
            Kind::Install if self.stock_missing() => (
                format!(
                    "Erase the {} and install Marathon {} anyway?",
                    p.short,
                    self.model
                        .prepared
                        .as_ref()
                        .map_or("", |r| r.0.version.as_str())
                ),
                format!(
                    "Neither Android slot holds the phone's modem software intact ({}), so Marathon will be without texts and VoLTE calls, or without the mobile network.",
                    self.model.stock.as_deref().unwrap_or_default().join("; ")
                ),
                "Erase and install anyway",
            ),
            Kind::Install => (
                format!(
                    "Erase the {} and install Marathon {}?",
                    p.short,
                    self.model
                        .prepared
                        .as_ref()
                        .map_or("", |r| r.0.version.as_str())
                ),
                "This erases everything on the phone: Android, its apps, photos and files. Android's bootloader is replaced by Marathon's. The phone's own startup files are saved to this computer first.".to_owned(),
                "Erase and install",
            ),
            Kind::Restore => (
                format!("Put Android back on the {}?", p.short),
                "This erases Marathon and everything in it, and writes the phone's own bootloader back from its backup. Android then sets itself up again, as after a factory reset.".to_owned(),
                "Erase and restore",
            ),
        };
        div()
            .border_1()
            .border_color(rgb(AMBER))
            .rounded(px(6.))
            .px(px(24.))
            .py(px(18.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .bg(rgb(SURFACE))
            .child(div().text_size(px(20.)).child(heading))
            .child(text(15., SECONDARY, body))
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .child(
                        primary("allow", action, true)
                            .px(px(22.))
                            .py(px(9.))
                            .on_click(cx.listener(|this, _, _, cx| this.allow(cx))),
                    )
                    .child(
                        secondary("deny", "Cancel", true)
                            .px(px(22.))
                            .py(px(9.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm = None;
                                cx.notify();
                            })),
                    ),
            )
    }

    fn backup_row(&self, cx: &mut Context<Self>) -> Div {
        let label = "Back up the phone's startup files";
        let names = self
            .manifest()
            .map_or_else(Vec::new, |m| m.install.backup.clone());
        if names.is_empty() {
            return file_row(
                Icon::Next,
                text(17., SECONDARY, label),
                text(14., SECONDARY, "none listed for this phone"),
            );
        }
        match &self.model.backup {
            Some(b) if b.finished() => file_row(
                Icon::Done,
                text(17., TEXT, "Phone's startup files backed up"),
                text(
                    14.,
                    ACCENT,
                    format!("done · {} · {}", size(b.total()), tilde(&b.dir)),
                ),
            ),
            Some(b) if self.model.status == Status::Reading => file_row(
                Icon::Live,
                text(
                    17.,
                    TEXT,
                    match b.current() {
                        _ if b.parts.is_empty() => "Starting the backup".to_owned(),
                        Some(p) => format!(
                            "Backing up {} ({} of {})",
                            p.name,
                            b.saved + 1,
                            b.parts.len()
                        ),
                        None => "Checking the backup".to_owned(),
                    },
                ),
                mono(
                    14.,
                    TEXT,
                    format!("{} / {}", size(b.bytes_done()), size(b.total())),
                ),
            ),
            _ if self.model.can_back_up() => file_row(
                Icon::Next,
                text(17., TEXT, label),
                ui::baseline([
                    (
                        ascent(14.),
                        text(
                            14.,
                            SECONDARY,
                            format!(
                                "{} partitions · to {}",
                                names.len(),
                                tilde(&Self::backups_root())
                            ),
                        )
                        .into_any_element(),
                    ),
                    (
                        ascent(15.),
                        link("back-up", 15., ACCENT, "Back up")
                            .on_click(cx.listener(|this, _, _, cx| this.back_up(cx)))
                            .into_any_element(),
                    ),
                ])
                .gap(px(12.)),
            ),
            _ => {
                let (right, colour) = match &self.model.note {
                    Some(Note::Failed(e)) if self.model.backup.is_some() => (e.clone(), ERROR),
                    _ if self.agent.is_none() => (
                        "next · needs the download agent from step 2".into(),
                        SECONDARY,
                    ),
                    _ => ("next · to ~/Marathon/backups".into(), SECONDARY),
                };
                file_row(
                    Icon::Next,
                    text(17., SECONDARY, label),
                    text(14., colour, right),
                )
            }
        }
    }

    /// The job's progress: bytes done and to do, over the manifest's writes.
    fn job_bytes(&self) -> (u64, u64) {
        let Some(m) = self.manifest() else {
            return (0, 0);
        };
        let restore = self.model.job == Some(Kind::Restore);
        let system = self.model.prepared.as_ref().map_or(0, |p| p.1.span().len);
        let names: Vec<&str> = if restore {
            std::iter::once("userdata")
                .chain(
                    m.install
                        .write
                        .iter()
                        .filter(|w| w.splice.is_some())
                        .map(|w| w.partition.as_str()),
                )
                .collect()
        } else {
            m.install
                .write
                .iter()
                .map(|w| w.partition.as_str())
                .collect()
        };
        let mut done = 0;
        let mut total = 0;
        for name in names {
            let whole = match self.model.state_of(name) {
                Some(Written::Writing { total, .. }) => total,
                _ if name == "userdata" && !restore => system,
                _ if name == "userdata" => 64 << 20,
                _ => 4 << 20,
            };
            total += whole;
            done += match self.model.state_of(name) {
                Some(Written::Writing { done, .. }) => done,
                Some(_) => whole,
                None => 0,
            };
        }
        (done, total)
    }

    /// What a group of partitions shows: its words, its colour and its bar.
    fn group_state(&self, names: &[String], waiting: String) -> (Div, f32) {
        let states: Vec<Option<Written>> = names.iter().map(|n| self.model.state_of(n)).collect();
        if states
            .iter()
            .all(|s| matches!(s, Some(Written::Verified | Written::Holds)))
        {
            return (text(16., ACCENT, "written · verified"), 1.);
        }
        let current = states.iter().find_map(|s| match s {
            Some(Written::Writing { done, total }) => Some((*done, *total)),
            _ => None,
        });
        let finished = states
            .iter()
            .filter(|s| matches!(s, Some(Written::Verified | Written::Holds)))
            .count();
        #[allow(clippy::cast_precision_loss, reason = "a bar's width")]
        let bar = |part: f32| (finished as f32 + part) / names.len().max(1) as f32;
        match current {
            Some((done, total)) => {
                #[allow(clippy::cast_precision_loss, reason = "a bar's width")]
                let part = done as f32 / total.max(1) as f32;
                let words = if total >= 1_000_000_000 {
                    format!("{} / {} GB", gb(done), gb(total))
                } else {
                    format!("{} / {}", size(done), size(total))
                };
                (mono(14., TEXT, words), bar(part))
            }
            None if finished > 0 => (
                text(16., TEXT, format!("{finished} of {} written", names.len())),
                bar(0.),
            ),
            None => (text(16., SECONDARY, waiting), 0.),
        }
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn install(&self, cx: &mut Context<Self>) -> Div {
        let p = self.phone();
        let Some(m) = self.manifest() else {
            return div();
        };
        let i = &m.install;
        let restore = self.model.job == Some(Kind::Restore);
        let active = self.model.job.is_some();
        let live = self.model.writing.is_some();
        let (done, total) = self.job_bytes();
        #[allow(clippy::cast_precision_loss, reason = "a percentage")]
        let fraction = if total == 0 {
            0.
        } else {
            done as f32 / total as f32
        };
        let mut rows = Vec::new();
        if !i.backup.is_empty() && !restore {
            let (right, colour, fill) = match &self.model.backup {
                Some(b) if b.finished() => (format!("done · {}", size(b.total())), ACCENT, 1.),
                Some(b) if self.model.status == Status::Reading || !b.parts.is_empty() => (
                    format!("{} / {}", size(b.bytes_done()), size(b.total())),
                    TEXT,
                    b.fraction(),
                ),
                _ => (
                    format!("first · {} partitions", i.backup.len()),
                    SECONDARY,
                    0.,
                ),
            };
            rows.push(plan_row(
                text(16., TEXT, "Phone's startup files backed up"),
                text(16., colour, right),
                ui::progress(4., fill, self.model.status == Status::Reading),
            ));
        }
        if i.check_stock && !restore {
            let (right, colour, fill) = match self.model.stock.as_deref() {
                Some([]) => ("found · Marathon keeps a copy", ACCENT, 1.),
                Some(_) => ("missing · installing anyway", AMBER_TEXT, 1.),
                None => ("after the backup", SECONDARY, 0.),
            };
            rows.push(plan_row(
                text(16., TEXT, "The phone's own modem software"),
                text(16., colour, right),
                ui::progress(4., fill, false),
            ));
        }
        let sessions = i.sessions().len();
        let groups = self.writes();
        if restore {
            let (right, fill) = self.group_state(&["userdata".into()], "first".into());
            rows.push(plan_row(
                ui::baseline([
                    (
                        ascent(16.),
                        text(16., TEXT, "Erase the start of").into_any_element(),
                    ),
                    (
                        mono_ascent(14.),
                        mono(14., SECONDARY, "userdata").into_any_element(),
                    ),
                ])
                .gap(px(5.)),
                right,
                ui::progress(4., fill, live),
            ));
        }
        for g in groups.iter().filter(|g| !restore || !g.is_system()) {
            let waiting = match (i.writes_per_session, g.sessions) {
                (Some(_), (first, last)) if first == last => {
                    format!("session {first} of {sessions}")
                }
                (Some(_), (first, last)) => format!("sessions {first}–{last} of {sessions}"),
                (None, _) => "next".into(),
            };
            let (right, fill) = self.group_state(&g.partitions, waiting);
            let label = if restore {
                "Android's bootloader"
            } else {
                g.install_label()
            };
            rows.push(plan_row(
                ui::baseline([
                    (ascent(16.), text(16., TEXT, label).into_any_element()),
                    (
                        mono_ascent(14.),
                        mono(14., SECONDARY, g.partitions.join(" · ")).into_any_element(),
                    ),
                ])
                .gap(px(5.)),
                right,
                ui::progress(
                    4.,
                    fill,
                    live && g
                        .partitions
                        .iter()
                        .any(|n| self.model.writing.as_ref().is_some_and(|w| &w.release == n)),
                ),
            ));
        }
        if let Some(slot) = &i.set_active {
            rows.push(plan_row(
                ui::baseline([
                    (ascent(16.), text(16., TEXT, "Make slot").into_any_element()),
                    (
                        mono_ascent(14.),
                        mono(14., SECONDARY, slot.clone()).into_any_element(),
                    ),
                    (ascent(16.), text(16., TEXT, "active").into_any_element()),
                ])
                .gap(px(5.)),
                text(16., SECONDARY, "not yet available"),
                ui::progress(4., 0., false),
            ));
        }
        let (restart, fill) = if self.model.finished {
            (text(16., ACCENT, "restarting"), 1.)
        } else {
            (text(16., SECONDARY, "last"), 0.)
        };
        rows.push(plan_row(
            text(
                16.,
                SECONDARY,
                if restore {
                    "Restart into Android"
                } else {
                    "Restart into Marathon"
                },
            ),
            restart,
            ui::progress(4., fill, false),
        ));
        let between = !self.model.finished
            && active
            && (self.model.between.is_some()
                || matches!(self.model.note, Some(Note::Failed(_)))
                || !self.model.connected());
        let refused = match &self.model.note {
            Some(Note::Failed(e)) if !active => Some(e.as_str()),
            _ => None,
        };
        let (heading, said) = match () {
            () if refused.is_some() => (
                "Nothing was written",
                format!("{}.", capital(refused.unwrap_or_default())),
            ),
            () if !active => (
                "Install Marathon",
                "Nothing is written until you allow it on the previous step.".to_owned(),
            ),
            () if self.model.finished && restore => (
                "Android is back",
                "The phone restarts, and Android sets itself up again. If it shows \u{201c}Cannot load Android system\u{201d}, choose \u{201c}Factory data reset\u{201d}.".to_owned(),
            ),
            () if between => (
                if restore { "Putting Android back" } else { "Installing Marathon" },
                match (&self.model.between, &self.model.note) {
                    (Some(name), _) => format!(
                        "{name} is written and checked. The {} takes one write each time it is connected: put it in download mode again for the next.",
                        p.short
                    ),
                    (None, Some(Note::Failed(e))) => format!(
                        "The phone stopped: {e}. Put it in download mode again; it carries on from what the phone holds."
                    ),
                    _ => "Put the phone in download mode again to carry on.".to_owned(),
                },
            ),
            () => (
                if restore { "Putting Android back" } else { "Installing Marathon" },
                match self.model.writing_meter.zip(self.model.writing.as_ref()).and_then(|(m, w)| m.pace(w)) {
                    Some((rate, _)) if live && rate > 0. => {
                        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "whole seconds")]
                        let left = (total.saturating_sub(done) as f64 / rate).ceil() as u64;
                        format!("{}. Don't unplug the phone.", capital(&time_left(left)))
                    }
                    _ => "Don't unplug the phone.".to_owned(),
                },
            ),
        };
        let dir = self
            .model
            .backup
            .as_ref()
            .filter(|b| b.finished())
            .map_or_else(Self::backups_root, |b| b.dir.clone());
        let foot = match self.confirm {
            Some(kind) => self.confirm_card(kind, cx),
            None if i.backup.is_empty() => div().child(text(
                15.,
                SECONDARY,
                "Nothing here writes to the phone yet.",
            )),
            None => ui::baseline([
                (
                    ascent(15.),
                    text(15., SECONDARY, "If anything stops, your backup is at\u{a0}")
                        .into_any_element(),
                ),
                (
                    mono_ascent(15.),
                    mono(15., TEXT, tilde(&dir)).into_any_element(),
                ),
                (
                    ascent(15.),
                    text(15., SECONDARY, "\u{a0}and\u{a0}").into_any_element(),
                ),
                (
                    ascent(15.),
                    link(
                        "restore",
                        15.,
                        if live { SECONDARY } else { ACCENT },
                        "Restore",
                    )
                    .when(!live, |l| {
                        l.on_click(cx.listener(|this, _, _, cx| {
                            this.confirm = Some(Kind::Restore);
                            cx.notify();
                        }))
                    })
                    .into_any_element(),
                ),
                (
                    ascent(15.),
                    text(15., SECONDARY, "\u{a0}puts Android back.").into_any_element(),
                ),
            ])
            .flex_wrap(),
        };
        div()
            .gap(px(28.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(16.))
                    .child(title(heading, said, 640.))
                    .child(ui::baseline([
                        (
                            // The 0.9 line height trims the box above the line.
                            ascent(96.) - 96. * (ui::LINE_HEIGHT - 0.9) / 2.,
                            div()
                                .text_size(px(96.))
                                .line_height(relative(0.9))
                                .font_weight(FontWeight::EXTRA_LIGHT)
                                .text_color(rgb(if active { TEXT } else { HINT }))
                                .child(percent(fraction))
                                .into_any_element(),
                        ),
                        (
                            ascent(40.),
                            div()
                                .text_size(px(40.))
                                .text_color(rgb(if active { SECONDARY } else { HINT }))
                                .child("%")
                                .into_any_element(),
                        ),
                    ])),
            )
            .children((self.confirm.is_none()).then(|| if between {
                div()
                    .bg(rgb(SURFACE))
                    .rounded(px(6.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(numbered("01", text(17., TEXT, "Leave the cable in.")))
                    .child(numbered(
                        "02",
                        bold(
                            "Hold both volume keys, then also hold power until the phone restarts. Let go of power only.",
                            &["both volume keys", "power"],
                        ),
                    ))
                    .child(numbered(
                        "03",
                        text(17., TEXT, "Keep holding the volume keys until it carries on here."),
                    ))
            } else {
                div()
                    .bg(rgb(SURFACE))
                    .rounded(px(6.))
                    .p(px(24.))
                    .flex()
                    .justify_center()
                    .child(ui::install_drawing(p.short, live))
            }))
            .child(div().flex().flex_col().gap(px(18.)).children(rows))
            .child(foot.mt_auto())
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn first_start(&self, cx: &mut Context<Self>) -> Div {
        let p = self.phone();
        let stage = self.model.stage;
        let ready = stage == Some(FirstStart::Ready);
        let items = [
            (FirstStart::Started, "Bootloader started Marathon"),
            (FirstStart::Grown, "Storage grown to the whole phone"),
            (
                FirstStart::Ready,
                "Setup is on screen. Choose a PIN there; it also encrypts your files.",
            ),
        ];
        let n = items.len();
        div()
            .flex_1()
            .py(px(56.))
            .px(px(40.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(32.))
            .child(if ready {
                ui::done_mark()
            } else {
                div()
                    .relative()
                    .size(px(120.))
                    .child(
                        ui::at(1., 20., 20., 80., 80.)
                            .rounded(px(999.))
                            .bg(rgb(ELEVATED)),
                    )
                    .child(
                        ui::polyline(120., 120., &[(42., 61.), (55., 74.), (79., 48.)], 3., HINT)
                            .absolute()
                            .left(px(0.))
                            .top(px(0.)),
                    )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(48.))
                            .font_weight(FontWeight::EXTRA_LIGHT)
                            .child(if ready {
                                format!("Marathon is on your {}", p.short)
                            } else if self.model.finished || stage.is_some() {
                                "Starting Marathon".into()
                            } else {
                                "First start".into()
                            }),
                    )
                    .child(
                        text(
                            18.,
                            SECONDARY,
                            if ready {
                                "The first start takes a few minutes longer than usual. When setup appears, you can unplug the phone.".to_owned()
                            } else if stage.is_some() {
                                format!(
                                    "The {} is starting Marathon for the first time, which takes a few minutes. Leave it plugged in; this shows when setup is on screen.",
                                    p.short
                                )
                            } else if self.model.finished {
                                format!(
                                    "Marathon is written and checked, and the {} is restarting into it. Leave it plugged in; this shows when Marathon is up.",
                                    p.short
                                )
                            } else {
                                format!("Once Marathon is installed, the {}'s first start shows here.", p.short)
                            },
                        )
                        .max_w(px(560.))
                        .text_center(),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .max_w(px(640.))
                    .bg(rgb(SURFACE))
                    .rounded(px(6.))
                    .px(px(24.))
                    .py(px(8.))
                    .children(items.iter().enumerate().map(|(i, (at, s))| {
                        let waiting = match stage {
                            Some(reached) => i > 0 && items[i - 1].0 == reached,
                            None => i == 0 && self.model.finished,
                        };
                        let (mark, colour) = match stage {
                            // Setup waits on the user, not on the phone.
                            Some(FirstStart::Ready) if i + 1 == n => (Icon::Now, TEXT),
                            Some(reached) if reached >= *at => (Icon::Done, TEXT),
                            _ if waiting => (Icon::Busy, TEXT),
                            _ => (Icon::Next, SECONDARY),
                        };
                        file_row(mark, text(17., colour, *s), div())
                            .when(i + 1 < n, |r| r.border_b_1().border_color(rgb(ELEVATED)))
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .justify_center()
                    .child(
                        primary("done", "Done", true)
                            .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Choose, cx))),
                    )
                    .child(
                        secondary("another", "Install on another phone", true)
                            .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Choose, cx))),
                    ),
            )
            .child(
                ui::baseline([
                    (
                        ascent(15.),
                        text(
                            15.,
                            SECONDARY,
                            if ready {
                                "Updates now arrive over the air. Your Android backup stays in\u{a0}"
                            } else {
                                "Once installed, updates arrive over the air. Your Android backup stays in\u{a0}"
                            },
                        )
                        .into_any_element(),
                    ),
                    (
                        mono_ascent(15.),
                        mono(15., TEXT, "~/Marathon/backups").into_any_element(),
                    ),
                    (ascent(15.), text(15., SECONDARY, ".").into_any_element()),
                ]),
            )
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn agent_mode(&self, cx: &mut Context<Self>) -> Div {
        const TOOLS: [(&str, bool, &str); 8] = [
            (
                "list_devices",
                false,
                "Supported phones, and which is plugged in, in what mode",
            ),
            (
                "get_instructions",
                false,
                "The human steps for a device, to read out",
            ),
            ("prepare_host", false, "USB access and services in the way"),
            (
                "fetch_release",
                false,
                "Download and verify against the signed list",
            ),
            ("backup_device", false, "Save the phone's own startup files"),
            ("install", true, "Erase and write; progress streams back"),
            ("restore", true, "Put the backup back"),
            ("status", false, "Where the install is, as data"),
        ];
        let back = self.before_agent;
        let main = div()
            .flex_1()
            .min_w(px(0.))
            .py(px(32.))
            .px(px(40.))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(title(
                "The same steps, for agents",
                "Each step is an MCP tool. You see every call as it happens, and anything that erases a phone waits for you.",
                560.,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(14.))
                    .px(px(16.))
                    .py(px(12.))
                    .bg(rgb(SURFACE))
                    .rounded(px(4.))
                    .font_family(ui::MONO)
                    .text_size(px(14.))
                    .text_color(rgb(SECONDARY))
                    .child(div().text_color(rgb(HINT)).child("○"))
                    .child(div().flex_1().child("No agent has connected"))
                    .child("the MCP server is not yet available"),
            )
            .child(
                div()
                    .border_1()
                    .border_color(rgb(RING))
                    .rounded(px(6.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .bg(rgb(SURFACE))
                    .child(div().text_size(px(24.)).child("Nothing is waiting for you"))
                    .child(text(
                        16.,
                        SECONDARY,
                        "When an agent asks to erase a phone, it waits here until you allow it.",
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(primary("allow", "Allow", false).px(px(24.)).py(px(12.)))
                            .child(
                                secondary("deny", "Don't allow", false)
                                    .px(px(24.))
                                    .py(px(12.)),
                            ),
                    ),
            )
            .child(
                div().mt_auto().child(
                    link("back", 17., SECONDARY, "Back")
                        .on_click(cx.listener(move |this, _, _, cx| this.go(back, cx))),
                ),
            );
        let aside = div()
            .w(px(364.))
            .flex_shrink_0()
            .p(px(32.))
            .border_l_1()
            .border_color(rgb(ELEVATED))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                spaced("TOOLS", 14., 0.12)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(SECONDARY)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .text_size(px(15.))
                    .children(TOOLS.iter().map(|&(name, asks, what)| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .font_family(ui::MONO)
                                    .child(name)
                                    .when(asks, |d| {
                                        d.child(div().text_color(rgb(AMBER)).child(" · asks you"))
                                    }),
                            )
                            .child(div().text_color(rgb(SECONDARY)).child(what))
                    })),
            )
            .child(text(
                15.,
                HINT,
                "Planned. The MCP server is not yet available.",
            ));
        div().flex_1().min_h(px(0.)).flex().child(main).child(aside)
    }

    /// The manifest's writes, the same file to neighbouring partitions as one.
    fn writes(&self) -> Vec<WriteGroup> {
        let Some(m) = self.manifest() else {
            return Vec::new();
        };
        let per = m
            .install
            .writes_per_session
            .unwrap_or(m.install.write.len())
            .max(1);
        let mut groups: Vec<WriteGroup> = Vec::new();
        for (n, w) in m.install.write.iter().enumerate() {
            let session = n / per + 1;
            match groups.last_mut() {
                Some(g) if g.file == w.file => {
                    g.partitions.push(w.partition.clone());
                    g.sessions.1 = session;
                }
                _ => groups.push(WriteGroup {
                    file: w.file.clone(),
                    partitions: vec![w.partition.clone()],
                    sessions: (session, session),
                }),
            }
        }
        groups
    }
}

struct WriteGroup {
    file: String,
    partitions: Vec<String>,
    sessions: (usize, usize),
}

impl WriteGroup {
    fn is_system(&self) -> bool {
        self.partitions.iter().any(|p| p == "userdata")
    }

    fn download_label(&self) -> &'static str {
        if self.is_system() {
            "Marathon system"
        } else {
            "Bootloader (U-Boot)"
        }
    }

    fn install_label(&self) -> &'static str {
        if self.is_system() {
            "Marathon"
        } else {
            "Bootloader"
        }
    }
}

fn footer() -> Div {
    div()
        .mt_auto()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(16.))
}

fn figure(drawing: Div) -> Div {
    div()
        .w(px(260.))
        .h(px(300.))
        .flex_shrink_0()
        .bg(rgb(SURFACE))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .child(drawing)
}

fn numbered(n: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex()
        .gap(px(16.))
        .child(mono(15., ACCENT, n).pt(px(2.)))
        .child(div().flex_1().min_w(px(0.)).child(body))
}

/// S at 19 px with each of STRONG in semibold.
fn bold(s: &'static str, strong: &[&str]) -> Div {
    let runs: Vec<_> = strong
        .iter()
        .filter_map(|w| s.find(w).map(|at| at..at + w.len()))
        .map(|r| {
            (
                r,
                HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..HighlightStyle::default()
                },
            )
        })
        .collect();
    div()
        .text_size(px(19.))
        .child(StyledText::new(s).with_highlights(runs))
}

fn checks(rows: Vec<Div>) -> Div {
    div()
        .bg(rgb(SURFACE))
        .rounded(px(6.))
        .px(px(24.))
        .py(px(20.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .children(rows)
}

fn check(i: Icon, label: SharedString, right: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(icon(i, 17.))
        .child(text(17., TEXT, label).flex_1())
        .child(right)
}

fn file_row(i: Icon, label: Div, right: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .py(px(14.))
        .child(icon(i, 15.))
        .child(label.flex_1())
        .child(right)
}

fn plan_row(label: Div, right: Div, bar: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().flex().justify_between().child(label).child(right))
        .child(bar)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// PATH with the home folder as ~.
fn tilde(path: &Path) -> String {
    match std::env::home_dir().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// BYTES in decimal gigabytes, as the boards count them.
fn gb(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "two decimals")]
    let g = bytes as f64 / 1e9;
    format!("{g:.2}")
}

/// BYTES in decimal units, as the boards count them.
fn size(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss, reason = "a label")]
    let b = bytes as f64;
    match bytes {
        1_000_000_000.. => format!("{:.2} GB", b / 1e9),
        1_000_000.. => format!("{:.0} MB", b / 1e6),
        _ => format!("{:.0} KB", b / 1e3),
    }
}

fn percent(fraction: f32) -> String {
    format!("{:.0}", (fraction * 100.).floor())
}

fn time_left(secs: u64) -> String {
    match secs {
        0..=90 => format!("about {secs} seconds left"),
        _ => format!("about {} minutes left", secs.div_ceil(60)),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}
