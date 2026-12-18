//! Which Flathub apps fit a phone, from Flathub's `AppStream` catalogue as
//! flatpak keeps it. The Store shows only these by default.
//!
//! An app fits when no `<requires>` `display_length` rules out a 360 px
//! shortest side, and it either declares `Purism::form_factor` mobile or has
//! a `display_length` admitting 360 px together with a touch `<control>`, in
//! `requires`, `recommends` or `supports`. Anything else, including an app
//! that says nothing, is left out. A fitting app is phone-first when it
//! declares the mobile form factor, or expects touch (`requires` or
//! `recommends`) and recommends no screen bigger than a phone.
//!
//! The fitting apps' details go to Reef as `flathub.json`, in the language
//! the catalogue is written in.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use serde::Serialize;
use serde_json::{json, Value};

use crate::state::{now, StateDir};

/// The shortest side of a phone, and the longest side that still counts as
/// one, in logical pixels.
const PHONE: u32 = 360;
const PHONE_MAX: u32 = 768;

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "one flag per AppStream hint")]
struct Component {
    app: bool,
    required_too_big: bool,
    recommended_too_big: bool,
    fits: bool,
    touch: bool,
    touch_expected: bool,
    mobile: bool,
    details: App,
}

/// A Flathub app that fits a phone, as Reef lists it.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub summary: String,
    /// Paragraphs separated by blank lines, list items as "• " lines.
    pub description: String,
    pub categories: Vec<String>,
    pub developer: String,
    pub license: String,
    pub homepage: String,
    /// The cached icon's file name in the catalogue's `icons/128x128`.
    pub icon: String,
    /// Source images, at most [`MAX_SCREENSHOTS`].
    pub screenshots: Vec<String>,
    /// The newest release's version and Unix time (0: unknown).
    pub version: String,
    pub released: u64,
    /// Made for a phone first; the Store's banner prefers these.
    pub phone_first: bool,
    /// Says nothing that fits a phone, nor rules one out (Telegram Desktop):
    /// the Store finds it in search, marked, and lists it nowhere else.
    pub desktop_only: bool,
}

const MAX_SCREENSHOTS: usize = 5;
/// Changes when `flathub.json` does, so a cache from before is read again.
const ROWS_FORMAT: u64 = 4;
const MAX_DESCRIPTION: usize = 4000;

impl Component {
    /// An application that does not require a bigger screen than a phone's.
    fn listable(&self) -> bool {
        self.app && !self.required_too_big
    }

    fn phone_ready(&self) -> bool {
        self.app && !self.required_too_big && (self.mobile || (self.fits && self.touch))
    }

    fn phone_first(&self) -> bool {
        self.mobile || (self.touch_expected && !self.recommended_too_big)
    }
}

/// Whether a `display_length` admits a phone; `None` when it says nothing
/// about the shortest side.
fn admits_phone(compare: &str, side: &str, value: &str) -> Option<bool> {
    if side == "longest" {
        return None;
    }
    let value = value.trim();
    if let Ok(px) = value.trim_end_matches("px").parse::<u32>() {
        return Some(match compare {
            "" | "ge" => px <= PHONE,
            "gt" => px < PHONE,
            "le" => px >= PHONE_MAX,
            "lt" => px > PHONE_MAX,
            _ => false,
        });
    }
    // The named sizes of AppStream before 1.0: small is a phone.
    match (compare, value) {
        ("" | "ge", "xsmall" | "small")
        | ("gt", "xsmall")
        | ("le" | "lt", "small" | "medium" | "large" | "xlarge") => Some(true),
        (_, "xsmall" | "small" | "medium" | "large" | "xlarge") => Some(false),
        _ => None,
    }
}

fn attribute(e: &BytesStart, name: &str) -> String {
    e.try_get_attribute(name)
        .ok()
        .flatten()
        .map_or_default(|a| a.value.into_owned())
}

/// The ids of the apps in an `AppStream` catalogue that fit a phone, sorted.
#[cfg(test)]
fn phone_apps(source: impl BufRead) -> io::Result<Vec<String>> {
    Ok(fitting(source)?.into_iter().map(|a| a.id).collect())
}

/// The apps in an `AppStream` catalogue that fit a phone, by id.
#[cfg(test)]
fn fitting(source: impl BufRead) -> io::Result<Vec<App>> {
    Ok(applications(source)?
        .into_iter()
        .filter(|a| !a.desktop_only)
        .collect())
}

