//! The back cover: marathon-tohd reads which of The Other Half's covers is
//! on. One that Marathon has an ambience for brings it, until it comes off
//! again or the person picks another; one with a light behind its logo
//! pulses it along with the status LED.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_io::Timer;
use cxx_qt_lib::{QString, QVariant};
use futures_lite::StreamExt as _;
use zbus::fdo::PropertiesProxy;
use zbus::names::InterfaceName;
use zbus::OwnedVariant as OwnedValue;

use crate::settings::{self, asset_url, qobject::Settings};
use crate::{io, log};

/// The covers with an ambience: vendor, product, wallpaper.
const COVERS: [(u16, u16, &str); 1] = [(1, 4, "inari-blue.png")];

/// The ambience of the cover that is on, and the cover's name; both empty
/// with no cover, or one Marathon has no ambience for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Cover {
    wallpaper: &'static str,
    name: String,
}

/// Once known.
static ON: Mutex<Option<Cover>> = Mutex::new(None);

/// Where the look before the cover's is kept, and the wallpaper it brought.
const BEFORE: &str = "cover/before";
const WORN: &str = "cover/worn";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Look {
    wallpaper: String,
    /// The wallpaper file the cover brought; empty with none.
    worn: String,
    /// The wallpaper from before it.
    before: String,
}

/// The look once `cover`'s wallpaper is to be worn, or none is.
fn change(mut look: Look, cover: &str, url: impl Fn(&str) -> String) -> Look {
    if look.worn == cover {
        return look;
    }
    // The person's own pick while the cover was on stays.
    if !look.worn.is_empty() && look.wallpaper == url(&look.worn) {
        look.wallpaper = std::mem::take(&mut look.before);
    }
    look.before = String::new();
    if !cover.is_empty() {
        look.before = std::mem::replace(&mut look.wallpaper, url(cover));
    }
    cover.clone_into(&mut look.worn);
    look
}

/// Puts the cover's look on or takes it off, as the cover and the setting
/// now have it.
pub fn settle(mut settings: Pin<&mut Settings>) {
    let Some(on) = ON.lock().unwrap_or_else(PoisonError::into_inner).clone() else {
        return;
    };
    settings.as_mut().set_cover_name(&QString::from(&on.name));
    let cover = if *settings.follow_cover() {
        on.wallpaper
    } else {
        ""
    };
    let kept = |key: &str| {
        settings
            .get(&QString::from(key), &QVariant::default())
            .value::<QString>()
            .map_or_default(|s| s.to_string())
    };
    let was = Look {
        wallpaper: settings.wallpaper_path().to_string(),
        worn: kept(WORN),
        before: kept(BEFORE),
    };
    let now = change(was.clone(), cover, |file| {
        asset_url(&format!("wallpapers/{file}"))
    });
    if now == was {
        return;
    }
    for (key, value) in [(WORN, &now.worn), (BEFORE, &now.before)] {
        settings.as_mut().set(
            &QString::from(key),
            &QVariant::from(&QString::from(value.as_str())),
        );
    }
    settings.set_wallpaper_path(&QString::from(&now.wallpaper));
}

/// `None` for a cover that could not be read: nothing changes then.
fn cover_of(all: &HashMap<String, OwnedValue>) -> Option<Cover> {
    let flag = |key| all.get(key).and_then(|v| bool::try_from(v).ok());
    if !flag("Attached")? {
        return Some(Cover::default());
    }
    if !flag("Present")? {
        return None;
    }
    let id = |key| all.get(key).and_then(|v| u16::try_from(v).ok());
    let (vendor, product) = (id("VendorId")?, id("ProductId")?);
    let name = all
        .get("ProductName")
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or_default();
    Some(
        COVERS
            .iter()
            .find(|c| (c.0, c.1) == (vendor, product))
            .map_or_default(|c| Cover {
                wallpaper: c.2,
                name: name.to_owned(),
            }),
    )
}

/// The logo's light: the level wanted, and the one the cover shows, once
/// told. None is told while no cover has one.
#[derive(Default)]
struct Logo {
    present: bool,
    want: u8,
    shown: Option<u8>,
}

static LOGO: Mutex<Logo> = Mutex::new(Logo {
    present: false,
    want: 0,
    shown: None,
});

fn logo() -> MutexGuard<'static, Logo> {
    LOGO.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn has_light() -> bool {
    logo().present
}

/// Pulses the cover's logo at `level`; 0 is out.
pub fn light(level: u8) {
    logo().want = level;
    tell();
}

