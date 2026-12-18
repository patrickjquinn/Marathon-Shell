//! `CalendarEventsClient`: the synced calendars' events from marathon-davd,
//! read-only, for the Hub's agenda.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QVariant};
use futures_lite::StreamExt;
use zbus::OwnedVariant as OwnedValue;
use zbus::{MatchRule, MessageStream};

use crate::{io, log};

#[cxx_qt::bridge(namespace = "marathon")]
pub mod qobject {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        /// Rows as the Calendar app's events, each with `readOnly`.
        #[qproperty(QList_QVariant, events, READ, NOTIFY)]
        type CalendarEventsClient = super::CalendarEventsClientRust;

        #[qinvokable]
        fn refresh(self: &CalendarEventsClient);
    }

    impl cxx_qt::Threading for CalendarEventsClient {}
    impl cxx_qt::Initialize for CalendarEventsClient {}
}

use qobject::CalendarEventsClient;

type Qt = cxx_qt::CxxQtThread<CalendarEventsClient>;

const BUS: &str = "org.marathonos.Dav";
const PATH: &str = "/org/marathonos/Shell/CalendarEvents";
const INTERFACE: &str = "org.marathonos.Shell.CalendarEvents1";

#[derive(Default)]
pub struct CalendarEventsClientRust {
    events: QList<QVariant>,
}

async fn read(bus: &zbus::Connection, qt: &Qt) {
    let rows = async {
        bus.call_method(Some(BUS), PATH, Some(INTERFACE), "ListEvents", &())
            .await?
            .body()
            .deserialize::<Vec<OwnedValue>>()
    };
    match rows.await {
        Ok(rows) => {
            qt.queue(move |mut obj| {
                obj.as_mut().rust_mut().events = marathon_qt::qlist(&rows);
                obj.events_changed();
            })
            .ok();
        }
        Err(e) => log::warn("CalendarEvents", format_args!("ListEvents: {e}")),
    }
}

impl cxx_qt::Initialize for CalendarEventsClient {
    fn initialize(self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        io::each_session_bus(move |bus| {
            let qt = qt.clone();
            async move {
                let rule = MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .sender(BUS)
                    .interface(INTERFACE)
                    .member("EventsChanged")
                    .build();
                let changes = match rule {
                    Ok(rule) => MessageStream::for_match_rule(rule, &bus, None).await,
                    Err(e) => Err(e),
                };
                let Ok(changes) = changes else {
                    return log::warn("CalendarEvents", "cannot follow the synced calendars");
                };
                crate::ipc::named().await;
                let mut changes = std::pin::pin!(changes);
                loop {
                    read(&bus, &qt).await;
                    if changes.next().await.is_none() {
                        return;
                    }
                }
            }
        });
    }
}

impl CalendarEventsClient {
    fn refresh(&self) {
        let qt = self.qt_thread();
        io::spawn(async move {
            match io::session_bus().await {
                Ok(bus) => read(&bus, &qt).await,
                Err(e) => log::warn("CalendarEvents", e),
            }
        });
    }
}