/// The applications in an `AppStream` catalogue that do not require a bigger
/// screen than a phone's, by id; those that don't say they fit one are
/// `desktop_only`.
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the catalogue's events"
)]
pub fn applications(source: impl BufRead) -> io::Result<Vec<App>> {
    // Untrimmed: "&amp;" splits text, and trimming each piece lost the
    // spaces around it. Every value is trimmed where it is read.
    let mut reader = Reader::from_reader(source);
    let mut buf = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut component = Component::default();
    let mut text = String::new();
    let mut length = (String::new(), String::new());
    let mut custom_key = String::new();
    // Whether each open element is a translation (xml:lang other than the
    // catalogue's own language): their text is left out.
    let mut translated: Vec<bool> = Vec::new();
    let mut image_type = String::new();
    let mut url_type = String::new();
    let mut icon = (String::new(), String::new());
    let mut out = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buf).map_err(io::Error::other)?;
        match event {
            Event::Start(e) => {
                let name = e.name().as_ref().to_owned();
                if path.len() == 1 && name == "component" {
                    let kind = attribute(&e, "type");
                    component = Component {
                        app: matches!(
                            kind.as_str(),
                            "desktop-application" | "desktop" | "console-application"
                        ),
                        ..Component::default()
                    };
                }
                if name == "display_length" {
                    length = (attribute(&e, "compare"), attribute(&e, "side"));
                }
                if name == "value" {
                    custom_key = attribute(&e, "key");
                }
                match &*name {
                    "image" => image_type = attribute(&e, "type"),
                    "url" => url_type = attribute(&e, "type"),
                    "icon" => icon = (attribute(&e, "type"), attribute(&e, "width")),
                    "release" if component.details.version.is_empty() => {
                        component.details.version = attribute(&e, "version");
                        component.details.released =
                            attribute(&e, "timestamp").parse().unwrap_or(0);
                    }
                    _ => {}
                }
                let lang = attribute(&e, "xml:lang");
                translated.push(
                    translated.last().copied().unwrap_or(false)
                        || !(lang.is_empty() || lang == "en" || lang == "C"),
                );
                text.clear();
                path.push(name);
            }
            Event::Empty(e) if e.name().as_ref() == "release" => {
                if path.len() >= 2 && component.details.version.is_empty() {
                    component.details.version = attribute(&e, "version");
                    component.details.released = attribute(&e, "timestamp").parse().unwrap_or(0);
                }
            }
            Event::Text(t) => text.push_str(&t),
            // "&amp;" and the like come apart from the text around them.
            Event::GeneralRef(r) => match r.resolve_char_ref() {
                Ok(Some(c)) => text.push(c),
                _ => text
                    .push_str(quick_xml::escape::resolve_predefined_entity(&r).unwrap_or_default()),
            },
            Event::End(_) => {
                let name = path.pop().unwrap_or_default();
                let foreign = translated.pop().unwrap_or(false);
                let parent = path.last().map_or_default(String::as_str);
                let in_component = path.len() >= 2 && path[1] == "component";
                if !in_component && name == "component" && path.len() == 1 {
                    if component.listable() && !component.details.id.is_empty() {
                        component.details.phone_first = component.phone_first();
                        component.details.desktop_only = !component.phone_ready();
                        out.push(std::mem::take(&mut component.details));
                    }
                } else if in_component && !foreign {
                    details(
                        &mut component.details,
                        &path,
                        &name,
                        text.trim(),
                        &url_type,
                        &image_type,
                        &icon,
                    );
                }
                if in_component && path.len() == 2 && name == "id" {
                    text.trim()
                        .trim_end_matches(".desktop")
                        .clone_into(&mut component.details.id);
                } else if in_component && path.len() == 3 {
                    let relation = matches!(parent, "requires" | "recommends" | "supports");
                    if relation && name == "display_length" {
                        match admits_phone(&length.0, &length.1, &text) {
                            Some(true) => component.fits = true,
                            Some(false) if parent == "requires" => {
                                component.required_too_big = true;
                            }
                            Some(false) if parent == "recommends" => {
                                component.recommended_too_big = true;
                            }
                            _ => {}
                        }
                    } else if relation && name == "control" && text.trim() == "touch" {
                        component.touch = true;
                        component.touch_expected |= parent != "supports";
                    } else if parent == "custom"
                        && name == "value"
                        && custom_key == "Purism::form_factor"
                        && text.to_ascii_lowercase().contains("mobile")
                    {
                        component.mobile = true;
                    }
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    Ok(out)
}

/// One element's text into the app's details; `path` holds its open
/// ancestors (`components`, `component`, ...).
fn details(
    app: &mut App,
    path: &[String],
    name: &str,
    text: &str,
    url_type: &str,
    image_type: &str,
    icon: &(String, String),
) {
    if text.is_empty() {
        return;
    }
    let parent = path.last().map_or("", String::as_str);
    let in_description = path.get(2).is_some_and(|p| p == "description");
    match (path.len(), name) {
        (2, "name") if app.name.is_empty() => text.clone_into(&mut app.name),
        (2, "summary") if app.summary.is_empty() => text.clone_into(&mut app.summary),
        (2, "developer_name") if app.developer.is_empty() => text.clone_into(&mut app.developer),
        (3, "name") if parent == "developer" && app.developer.is_empty() => {
            text.clone_into(&mut app.developer);
        }
        (2, "project_license") => text.clone_into(&mut app.license),
        (2, "url") if url_type == "homepage" => text.clone_into(&mut app.homepage),
        (2, "icon") if icon.0 == "cached" && (icon.1 == "128" || app.icon.is_empty()) => {
            text.clone_into(&mut app.icon);
        }
        (3, "category") if parent == "categories" => app.categories.push(text.to_owned()),
        (4, "image") if image_type == "source" && app.screenshots.len() < MAX_SCREENSHOTS => {
            app.screenshots.push(text.to_owned());
        }
        (3, "p") if in_description => paragraph(&mut app.description, text),
        (4, "li") if in_description => paragraph(&mut app.description, &format!("• {text}")),
        _ => {}
    }
}

fn paragraph(description: &mut String, text: &str) {
    // AppStream collapses a paragraph's whitespace: its line breaks and
    // indentation are the XML's, and kept they broke lines mid-sentence.
    let text = &text.split_whitespace().collect::<Vec<_>>().join(" ");
    if description.len() + text.len() > MAX_DESCRIPTION {
        return;
    }
    if !description.is_empty() {
        let after_item = description
            .rsplit('\n')
            .next()
            .is_some_and(|line| line.starts_with('•'));
        description.push_str(if after_item && text.starts_with('•') {
            "\n"
        } else {
            "\n\n"
        });
    }
    description.push_str(text);
}

/// Flathub's catalogue in the user installation, as `flatpak update
/// --appstream` leaves it.
fn catalogue() -> Option<PathBuf> {
    let dir = marathon_rt::dirs::data()
        .join("flatpak/appstream/flathub")
        .join(std::env::consts::ARCH)
        .join("active");
    ["appstream.xml.gz", "appstream.xml"]
        .iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

fn modified(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// The applications of a catalogue file, gzip or plain (see [`applications`]).
pub fn read_catalogue(path: &Path) -> io::Result<Vec<App>> {
    let file = BufReader::new(File::open(path)?);
    if path.extension().is_some_and(|e| e == "gz") {
        applications(BufReader::new(flate2::bufread::GzDecoder::new(file)))
    } else {
        applications(file)
    }
}

/// Hands the Store `phone-apps.json`, reading the catalogue again only when
/// flatpak has replaced it. Without a catalogue the Store goes by Flathub's
/// own flag on each listed app.
pub fn publish(state: &StateDir) -> io::Result<()> {
    let Some(source) = catalogue() else {
        return Ok(());
    };
    let cache = crate::fdroid::cache_dir().join("phone-apps.json");
    let rows = crate::fdroid::cache_dir().join("flathub.json");
    let stamp = modified(&source);
    let cached: Option<Value> = fs::read(&cache)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|v: &Value| {
            v["source"].as_u64() == Some(stamp)
                && v["format"].as_u64() == Some(ROWS_FORMAT)
                && rows.is_file()
        });
    let record = if let Some(record) = cached {
        record
    } else {
        let apps = read_catalogue(&source)?;
        let ids: Vec<&str> = apps
            .iter()
            .filter(|a| !a.desktop_only)
            .map(|a| a.id.as_str())
            .collect();
        let record = json!({ "source": stamp, "format": ROWS_FORMAT, "apps": ids, "ts": now() });
        // Reef's Flathub rows, icons from the catalogue's own cache.
        let icons = source.with_file_name("icons").join("128x128");
        let listing = json!({ "source": stamp, "icons": icons, "apps": apps });
        marathon_rt::fs::write_atomic(&rows, listing.to_string().as_bytes())?;
        marathon_rt::fs::write_atomic(&cache, record.to_string().as_bytes())?;
        record
    };
    state.write_json("phone-apps.json", &record)?;
    fs::copy(&rows, state.dir().join("flathub.json")).map(drop)
}

/// Fetches Flathub's catalogue when there is none or it is a week old,
/// unless the network is metered or the battery low.
pub fn refresh_catalogue(flatpak: &str) {
    let stale =
        catalogue().is_none_or(|path| now().saturating_sub(modified(&path)) > 7 * 24 * 3600);
    if stale && !crate::fdroid::should_wait() {
        let _status = std::process::Command::new("timeout")
            .args([
                "180",
                flatpak,
                "--user",
                "update",
                "--appstream",
                "--noninteractive",
                "flathub",
            ])
            .status();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/appstream-phone.xml");

    #[test]
    fn real_flathub_entries() {
        let apps = phone_apps(FIXTURE.as_bytes()).unwrap();
        assert_eq!(
            apps,
            [
                // requires 360 px, recommends touch, and Purism's mobile form factor
                "app.drey.Dialect",
                // requires 360 px, supports touch
                "app.drey.EarTag",
                // requires 300 px (the longest side's 360 says nothing), recommends touch
                "de.schmidhuberj.DieBahn",
                // requires touch and 360 px, and the form factor
                "dev.tchx84.Portfolio",
                // supports 360 px and touch, as GNOME Software reads supports
                "im.dino.Dino",
            ]
        );
        // Left out: Freelens requires 768 px; Legcord requires 420 px although
        // it would take up to 1200; Karlender requires more than 360 px;
        // Black Box fits but has no touch; GIMP says nothing.
        let first: Vec<String> = fitting(FIXTURE.as_bytes())
            .unwrap()
            .into_iter()
            .filter(|a| a.phone_first)
            .map(|a| a.id)
            .collect();
        assert_eq!(
            first,
            [
                "app.drey.Dialect",
                "de.schmidhuberj.DieBahn",
                "dev.tchx84.Portfolio"
            ]
        );
    }

    #[test]
    fn apps_that_say_nothing_are_kept_for_search() {
        let apps = applications(FIXTURE.as_bytes()).unwrap();
        let desktop: Vec<&str> = apps
            .iter()
            .filter(|a| a.desktop_only)
            .map(|a| a.id.as_str())
            .collect();
        // Black Box has no touch and GIMP says nothing: found in search only.
        assert_eq!(desktop, ["com.raggesilver.BlackBox", "org.gimp.GIMP"]);
        // An app that requires a bigger screen is never offered.
        for id in [
            "app.freelens.Freelens",
            "app.legcord.Legcord",
            "codes.loers.Karlender",
        ] {
            assert!(!apps.iter().any(|a| a.id == id), "{id}");
        }
    }

    #[test]
    fn a_bigger_recommended_screen_is_not_phone_first() {
        // RustConn's: fits and expects touch, but recommends 768 px.
        let xml = r#"<components><component type="desktop-application"><id>io.github.totoshko88.RustConn</id>
            <requires><display_length>360</display_length></requires>
            <recommends><display_length>768</display_length><control>touch</control></recommends>
            </component></components>"#;
        let apps = fitting(xml.as_bytes()).unwrap();
        assert_eq!(apps.len(), 1);
        assert!(!apps[0].phone_first);
    }

    #[test]
    fn display_lengths() {
        assert_eq!(admits_phone("", "", "360"), Some(true));
        assert_eq!(admits_phone("ge", "shortest", "300"), Some(true));
        assert_eq!(admits_phone("ge", "", "768"), Some(false));
        assert_eq!(admits_phone("gt", "", "360"), Some(false));
        assert_eq!(admits_phone("le", "", "1200"), Some(true));
        assert_eq!(admits_phone("le", "", "500"), Some(false));
        assert_eq!(admits_phone("ge", "longest", "360"), None);
        assert_eq!(admits_phone("ge", "", "small"), Some(true));
        assert_eq!(admits_phone("ge", "", "medium"), Some(false));
        assert_eq!(admits_phone("ge", "", "wide"), None);
    }

    #[test]
    fn form_factor_alone_and_a_veto() {
        let xml = r#"<components>
          <component type="desktop-application"><id>org.example.Mobile.desktop</id>
            <custom><value key="Purism::form_factor">workstation;mobile</value></custom></component>
          <component type="desktop-application"><id>org.example.Big</id>
            <requires><display_length>1024</display_length></requires>
            <recommends><display_length compare="le">2000</display_length><control>touch</control></recommends>
            <custom><value key="Purism::form_factor">mobile</value></custom></component>
          <component type="runtime"><id>org.example.Runtime</id>
            <custom><value key="Purism::form_factor">mobile</value></custom></component>
          <component type="desktop-application"><id>org.example.Nested</id>
            <provides><id>org.example.Other</id></provides>
            <recommends><display_length>360</display_length><control>touch</control></recommends></component>
        </components>"#;
        assert_eq!(
            phone_apps(xml.as_bytes()).unwrap(),
            ["org.example.Mobile", "org.example.Nested"]
        );
    }

    /// `MARATHON_APPSTREAM=<Flathub appstream.xml.gz> cargo test -- --ignored`
    #[test]
    #[ignore = "needs Flathub's catalogue"]
    #[allow(clippy::print_stderr, reason = "a measurement")]
    fn whole_catalogue() {
        let path = PathBuf::from(std::env::var_os("MARATHON_APPSTREAM").unwrap());
        let start = std::time::Instant::now();
        let apps = read_catalogue(&path).unwrap();
        let fit = apps.iter().filter(|a| !a.desktop_only).count();
        eprintln!(
            "{fit} phone apps of {} in {:?}",
            apps.len(),
            start.elapsed()
        );
        assert!(fit > 100);
    }

    #[test]
    fn keeps_the_details_reef_shows() {
        let xml = r#"<components>
          <component type="desktop-application">
            <id>org.example.Notes.desktop</id>
            <name>Notes</name>
            <name xml:lang="de">Notizen</name>
            <summary>Write things down</summary>
            <description>
              <p>Plain &amp; quick,
                 and short.</p>
              <p xml:lang="de">Schlicht.</p>
              <ul><li>Markdown</li><li>Sync</li></ul>
            </description>
            <developer><name>Example</name></developer>
            <project_license>GPL-3.0-or-later</project_license>
            <url type="bugtracker">https://example.org/bugs</url>
            <url type="homepage">https://example.org</url>
            <icon type="cached" width="64">org.example.Notes64.png</icon>
            <icon type="cached" width="128">org.example.Notes.png</icon>
            <categories><category>Office</category></categories>
            <screenshots><screenshot><image type="thumbnail">https://t.png</image>
              <image type="source">https://s.png</image></screenshot></screenshots>
            <releases><release version="2.1" timestamp="1700000000"/><release version="2.0" timestamp="1"/></releases>
            <custom><value key="Purism::form_factor">mobile</value></custom>
          </component>
        </components>"#;
        let apps = fitting(xml.as_bytes()).unwrap();
        assert_eq!(
            apps,
            [App {
                id: "org.example.Notes".into(),
                name: "Notes".into(),
                summary: "Write things down".into(),
                description: "Plain & quick, and short.\n\n• Markdown\n• Sync".into(),
                categories: vec!["Office".into()],
                developer: "Example".into(),
                license: "GPL-3.0-or-later".into(),
                homepage: "https://example.org".into(),
                icon: "org.example.Notes.png".into(),
                screenshots: vec!["https://s.png".into()],
                version: "2.1".into(),
                released: 1_700_000_000,
                phone_first: true,
                desktop_only: false,
            }]
        );
    }

    #[test]
    fn gzip_catalogue() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("appstream.xml.gz");
        let mut gz = flate2::write::GzEncoder::new(
            File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        gz.write_all(FIXTURE.as_bytes()).unwrap();
        gz.finish().unwrap();
        let apps = read_catalogue(&path).unwrap();
        // Five that fit a phone, two desktop-only for search.
        assert_eq!(apps.iter().filter(|a| !a.desktop_only).count(), 5);
        assert_eq!(apps.len(), 7);
    }
}
