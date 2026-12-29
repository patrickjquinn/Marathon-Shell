// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

//! `org.shipwright.pacific.ui`: how other apps and the shell open links in
//! Pacific, the way sailfish-browser serves `org.sailfishos.browser.ui`.
//!
//! ```text
//! bus name   org.shipwright.pacific.ui
//! object     /ui
//! interface  org.shipwright.pacific.ui
//!   openUrl(as urls)      opens each URL in a new tab and brings Pacific up;
//!                         with none, only brings it up
//! ```
//!
//! `/usr/bin/shipwright-pacific`, the desktop file's command, calls it, so a
//! link tapped elsewhere reaches the running browser, and D-Bus activation
//! has the shell start or thaw it otherwise. While the runner freezes the
//! app the name is let go ([`release`]), so a call activates instead of
//! waiting on a process that cannot answer. Only http(s), file and about
//! URLs are accepted (at most 10 per call).
//!
//! The same connection is Pacific's MPRIS player, `org.mpris.MediaPlayer2.pacific`
//! (a fixed name: WebKit's own player names carry a process id, which the
//! app's bus proxy cannot grant). It shows the tab that last played sound,
//! and its play and pause come back to that tab ([`media`]). The name is held
//! only while there is such a tab: the shell shows a player for every name.

use std::collections::HashMap;
use std::sync::OnceLock;

use cxx_qt::CxxQtThread;
use cxx_qt_lib::QString;

use crate::bridge::qobject::Pacific;

pub const BUS_NAME: &str = "org.shipwright.pacific.ui";
pub const OBJECT_PATH: &str = "/ui";
pub const MPRIS_NAME: &str = "org.mpris.MediaPlayer2.pacific";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";

/// The URLs from an openUrl call that Pacific will open.
pub fn accepted(urls: &[String]) -> Vec<String> {
    urls.iter()
        .filter_map(|u| {
            let u = u.trim();
            let parsed = url::Url::parse(u).ok()?;
            matches!(parsed.scheme(), "http" | "https" | "file" | "about")
                .then(|| parsed.to_string())
        })
        .take(10)
        .collect()
}

struct Ui {
    thread: CxxQtThread<Pacific>,
}

#[zbus::interface(name = "org.shipwright.pacific.ui")]
impl Ui {
    #[zbus(name = "openUrl")]
    #[allow(
        clippy::needless_pass_by_value,
        reason = "zbus hands the arguments over owned"
    )]
    fn open_url(&self, urls: Vec<String>) {
        let urls = accepted(&urls);
        // Opening the app itself while it runs (Reef's Open, the app grid)
        // is this call with no URL (the desktop file's X-Maemo-Method): it
        // brings the browser up. It did nothing, and Pacific stayed hidden.
        if urls.is_empty() {
            let _ = self.thread.queue(Pacific::raise_requested);
            return;
        }
        for u in urls {
            let _ = self
                .thread
                .queue(move |q| q.open_url_requested(QString::from(u.as_str())));
        }
    }
}

struct MprisRoot {
    thread: CxxQtThread<Pacific>,
}

#[allow(
    clippy::unused_self,
    reason = "MPRIS properties are the object's, constant ones too"
)]
#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl MprisRoot {
    fn raise(&self) {
        let _ = self.thread.queue(Pacific::raise_requested);
    }
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &'static str {
        "Pacific"
    }
    #[zbus(property)]
    fn desktop_entry(&self) -> &'static str {
        "shipwright-pacific"
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct MprisPlayer {
    thread: CxxQtThread<Pacific>,
    status: String,
    title: String,
    site: String,
}

impl MprisPlayer {
    fn has_media(&self) -> bool {
        self.status != "Stopped"
    }

    fn control(&self, action: &'static str) {
        let _ = self
            .thread
            .queue(move |q| q.media_control_requested(QString::from(action)));
    }
}