/// Tells the cover, one call at a time, so that the last one wins.
fn tell() {
    static CALLING: async_lock::Mutex<()> = async_lock::Mutex::new(());
    io::spawn(async {
        let _one = CALLING.lock().await;
        let level = {
            let mut logo = logo();
            if !logo.present || logo.shown == Some(logo.want) {
                return;
            }
            logo.shown = Some(logo.want);
            logo.want
        };
        let told = async {
            io::system_bus()
                .await?
                .call_method(Some(TOH), TOH_PATH, Some(TOH_INTERFACE), "Light", &(level,))
                .await
        };
        if let Err(e) = told.await {
            log::warn("cover", format_args!("the logo's light: {e}"));
            logo().shown = None;
        }
    });
}

const TOH: &str = "org.marathonos.Toh";
const TOH_PATH: &str = "/org/marathonos/Toh";
const TOH_INTERFACE: &str = "org.marathonos.Toh1";

async fn follow(bus: zbus::Connection) -> zbus::Result<()> {
    let interface = InterfaceName::from_static_str_unchecked(TOH_INTERFACE);
    let toh = PropertiesProxy::builder(&bus)
        .destination(TOH)
        .path(TOH_PATH)
        .build()
        .await?;
    let mut changes = toh.receive_properties_changed().await?;
    // Phones without a cover connector have no such service.
    let read = async || toh.get_all(interface.clone()).await.ok();
    let mut all = read().await;
    // At start it takes the daemon a moment to read the cover.
    if all.as_ref().and_then(cover_of) == Some(Cover::default()) {
        Timer::after(Duration::from_secs(5)).await;
        all = read().await;
    }
    loop {
        if let Some(on) = all.as_ref().and_then(cover_of) {
            *ON.lock().unwrap_or_else(PoisonError::into_inner) = Some(on);
            settings::with(settle);
        }
        // The one shown is not known of a cover just put on, nor of a shell
        // or a daemon just started.
        let present = all
            .as_ref()
            .is_some_and(|a| a.get("HasLight").and_then(|v| bool::try_from(v).ok()) == Some(true));
        {
            let mut logo = logo();
            if !present || !logo.present {
                logo.shown = None;
            }
            logo.present = present;
        }
        settings::with(move |s| s.set_cover_lit(present));
        tell();
        if changes.next().await.is_none() {
            return Ok(());
        }
        // One signal per property: the rest are on their way.
        Timer::after(Duration::from_millis(50)).await;
        all = read().await;
    }
}

pub fn watch() {
    io::each_system_bus(|bus| async move {
        if let Err(e) = follow(bus).await {
            log::warn("cover", e);
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{change, cover_of, Cover, Look};
    use std::collections::HashMap;
    use zbus::{OwnedVariant as OwnedValue, Variant as Value};

    fn url(file: &str) -> String {
        format!("file:///w/{file}")
    }

    fn own() -> Look {
        Look {
            wallpaper: "file:///w/carbon.svg".into(),
            ..Look::default()
        }
    }

    #[test]
    fn a_cover_brings_its_ambience_and_takes_it_along() {
        let on = change(own(), "inari-blue.png", url);
        assert_eq!(on.wallpaper, url("inari-blue.png"));
        assert_eq!(change(on.clone(), "inari-blue.png", url), on, "a restart");
        assert_eq!(change(on, "", url), own());
        assert_eq!(change(own(), "", url), own());
    }

    #[test]
    fn a_pick_made_with_the_cover_on_stays() {
        let mut on = change(own(), "inari-blue.png", url);
        on.wallpaper = url("dawn.svg");
        assert_eq!(change(on.clone(), "inari-blue.png", url), on);
        assert_eq!(change(on, "", url).wallpaper, url("dawn.svg"));
    }

    #[test]
    fn one_cover_after_another_keeps_the_first_look() {
        let on = change(own(), "inari-blue.png", url);
        let other = change(on, "other.svg", url);
        assert_eq!(other.wallpaper, url("other.svg"));
        assert_eq!(change(other, "", url), own());
    }

    #[test]
    fn a_cover_is_known_by_its_ids() {
        let cover = |attached: bool, present: bool, product: u16| {
            let own = |v: Value<'_>| v.try_to_owned().unwrap();
            let all: HashMap<String, OwnedValue> = HashMap::from([
                ("Attached".into(), own(attached.into())),
                ("Present".into(), own(present.into())),
                ("VendorId".into(), own(1_u16.into())),
                ("ProductId".into(), own(product.into())),
                ("ProductName".into(), own("Inari Blue".into())),
            ]);
            cover_of(&all)
        };
        let inari = Some(Cover {
            wallpaper: "inari-blue.png",
            name: "Inari Blue".into(),
        });
        let none = Some(Cover::default());
        assert_eq!(cover(true, true, 4), inari);
        assert_eq!(cover(true, true, 99), none, "no ambience for it");
        assert_eq!(cover(false, false, 0), none);
        assert_eq!(cover(true, false, 0), None, "it could not be read");
    }
}
