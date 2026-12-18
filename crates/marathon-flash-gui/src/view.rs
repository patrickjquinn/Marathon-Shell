// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: GPL-3.0-only

//! The window: docs/design/flash's five steps and its agent screen. What
//! the core cannot do yet keeps its place on screen, disabled and labelled.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_channel::Sender;
use gpui::{
    div, prelude::*, px, relative, rgb, Animation, AnimationExt as _, AnyElement, Context, Div,
    FontWeight, HighlightStyle, PathPromptOptions, SharedString, StyledText, Task, Window,
};
use marathon_flash::device::{Manifest, Protocol};
use marathon_flash::mtk::brom::chip;
use marathon_flash::usb::hex;

use crate::phones::{self, Phone, PHONES};
use crate::state::{Model, Note, Status, Transfer};
use crate::ui::{
    self, ascent, ease_out, icon, link, mono, mono_ascent, phone_drawing, pill, primary, rail_item,
    secondary, spaced, text, title, Icon, Mark, Pill, ACCENT, AMBER, AMBER_FLOOR, AMBER_TEXT,
    ELEVATED, ERROR, FLOOR, HINT, RING, SANS, SECONDARY, SURFACE, TEXT,
};
use crate::worker::{self, Command, Event};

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
        }
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match &event {
            Event::Identified(id) if self.screen <= Screen::Ready => {
                if let Some(i) = phones::by_hwcode(&self.manifests, id.hwcode) {
                    self.selected = i;
                }
            }
            Event::Partitions(_) if self.screen == Screen::Ready => self.screen = Screen::Download,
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
                    _ => self.install(),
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
                    Status::Ready | Status::Reading => "ready",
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
            .child(
                footer()
                    .child(back)
                    .child(text(15., SECONDARY, "Continues by itself when the phone appears")),
            )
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
            (Status::Ready | Status::Reading, _) => check(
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
            check(
                Icon::Next,
                "ModemManager is paused while we install".into(),
                text(14., SECONDARY, "not yet available"),
            ),
            phone,
        ])
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn download(&self, cx: &mut Context<Self>) -> Div {
        let d = self.model.download.as_ref();
        let finished = d.is_some_and(Transfer::finished);
        let mut rows = vec![match d {
            Some(_) => file_row(
                Icon::Done,
                text(17., TEXT, "Release list"),
                text(14., ACCENT, "signature good · Marathon OS updates"),
            ),
            None => file_row(
                Icon::Next,
                text(17., SECONDARY, "Release list"),
                text(14., SECONDARY, "not yet available"),
            ),
        }];
        for w in self.writes() {
            rows.push(match d {
                Some(d) if w.is_system() && !finished => file_row(
                    Icon::Live,
                    text(17., TEXT, w.download_label()),
                    mono(14., TEXT, format!("{} / {} GB", gb(d.done), gb(d.total))),
                ),
                _ if finished => file_row(
                    Icon::Done,
                    text(17., TEXT, w.download_label()),
                    mono(14., SECONDARY, format!("{} · sha256 ok", w.file)),
                ),
                _ => file_row(
                    Icon::Next,
                    text(17., SECONDARY, w.download_label()),
                    mono(14., SECONDARY, w.file),
                ),
            });
        }
        rows.push(self.backup_row(cx));
        let n = rows.len();
        let (heading, release, amount) = match d {
            Some(d) => (
                if finished {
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
                            .filter(|_| !finished)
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
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.))
                    .child(
                        text(32., SECONDARY, "Not yet available")
                            .font_weight(FontWeight::EXTRA_LIGHT),
                    )
                    .child(text(
                        15.,
                        SECONDARY,
                        "Marathon Flash cannot download releases yet",
                    )),
            ),
        };
        div()
            .gap(px(28.))
            .child(title(
                heading,
                "Every file is checked against Marathon's signed list before anything touches your phone.",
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
                d.is_some() && !finished,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .children(rows.into_iter().enumerate().map(|(i, r)| {
                        r.when(i + 1 < n, |r| r.border_b_1().border_color(rgb(ELEVATED)))
                    })),
            )
            .child(
                footer().child(text(17., HINT, "Pause")).child(
                    link("to-plan", 15., SECONDARY, "See the install plan")
                        .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Install, cx))),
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

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn install(&self) -> Div {
        let p = self.phone();
        let Some(m) = self.manifest() else {
            return div();
        };
        let i = &m.install;
        let writing = self.model.writing.as_ref();
        let live = writing.is_some_and(|w| !w.finished());
        let mut rows = Vec::new();
        if !i.backup.is_empty() {
            let (right, colour, fill) = match &self.model.backup {
                Some(b) if b.finished() => (format!("done · {}", size(b.total())), ACCENT, 1.),
                Some(b) if self.model.status == Status::Reading => (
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
        let sessions = i.sessions().len();
        for g in self.writes() {
            let right = match (i.writes_per_session, g.sessions) {
                (Some(_), (first, last)) if first == last => {
                    format!("session {first} of {sessions}")
                }
                (Some(_), (first, last)) => format!("sessions {first}–{last} of {sessions}"),
                (None, _) => "not yet available".into(),
            };
            let (right, fill) = match writing {
                Some(w) if w.finished() => (text(16., ACCENT, "written"), 1.),
                Some(w) if g.is_system() => (
                    mono(14., TEXT, format!("{} / {} GB", gb(w.done), gb(w.total))),
                    w.fraction(),
                ),
                _ => (text(16., SECONDARY, right), 0.),
            };
            rows.push(plan_row(
                ui::baseline([
                    (
                        ascent(16.),
                        text(16., TEXT, g.install_label()).into_any_element(),
                    ),
                    (
                        mono_ascent(14.),
                        mono(14., SECONDARY, g.partitions.join(" · ")).into_any_element(),
                    ),
                ])
                .gap(px(5.)),
                right,
                ui::progress(4., fill, live && g.is_system()),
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
        rows.push(plan_row(
            text(16., SECONDARY, "Restart into Marathon"),
            text(16., SECONDARY, "last"),
            ui::progress(4., 0., false),
        ));
        let foot = if i.backup.is_empty() {
            div().child(text(
                15.,
                SECONDARY,
                "Nothing here writes to the phone yet.",
            ))
        } else {
            let dir = self
                .model
                .backup
                .as_ref()
                .map_or_else(Self::backups_root, |b| b.dir.clone());
            ui::baseline([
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
                    text(15., SECONDARY, ". Restore is not yet available.").into_any_element(),
                ),
            ])
            .flex_wrap()
        };
        div()
            .gap(px(28.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(16.))
                    .child(match writing {
                        Some(w) => title(
                            "Installing Marathon",
                            match self.model.writing_meter.and_then(|m| m.pace(w)) {
                                Some((_, left)) if live => {
                                    format!(
                                        "{}. Don't unplug the phone.",
                                        capital(&time_left(left))
                                    )
                                }
                                _ => "Don't unplug the phone.".to_owned(),
                            },
                            640.,
                        ),
                        None => title(
                            "Install Marathon",
                            "Not yet available: Marathon Flash cannot write to a phone yet.",
                            640.,
                        ),
                    })
                    .child(ui::baseline([
                        (
                            // The 0.9 line height trims the box above the line.
                            ascent(96.) - 96. * (ui::LINE_HEIGHT - 0.9) / 2.,
                            div()
                                .text_size(px(96.))
                                .line_height(relative(0.9))
                                .font_weight(FontWeight::EXTRA_LIGHT)
                                .text_color(rgb(if writing.is_some() { TEXT } else { HINT }))
                                .child(percent(writing.map_or(0., Transfer::fraction)))
                                .into_any_element(),
                        ),
                        (
                            ascent(40.),
                            div()
                                .text_size(px(40.))
                                .text_color(rgb(if writing.is_some() { SECONDARY } else { HINT }))
                                .child("%")
                                .into_any_element(),
                        ),
                    ])),
            )
            .child(
                div()
                    .bg(rgb(SURFACE))
                    .rounded(px(6.))
                    .p(px(24.))
                    .flex()
                    .justify_center()
                    .child(ui::install_drawing(p.short, live)),
            )
            .child(div().flex().flex_col().gap(px(18.)).children(rows))
            .child(foot.mt_auto())
    }

    #[allow(clippy::too_many_lines, reason = "one screen's layout")]
    fn first_start(&self, cx: &mut Context<Self>) -> Div {
        let p = self.phone();
        let started = self.model.started.is_some();
        let items = [
            "Bootloader started Marathon",
            "Storage grown to the whole phone",
            "Setup is on screen. Choose a PIN there; it also encrypts your files.",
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
            .child(if started {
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
                            .child(if started {
                                format!("Marathon is on your {}", p.short)
                            } else {
                                "First start".into()
                            }),
                    )
                    .child(
                        text(
                            18.,
                            SECONDARY,
                            if started {
                                "The first start takes a few minutes longer than usual. When setup appears, you can unplug the phone.".to_owned()
                            } else {
                                format!(
                                    "Once Marathon is installed, the {}'s first start shows here.\nInstalling is not yet available.",
                                    p.short
                                )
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
                    .children(items.iter().enumerate().map(|(i, s)| {
                        let (mark, colour) = match (started, i + 1 == n) {
                            (false, _) => (Icon::Next, SECONDARY),
                            (true, false) => (Icon::Done, TEXT),
                            (true, true) => (Icon::Now, TEXT),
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
                            if started {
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
