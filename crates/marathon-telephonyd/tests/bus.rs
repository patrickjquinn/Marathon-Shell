//! marathon-telephonyd on a private bus, as the apps call it.

#![allow(clippy::unwrap_used, reason = "tests")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use marathon_rt::testing::PrivateBus;
use zbus::object_server::SignalEmitter;
use zbus::Connection;
use zbus::OwnedVariant as OwnedValue;
use zbus::{ObjectPath, OwnedObjectPath};

const BUS: &str = "org.marathonos.Telephony";

async fn call<R: serde::de::DeserializeOwned + zbus::Type>(
    bus: &Connection,
    object: &str,
    method: &str,
    body: &(impl serde::Serialize + zbus::DynamicType),
) -> zbus::Result<R> {
    let path = format!("/org/marathonos/Shell/{object}");
    let interface = format!("org.marathonos.Shell.{object}1");
    bus.call_method(
        Some(BUS),
        path.as_str(),
        Some(interface.as_str()),
        method,
        body,
    )
    .await?
    .body()
    .deserialize()
}

fn text(row: &HashMap<String, OwnedValue>, key: &str) -> String {
    String::try_from(row[key].try_clone().unwrap()).unwrap()
}

fn rows(list: Vec<OwnedValue>) -> Vec<HashMap<String, OwnedValue>> {
    list.into_iter()
        .map(|v| HashMap::try_from(v).unwrap())
        .collect()
}

#[test]
fn texts_and_calls_are_kept_for_permitted_apps() {
    let Some(mut bus) = PrivateBus::start() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    async_io::block_on(async {
        // SimulateIncomingSMS, the test's way in, takes `system`.
        let _shell = bus.shell(&[]).await.unwrap();
        bus.run(env!("CARGO_BIN_EXE_marathon-telephonyd"), home.path(), BUS)
            .await
            .unwrap();
        let app = bus.connect().await.unwrap();

        call::<()>(
            &app,
            "Sms",
            "SimulateIncomingSMS",
            &("+1 415 555 0142", "hello"),
        )
        .await
        .unwrap();
        let threads = rows(call(&app, "Sms", "GetConversations", &()).await.unwrap());
        assert_eq!(threads.len(), 1);
        assert_eq!(text(&threads[0], "id"), "+14155550142");
        assert_eq!(text(&threads[0], "lastMessage"), "hello");
        assert_eq!(text(&threads[0], "contactName"), "");
        assert_eq!(text(&threads[0], "displayNumber"), "+1 415-555-0142");
        assert_eq!(
            call::<String>(&app, "Sms", "FormatNumber", &("+353834700345",))
                .await
                .unwrap(),
            "+353 83 470 0345"
        );
        let messages = rows(
            call(&app, "Sms", "GetMessages", &("+14155550142",))
                .await
                .unwrap(),
        );
        assert_eq!(text(&messages[0], "status"), "received");
        assert!(home
            .path()
            .join("data/Marathon OS/Marathon Shell/messages.db")
            .exists());

        call::<()>(
            &app,
            "CallHistory",
            "AddCall",
            &("+14155550142", "missed", 1_i64, 0_i32),
        )
        .await
        .unwrap();
        let calls = rows(call(&app, "CallHistory", "GetHistory", &()).await.unwrap());
        assert_eq!(
            (text(&calls[0], "type"), text(&calls[0], "contactName")),
            ("missed".to_owned(), "Unknown".to_owned())
        );
        assert!(!call::<bool>(&app, "Sms", "IsMmsAvailable", &())
            .await
            .unwrap());
    });
}

fn denied<T>(r: &zbus::Result<T>) -> bool {
    matches!(r, Err(zbus::Error::FDO(error)) if matches!(**error, zbus::fdo::Error::AccessDenied(_)))
}

#[test]
fn only_system_apps_may_fake_a_text_or_read_mms_settings() {
    let Some(mut bus) = PrivateBus::start() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    async_io::block_on(async {
        let _shell = bus.shell(&["system"]).await.unwrap();
        bus.run(env!("CARGO_BIN_EXE_marathon-telephonyd"), home.path(), BUS)
            .await
            .unwrap();
        let app = bus.connect().await.unwrap();
        let forged = call::<()>(&app, "Sms", "SimulateIncomingSMS", &("+14155550142", "hi")).await;
        assert!(denied(&forged));
        let settings =
            call::<HashMap<String, OwnedValue>>(&app, "Sms", "GetMmsSettings", &()).await;
        assert!(denied(&settings));
        let conversations = rows(call(&app, "Sms", "GetConversations", &()).await.unwrap());
        assert_eq!(conversations, Vec::new());
    });
}

/// `ModemManager`'s object list: one modem, with messaging.
struct Modems;

