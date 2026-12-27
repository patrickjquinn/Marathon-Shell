//! `AdBlocking` (`MarathonOS.Settings`): marathon-adblockd's settings, which
//! it starts on the first read.

use std::collections::HashMap;
use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use futures_lite::StreamExt;
use marathon_rt::io;
use zbus::{MatchRule, MessageStream, OwnedVariant};

#[cxx_qt::bridge(namespace = "marathon::platform")]
pub mod qobject {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, available, READ, NOTIFY = changed)]
        /// "off", "standard" or "strict".
        #[qproperty(QString, mode, READ, NOTIFY = changed)]
        #[qproperty(i32, domains, READ, NOTIFY = changed)]
        /// When the list in use was downloaded, in seconds since 1970; 0 for none.
        #[qproperty(i64, updated, READ, NOTIFY = changed)]
        #[qproperty(bool, updating, READ, NOTIFY = changed)]
        /// Why the last download failed: "offline", "failed", or "".
        #[qproperty(QString, problem, READ, NOTIFY = changed)]
        /// Sites never blocked, with what is under them.
        #[qproperty(QStringList, sites_allowed, cxx_name = "allowed", READ, NOTIFY = changed)]
        /// Names blocked lately, newest first.
        #[qproperty(QStringList, recent, READ, NOTIFY = changed)]
        type AdBlocking = super::AdBlockingRust;

        #[qsignal]
        fn changed(self: Pin<&mut Self>);
        #[qsignal]
        fn failed(self: Pin<&mut Self>, error: &QString);
        /// `allow()`'s site, as the domain kept.
        #[qsignal]
        #[cxx_name = "siteAllowed"]
        fn site_allowed(self: Pin<&mut Self>, domain: &QString);

        #[qinvokable]
        fn refresh(self: &AdBlocking);
        #[qinvokable]
        #[cxx_name = "setMode"]
        fn set_mode(self: &AdBlocking, mode: &QString);
        /// A domain or a link.
        #[qinvokable]
        fn allow(self: &AdBlocking, site: &QString);
        #[qinvokable]
        fn disallow(self: &AdBlocking, domain: &QString);
        #[qinvokable]
        fn update(self: &AdBlocking);
    }

    impl cxx_qt::Threading for AdBlocking {}
    impl cxx_qt::Initialize for AdBlocking {}
}

use qobject::AdBlocking;

const NAME: &str = "org.marathonos.AdBlock";
const PATH: &str = "/org/marathonos/AdBlock";
const IFACE: &str = "org.marathonos.AdBlock1";

pub struct AdBlockingRust {
    available: bool,
    mode: QString,
    domains: i32,
    updated: i64,
    updating: bool,
    problem: QString,
    sites_allowed: QStringList,
    recent: QStringList,
}

impl Default for AdBlockingRust {
    fn default() -> Self {
        Self {
            available: false,
            mode: QString::from("off"),
            domains: 0,
            updated: 0,
            updating: false,
            problem: QString::default(),
            sites_allowed: QStringList::default(),
            recent: QStringList::default(),
        }
    }
}

type Props = HashMap<String, OwnedVariant>;

async fn call<B: serde::Serialize + zbus::DynamicType>(
    method: &str,
    body: &B,
) -> zbus::Result<zbus::Message> {
    io::system_bus()
        .await?
        .call_method(Some(NAME), PATH, Some(IFACE), method, body)
        .await
}

async fn props() -> zbus::Result<Props> {
    io::system_bus()
        .await?
        .call_method(
            Some(NAME),
            PATH,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &IFACE,
        )
        .await?
        .body()
        .deserialize()
}

fn prop<T: TryFrom<OwnedVariant>>(props: &Props, name: &str) -> Option<T> {
    props
        .get(name)
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| T::try_from(v).ok())
}

fn strings(list: &[String]) -> QStringList {
    let mut out = QStringList::default();
    for s in list {
        out.append(QString::from(s));
    }
    out
}

fn error_text(e: &zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(_, Some(text), _) => text.clone(),
        other => other.to_string(),
    }
}

impl cxx_qt::Initialize for AdBlocking {
    fn initialize(self: Pin<&mut Self>) {
        self.refresh();
        let qt = self.qt_thread();
        io::spawn(async move {
            let Ok(bus) = io::system_bus().await else {
                return;
            };
            let Ok(rule) = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(NAME)
                .path(PATH)
                .interface("org.freedesktop.DBus.Properties")
                .member("PropertiesChanged")
                .build()
            else {
                return;
            };
            let Ok(mut stream) = MessageStream::for_match_rule(rule, &bus, None).await else {
                return;
            };
            while stream.next().await.is_some() {
                qt.queue(|obj| obj.refresh()).ok();
            }
        });
    }
}

impl AdBlocking {
    fn refresh(&self) {
        let qt = self.qt_thread();
        io::spawn(async move {
            let read = props().await;
            qt.queue(move |mut obj| {
                let mut a = obj.as_mut().rust_mut();
                match read {
                    Ok(p) => {
                        a.available = true;
                        a.mode = QString::from(&prop::<String>(&p, "Mode").unwrap_or_default());
                        a.domains = prop::<u32>(&p, "Domains")
                            .and_then(|d| i32::try_from(d).ok())
                            .unwrap_or(0);
                        a.updated = prop(&p, "Updated").unwrap_or(0);
                        a.updating = prop(&p, "Updating").unwrap_or(false);
                        a.problem =
                            QString::from(&prop::<String>(&p, "Problem").unwrap_or_default());
                        a.sites_allowed =
                            strings(&prop::<Vec<String>>(&p, "Allowed").unwrap_or_default());
                        a.recent = strings(&prop::<Vec<String>>(&p, "Recent").unwrap_or_default());
                    }
                    Err(_) => a.available = false,
                }
                obj.changed();
            })
            .ok();
        });
    }

    fn run<B>(&self, method: &'static str, body: B)
    where
        B: serde::Serialize + zbus::DynamicType + Send + Sync + 'static,
    {
        let qt = self.qt_thread();
        io::spawn(async move {
            let reply = call(method, &body).await;
            qt.queue(move |mut obj| match reply {
                Ok(m) => {
                    if method == "Allow" {
                        if let Ok(domain) = m.body().deserialize::<String>() {
                            obj.as_mut().site_allowed(&QString::from(&domain));
                        }
                    }
                    obj.refresh();
                }
                Err(e) => {
                    obj.as_mut().failed(&QString::from(&error_text(&e)));
                    obj.refresh();
                }
            })
            .ok();
        });
    }

    fn set_mode(&self, mode: &QString) {
        self.run("SetMode", (mode.to_string(),));
    }

    fn allow(&self, site: &QString) {
        self.run("Allow", (site.to_string(),));
    }

    fn disallow(&self, domain: &QString) {
        self.run("Disallow", (domain.to_string(),));
    }

    fn update(&self) {
        self.run("Update", ());
    }
}
