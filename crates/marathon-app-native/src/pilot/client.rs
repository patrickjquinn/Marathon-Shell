//! The app's side of `org.shipwright.Pilot1` (crates/pilotd/src/dbus.rs, the
//! interface table). Each call runs on the caller's thread, which
//! for turns is a worker (see `super`). Structured values stay JSON
//! strings end to end; QML parses them.

use std::time::Duration;

use zbus::{Connection, Proxy};

pub const BUS_NAME: &str = "org.shipwright.Pilot";
pub const PATH: &str = "/org/shipwright/Pilot";
pub const INTERFACE: &str = "org.shipwright.Pilot1";

/// A turn can include several model rounds; D-Bus' default 25 s is short.
/// On the phone a long answer streams for minutes, and pilotd ends a turn
/// that stalls; Stop ends it sooner.
const TURN_TIMEOUT: Duration = Duration::from_mins(10);

/// Every other call, some made on the UI thread: a stalled pilotd fails
/// them in D-Bus' usual time.
const CALL_TIMEOUT: Duration = Duration::from_secs(25);

/// Two connections, as zbus times calls out per connection.
#[derive(Clone)]
pub struct Client {
    conn: Connection,
    turns: Connection,
}

/// A change pilotd announced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Offline(bool),
    LastResponse(String),
    /// Pilot's Events view entry was tapped (`OpenEvents`).
    EventsRequested,
    /// The system-wide gesture asked for the sheet (`ShowSheet`).
    SheetRequested,
    /// The shell's assistant key asked for the sheet, listening (`ListenFor`).
    ListenRequested,
    /// The models on the phone (`ModelState` JSON).
    ModelState(String),
}

/// Why a turn did not reach an answer, as pilotd's error codes put it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub code: &'static str,
    pub text: String,
}

impl Failure {
    pub fn internal(text: impl Into<String>) -> Failure {
        Failure {
            code: "internal",
            text: text.into(),
        }
    }
}

fn failure(e: &zbus::Error) -> Failure {
    match e {
        // Shown on the card: not "I/O error: timed out".
        zbus::Error::InputOutput(io) if io.kind() == std::io::ErrorKind::TimedOut => Failure {
            code: "timeout",
            text: "Pilot took too long to answer.".into(),
        },
        _ => Failure {
            code: "internal",
            text: err(e),
        },
    }
}

fn err(e: &zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(_, Some(msg), _) => msg.clone(),
        zbus::Error::FDO(error) => zbus::DBusError::description(error.as_ref())
            .map_or_else(|| error.to_string(), str::to_owned),
        other => other.to_string(),
    }
}

impl Client {
    /// Connects to the session bus. Calls activate pilotd if it is not
    /// running.
    pub fn connect() -> Result<Client, String> {
        let connect = |timeout| {
            zbus::block_on(
                zbus::connection::Builder::session()
                    .method_timeout(timeout)
                    .build(),
            )
            .map_err(|e| err(&e))
        };
        Ok(Client {
            conn: connect(CALL_TIMEOUT)?,
            turns: connect(TURN_TIMEOUT)?,
        })
    }