#[zbus::interface(name = "org.freedesktop.DBus.ObjectManager")]
#[allow(clippy::unused_self, reason = "a D-Bus method")]
impl Modems {
    fn get_managed_objects(
        &self,
    ) -> HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>> {
        let messaging = HashMap::from([(
            "org.freedesktop.ModemManager1.Modem.Messaging".to_owned(),
            HashMap::new(),
        )]);
        HashMap::from([(
            OwnedObjectPath::try_from("/org/freedesktop/ModemManager1/Modem/0").unwrap(),
            messaging,
        )])
    }
}

/// `ModemManager`'s messaging, holding the texts the test gives it.
struct Messaging(Arc<Mutex<Vec<OwnedObjectPath>>>);

#[zbus::interface(name = "org.freedesktop.ModemManager1.Modem.Messaging")]
#[allow(
    clippy::needless_pass_by_value,
    reason = "the method's D-Bus arguments"
)]
impl Messaging {
    fn list(&self) -> Vec<OwnedObjectPath> {
        self.0.lock().unwrap().clone()
    }

    fn delete(&self, path: OwnedObjectPath) {
        self.0.lock().unwrap().retain(|p| *p != path);
    }

    #[zbus(signal)]
    async fn added(
        emitter: &SignalEmitter<'_>,
        path: ObjectPath<'_>,
        received: bool,
    ) -> zbus::Result<()>;
}

/// A text in `ModemManager`.
struct Sms {
    state: u32,
    text: String,
}

#[zbus::interface(name = "org.freedesktop.ModemManager1.Sms")]
#[allow(clippy::unused_self, reason = "D-Bus properties")]
impl Sms {
    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }

    #[zbus(property)]
    fn text(&self) -> String {
        self.text.clone()
    }

    #[zbus(property)]
    fn number(&self) -> String {
        "+14155550142".to_owned()
    }

    #[zbus(property)]
    fn timestamp(&self) -> String {
        "2026-12-13T17:25:33Z".to_owned()
    }
}

/// A stand-in `ModemManager` on the test's bus, and telephonyd using it.
struct Modem {
    mm: Connection,
    texts: Arc<Mutex<Vec<OwnedObjectPath>>>,
    app: Connection,
}

impl Modem {
    async fn start(bus: &mut PrivateBus, home: &std::path::Path, env: &[(&str, &str)]) -> Self {
        let texts = Arc::new(Mutex::new(Vec::new()));
        let mm = zbus::connection::Builder::address(bus.address.as_str())
            .name("org.freedesktop.ModemManager1")
            .serve_at("/org/freedesktop/ModemManager1", Modems)
            .serve_at(
                "/org/freedesktop/ModemManager1/Modem/0",
                Messaging(Arc::clone(&texts)),
            )
            .build()
            .await
            .unwrap();
        let address = bus.address.clone();
        bus.run_with_system_bus(
            env!("CARGO_BIN_EXE_marathon-telephonyd"),
            home,
            BUS,
            &address,
            env,
        )
        .await
        .unwrap();
        let app = bus.connect().await.unwrap();
        Self { mm, texts, app }
    }

    /// A part of a text comes, the first of it: `ModemManager` adds it.
    async fn add(&self, path: &str, state: u32, text: &str) {
        let sms = Sms {
            state,
            text: text.to_owned(),
        };
        self.mm.object_server().at(path, sms).await.unwrap();
        self.texts
            .lock()
            .unwrap()
            .push(OwnedObjectPath::try_from(path).unwrap());
        let modem = self
            .mm
            .object_server()
            .interface::<_, Messaging>("/org/freedesktop/ModemManager1/Modem/0")
            .await
            .unwrap();
        Messaging::added(
            modem.signal_emitter(),
            ObjectPath::try_from(path).unwrap(),
            true,
        )
        .await
        .unwrap();
    }

    /// How many texts are on the modem once none are, or after 10 s:
    /// telephonyd takes a text off the modem after storing it.
    async fn on_modem(&self) -> usize {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let left = self.texts.lock().unwrap().len();
            if left == 0 || Instant::now() > until {
                return left;
            }
            async_io::Timer::after(Duration::from_millis(50)).await;
        }
    }

    async fn messages(&self) -> Vec<HashMap<String, OwnedValue>> {
        rows(
            call(&self.app, "Sms", "GetMessages", &("+14155550142",))
                .await
                .unwrap(),
        )
    }

    /// The stored messages once there are `count`, or after 10 s.
    async fn wait_for(&self, count: usize) -> Vec<HashMap<String, OwnedValue>> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let messages = self.messages().await;
            if messages.len() >= count || Instant::now() > until {
                return messages;
            }
            async_io::Timer::after(Duration::from_millis(100)).await;
        }
    }
}

