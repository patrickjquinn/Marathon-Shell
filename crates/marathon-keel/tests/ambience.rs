//! An app built right after `follow_ambience` has the shell's ambience.
#![allow(clippy::expect_used, reason = "tests")]

use std::sync::Arc;

use marathon_keel::{Ambience, Host};
use marathon_rt::testing::PrivateBus;
use zbus::Variant;

struct Ambience1;

#[zbus::interface(name = "org.marathonos.Shell.Ambience1")]
impl Ambience1 {
    #[allow(clippy::unused_self, reason = "a D-Bus method")]
    fn get_ambience(&self) -> Ambience {
        let reduce = Variant::from(true).try_into().expect("a bool");
        Ambience::from([("/desktop/sailfish/silica/reduce_motion".to_owned(), reduce)])
    }
}

#[test]
fn the_ambience_is_in_the_environment_once_followed() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &bus.address);
    let _shell = futures_lite::future::block_on(async {
        zbus::connection::Builder::address(bus.address.as_str())
            .name("org.marathonos.Shell")
            .serve_at("/org/marathonos/Shell/Ambience", Ambience1)
            .build()
            .await
    })
    .expect("the stand-in shell");
    let host = Host::start(&std::env::temp_dir(), 160, Arc::new(|| {}), Arc::new(|| {}))
        .expect("the host");

    host.follow_ambience();

    let env = host.environment();
    host.close();
    assert!(
        env.contains(&("KEEL_SILICA_REDUCE_MOTION".to_owned(), "true".to_owned())),
        "{env:?}"
    );
}