    fn proxy(&self) -> Result<Proxy<'static>, String> {
        zbus::block_on(Proxy::new(&self.conn, BUS_NAME, PATH, INTERFACE)).map_err(|e| err(&e))
    }

    fn call<B, R>(&self, method: &str, body: &B) -> Result<R, String>
    where
        B: serde::Serialize + zbus::DynamicType,
        R: for<'d> zbus::wire::DynamicDeserialize<'d>,
    {
        zbus::block_on(self.proxy()?.call(method, body)).map_err(|e| err(&e))
    }

    /// A turn's call: its `TurnResult` JSON, or why there is none.
    fn turn<B>(&self, method: &str, body: &B) -> Result<String, Failure>
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        zbus::block_on(async {
            let proxy = Proxy::new(&self.turns, BUS_NAME, PATH, INTERFACE).await?;
            proxy.call(method, body).await
        })
        .map_err(|e| failure(&e))
    }

    pub fn ask(&self, text: &str, spoken: bool) -> Result<String, Failure> {
        self.turn("Ask", &(text, spoken))
    }

    pub fn confirm(&self, id: &str, approved: bool) -> Result<String, Failure> {
        self.turn("Confirm", &(id, approved))
    }

    pub fn settings(&self) -> Result<String, String> {
        self.call("Settings", &())
    }

    pub fn set_consent(&self, name: &str, on: bool) -> Result<(), String> {
        self.call("SetConsent", &(name, on))
    }

    pub fn open_url(&self, url: &str) -> Result<bool, String> {
        self.call("OpenUrl", &(url,))
    }

    pub fn stop(&self) -> Result<(), String> {
        self.call("Stop", &())
    }

    pub fn clear_conversation(&self) -> Result<(), String> {
        self.call("ClearConversation", &())
    }

    pub fn clear_on_screen(&self) -> Result<(), String> {
        self.call("ClearOnScreen", &())
    }

    pub fn take_launch_request(&self) -> Result<String, String> {
        self.call("TakeLaunchRequest", &())
    }

    pub fn capabilities(&self) -> Result<String, String> {
        self.call("Capabilities", &())
    }

    pub fn memories(&self) -> Result<String, String> {
        self.call("Memories", &())
    }

    pub fn forget(&self, id: i64) -> Result<bool, String> {
        self.call("Forget", &(id,))
    }

    pub fn set_guide(&self, step: &str, done: bool) -> Result<(), String> {
        self.call("SetGuide", &(step, done))
    }

    pub fn set_name(&self, name: &str) -> Result<(), String> {
        self.call("SetName", &(name,))
    }

    /// Tells pilotd the person's locale (`de_DE`).
    pub fn set_locale(&self, name: &str) -> Result<(), String> {
        self.call("SetLocale", &(name,))
    }

    pub fn egress_log(&self, limit: u32) -> Result<String, String> {
        self.call("EgressLog", &(limit,))
    }

    pub fn export(&self) -> Result<String, String> {
        self.call("Export", &())
    }

    pub fn wipe(&self) -> Result<(), String> {
        self.call("Wipe", &())
    }

    /// Bytes of the downloaded speech models.
    pub fn voice_models(&self) -> Result<u64, String> {
        self.call("VoiceModels", &())
    }

    /// Deletes the downloaded speech models; the bytes freed.
    pub fn remove_voice_models(&self) -> Result<u64, String> {
        self.call("RemoveVoiceModels", &())
    }

    /// Triage results for the Events list, newest first; `[]` when this
    /// pilotd has none.
    pub fn triage(&self) -> String {
        self.call::<_, String>("Triage", &(100u32,))
            .unwrap_or_else(|_| "[]".into())
    }

    /// A camera turn: the question and the prepared photo's bytes.
    pub fn look(&self, question: &str, jpeg: &[u8]) -> Result<String, Failure> {
        self.turn("Look", &(question, jpeg))
    }

    /// A push-to-talk turn through pilot-voice; the `TurnResult` JSON.
    pub fn listen(&self) -> Result<String, Failure> {
        self.turn("Listen", &())
    }

    /// Whether pilot-voice is installed; false from a pilotd that does not
    /// say.
    pub fn voice_available(&self) -> bool {
        self.proxy()
            .and_then(|p| zbus::block_on(p.get_property("VoiceAvailable")).map_err(|e| err(&e)))
            .unwrap_or(false)
    }

    /// The models on the phone (`ModelState` JSON); `{}` from a pilotd that
    /// does not say.
    pub fn model_state(&self) -> String {
        self.proxy()
            .and_then(|p| zbus::block_on(p.get_property("ModelState")).map_err(|e| err(&e)))
            .unwrap_or_else(|_| "{}".into())
    }

    /// Starts downloading the models, on mobile data too when
    /// `allow_metered`; the state after.
    pub fn download_models(&self, allow_metered: bool) -> Result<String, String> {
        self.call("DownloadModels", &(allow_metered,))
    }

    pub fn offline(&self) -> Result<bool, String> {
        zbus::block_on(self.proxy()?.get_property("Offline")).map_err(|e| err(&e))
    }

    pub fn last_response(&self) -> Result<String, String> {
        zbus::block_on(self.proxy()?.get_property("LastResponse")).map_err(|e| err(&e))
    }

    pub fn now(&self) -> Result<String, String> {
        self.call("Now", &())
    }

    pub fn warm(&self) -> Result<(), String> {
        self.call("Warm", &())
    }

    pub fn cancel_clock(&self, cookie: u32) -> Result<bool, String> {
        self.call("CancelClock", &(cookie,))
    }

    pub fn extend_timer(&self, cookie: u32, seconds: u32) -> Result<String, String> {
        self.call("ExtendTimer", &(cookie, seconds))
    }

    /// Calls `on_stage` with each `TurnProgress` JSON until the bus
    /// connection ends or `on_stage` returns false.
    pub fn watch_progress(&self, mut on_stage: impl FnMut(String) -> bool) -> Result<(), String> {
        let proxy = self.proxy()?;
        let stages = futures_lite::stream::block_on(
            zbus::block_on(proxy.receive_signal("TurnProgress")).map_err(|e| err(&e))?,
        );
        for m in stages {
            let Ok(stage) = m.body().deserialize::<String>() else {
                continue;
            };
            if !on_stage(stage) {
                break;
            }
        }
        Ok(())
    }

    /// Calls `on_change` for every `Offline` or `LastResponse` change until
    /// the bus connection ends or `on_change` returns false. Not tied to
    /// one sender: a restarted pilotd is a new one.
    pub fn watch(&self, mut on_change: impl FnMut(Change) -> bool) -> Result<(), String> {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.DBus.Properties")
            .member("PropertiesChanged")
            .path(PATH)
            .build()
            .map_err(|e| err(&e))?;
        let changes = futures_lite::stream::block_on(
            zbus::block_on(zbus::MessageStream::for_match_rule(rule, &self.conn, None))
                .map_err(|e| err(&e))?,
        );
        for message in changes {
            let Some(signal) = message
                .ok()
                .and_then(zbus::fdo::PropertiesChanged::from_message)
            else {
                continue;
            };
            let Ok(args) = signal.args() else { continue };
            if args.interface_name().as_str() != INTERFACE {
                continue;
            }
            for (name, value) in args.changed_properties() {
                let change = match *name {
                    "Offline" => bool::try_from(value).ok().map(Change::Offline),
                    "LastResponse" => <&str>::try_from(value)
                        .ok()
                        .map(|s| Change::LastResponse(s.to_owned())),
                    "EventsRequested" => Some(Change::EventsRequested),
                    "SheetRequested" => Some(Change::SheetRequested),
                    "ListenRequested" => Some(Change::ListenRequested),
                    "ModelState" => <&str>::try_from(value)
                        .ok()
                        .map(|s| Change::ModelState(s.to_owned())),
                    _ => None,
                };
                if let Some(c) = change {
                    if !on_change(c) {
                        return Ok(());
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_ran_out_of_time_is_a_timeout() {
        let timed_out = zbus::Error::from(std::io::Error::from(std::io::ErrorKind::TimedOut));
        assert_eq!(failure(&timed_out).code, "timeout");
        let refused =
            zbus::Error::from(std::io::Error::from(std::io::ErrorKind::ConnectionRefused));
        assert_eq!(failure(&refused).code, "internal");
        assert_eq!(Failure::internal("x").code, "internal");
    }
}