#[test]
fn a_text_of_several_parts_is_stored_when_its_last_part_comes() {
    let Some(mut bus) = PrivateBus::start() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    async_io::block_on(async {
        let _shell = bus.shell(&[]).await.unwrap();
        let modem = Modem::start(&mut bus, home.path(), &[]).await;

        let path = "/org/freedesktop/ModemManager1/SMS/0";
        modem.add(path, 2, "Marathon ").await;
        async_io::Timer::after(Duration::from_millis(500)).await;
        assert_eq!(modem.messages().await, Vec::new());

        // The last part comes: only the text's state changes.
        let sms = modem
            .mm
            .object_server()
            .interface::<_, Sms>(path)
            .await
            .unwrap();
        {
            let mut sms = sms.get_mut().await;
            sms.text = "Marathon multipart".to_owned();
            sms.state = 3;
        }
        let emitter = sms.signal_emitter();
        let sms = sms.get().await;
        sms.text_changed(emitter).await.unwrap();
        sms.state_changed(emitter).await.unwrap();
        drop(sms);

        // Well before the minute's sweep.
        let messages = modem.wait_for(1).await;
        assert_eq!(messages.len(), 1);
        assert_eq!(text(&messages[0], "text"), "Marathon multipart");
        assert_eq!(text(&messages[0], "status"), "received");
        assert_eq!(modem.on_modem().await, 0);
    });
}

#[test]
fn a_text_whose_last_part_never_comes_is_kept_as_incomplete() {
    let Some(mut bus) = PrivateBus::start() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    async_io::block_on(async {
        let _shell = bus.shell(&[]).await.unwrap();
        let wait = [("MARATHON_SMS_PARTS_WAIT_MS", "2000")];
        let modem = Modem::start(&mut bus, home.path(), &wait).await;

        modem
            .add("/org/freedesktop/ModemManager1/SMS/0", 2, "Marathon ")
            .await;
        // The wait starts when telephonyd sees the text, after this.
        async_io::Timer::after(Duration::from_millis(500)).await;
        assert_eq!(modem.messages().await, Vec::new());
        let messages = modem.wait_for(1).await;
        assert_eq!(messages.len(), 1);
        assert_eq!(text(&messages[0], "text"), "Marathon ");
        assert_eq!(text(&messages[0], "status"), "incomplete");
        assert_eq!(modem.on_modem().await, 0);

        // The missing part comes late, on its own.
        modem
            .add("/org/freedesktop/ModemManager1/SMS/1", 2, "multipart")
            .await;
        let messages = modem.wait_for(2).await;
        assert_eq!(messages.len(), 2);
        let late = messages
            .iter()
            .find(|m| text(m, "text") == "multipart")
            .unwrap();
        assert_eq!(text(late, "status"), "incomplete");
        assert_eq!(modem.on_modem().await, 0);
    });
}

#[test]
fn only_ussd_codes_go_to_the_network_and_only_for_the_phone() {
    let Some(mut bus) = PrivateBus::start() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    async_io::block_on(async {
        let shell = bus.shell(&[]).await.unwrap();
        bus.run(env!("CARGO_BIN_EXE_marathon-telephonyd"), home.path(), BUS)
            .await
            .unwrap();
        let app = bus.connect().await.unwrap();
        let number = call::<(String, bool)>(&app, "Ussd", "Initiate", &("015550100",)).await;
        assert!(
            matches!(&number, Err(zbus::Error::FDO(e)) if matches!(**e, zbus::fdo::Error::InvalidArgs(_)))
        );
        // No ModemManager here: the code fails, and says so.
        let no_modem = call::<(String, bool)>(&app, "Ussd", "Initiate", &("*100#",)).await;
        assert!(
            matches!(&no_modem, Err(zbus::Error::FDO(e)) if matches!(**e, zbus::fdo::Error::Failed(_)))
        );
        drop(shell);
        let _shell = bus.shell(&["telephony", "phone"]).await.unwrap();
        let refused = call::<(String, bool)>(&app, "Ussd", "Initiate", &("*100#",)).await;
        assert!(denied(&refused));
    });
}

#[test]
fn the_own_number_is_unknown_without_a_sim_and_set_by_settings_only() {
    let Some(mut bus) = PrivateBus::start() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    async_io::block_on(async {
        let shell = bus.shell(&[]).await.unwrap();
        bus.run(env!("CARGO_BIN_EXE_marathon-telephonyd"), home.path(), BUS)
            .await
            .unwrap();
        let app = bus.connect().await.unwrap();
        assert_eq!(
            call::<(String, String)>(&app, "OwnNumber", "GetNumber", &())
                .await
                .unwrap(),
            (String::new(), String::new())
        );
        let typo = call::<String>(&app, "OwnNumber", "SetNumber", &("call me",)).await;
        assert!(
            matches!(&typo, Err(zbus::Error::FDO(e)) if matches!(**e, zbus::fdo::Error::InvalidArgs(_)))
        );
        let no_sim = call::<String>(&app, "OwnNumber", "SetNumber", &("+353 1 555 0100",)).await;
        assert!(
            matches!(&no_sim, Err(zbus::Error::FDO(e)) if matches!(**e, zbus::fdo::Error::Failed(_)))
        );
        drop(shell);
        let _shell = bus.shell(&["system"]).await.unwrap();
        let refused = call::<String>(&app, "OwnNumber", "SetNumber", &("+353 1 555 0100",)).await;
        assert!(denied(&refused));
    });
}
