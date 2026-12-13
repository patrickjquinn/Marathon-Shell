//! marathon-telephonyd on a private bus, as the apps call it.

#![allow(clippy::unwrap_used, reason = "tests")]

use std::collections::HashMap;

use marathon_rt::testing::PrivateBus;
use zbus::Connection;
use zbus::OwnedVariant as OwnedValue;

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