#[allow(
    clippy::unused_self,
    reason = "MPRIS properties are the object's, constant ones too"
)]
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl MprisPlayer {
    fn play(&self) {
        self.control("play");
    }
    fn pause(&self) {
        self.control("pause");
    }
    fn play_pause(&self) {
        self.control(if self.status == "Playing" {
            "pause"
        } else {
            "play"
        });
    }
    fn stop(&self) {
        self.control("pause");
    }
    fn next(&self) {}
    fn previous(&self) {}
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        &self.status
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, zbus::zvariant::Value<'static>> {
        HashMap::from([
            (
                "mpris:trackid".to_owned(),
                zbus::zvariant::ObjectPath::from_static_str_unchecked(
                    "/org/shipwright/pacific/page",
                )
                .into(),
            ),
            ("xesam:title".to_owned(), self.title.clone().into()),
            ("xesam:artist".to_owned(), vec![self.site.clone()].into()),
        ])
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.0
    }
    #[zbus(property)]
    fn position(&self) -> i64 {
        0
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.has_media()
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.has_media()
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// What the MPRIS player shows: `status` is "Playing", "Paused" or
/// "Stopped", `title` the page's and `site` its host.
pub fn media(status: &str, title: &str, site: &str) {
    let Some(c) = CONNECTION.get() else {
        return;
    };
    let Ok(player) = c.object_server().interface::<_, MprisPlayer>(MPRIS_PATH) else {
        return;
    };
    let mut p = player.get_mut();
    if p.status == status && p.title == title && p.site == site {
        return;
    }
    let was_shown = p.has_media();
    status.clone_into(&mut p.status);
    title.clone_into(&mut p.title);
    site.clone_into(&mut p.site);
    let emitter = player.signal_emitter();
    let sent = zbus::block_on(async {
        p.playback_status_changed(emitter).await?;
        p.can_play_changed(emitter).await?;
        p.can_pause_changed(emitter).await?;
        p.metadata_changed(emitter).await
    });
    if let Err(e) = sent {
        log::warn!("{MPRIS_NAME}: {e}");
    }
    let shown = p.has_media();
    drop(p);
    if shown && !was_shown {
        take(c, MPRIS_NAME);
    } else if was_shown && !shown {
        let_go(c, MPRIS_NAME);
    }
}

fn take(c: &zbus::blocking::Connection, name: &str) {
    if let Err(e) = c.request_name(name) {
        log::warn!("cannot take {name}: {e}");
    }
}

fn let_go(c: &zbus::blocking::Connection, name: &str) {
    if let Err(e) = c.release_name(name) {
        log::warn!("cannot release {name}: {e}");
    }
}

static CONNECTION: OnceLock<zbus::blocking::Connection> = OnceLock::new();

/// Lets go of the bus names (the interfaces stay served on the connection).
pub fn release() {
    if let Some(c) = CONNECTION.get() {
        let_go(c, BUS_NAME);
        let_go(c, MPRIS_NAME);
    }
}

/// Takes the bus names back after [`release`].
pub fn reclaim() {
    let Some(c) = CONNECTION.get() else {
        return;
    };
    take(c, BUS_NAME);
    if c.object_server()
        .interface::<_, MprisPlayer>(MPRIS_PATH)
        .is_ok_and(|player| player.get().has_media())
    {
        take(c, MPRIS_NAME);
    }
}

/// Serves the interface on the session bus from a background thread. A
/// second instance (or no bus) only logs.
pub fn serve(thread: CxxQtThread<Pacific>) {
    let spawned = std::thread::Builder::new()
        .name("pacific-dbus".into())
        .spawn(move || {
            let conn = zbus::blocking::connection::Builder::session()
                .and_then(|b| b.name(BUS_NAME))
                .and_then(|b| {
                    b.serve_at(
                        OBJECT_PATH,
                        Ui {
                            thread: thread.clone(),
                        },
                    )
                })
                .and_then(|b| {
                    b.serve_at(
                        MPRIS_PATH,
                        MprisRoot {
                            thread: thread.clone(),
                        },
                    )
                })
                .and_then(|b| {
                    b.serve_at(
                        MPRIS_PATH,
                        MprisPlayer {
                            thread,
                            status: "Stopped".to_owned(),
                            title: String::new(),
                            site: String::new(),
                        },
                    )
                })
                .and_then(zbus::blocking::connection::Builder::build);
            match conn {
                Ok(c) => {
                    let _ = CONNECTION.set(c);
                }
                Err(e) => log::info!("{BUS_NAME} is not served: {e}"),
            }
        });
    if let Err(e) = spawned {
        log::warn!("cannot start the D-Bus thread: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_urls() {
        let urls = vec![
            "https://example.com/a".to_string(),
            " http://x.example ".into(),
            "javascript:alert(1)".into(),
            "data:text/html,x".into(),
            "file:///home/u/page.html".into(),
            "not a url".into(),
        ];
        assert_eq!(
            accepted(&urls),
            [
                "https://example.com/a",
                "http://x.example/",
                "file:///home/u/page.html"
            ]
        );
        let many: Vec<String> = (0..20).map(|i| format!("https://e/{i}")).collect();
        assert_eq!(accepted(&many).len(), 10);
    }
}
