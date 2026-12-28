//! `Modem`: the modem's state for the status bar, Quick Settings
//! and the emergency-call affordances, mobile data, network modes and cell
//! broadcasts. One `ModemManager` object cache on the I/O thread: the managed
//! objects give every interface's properties at once, and the modem's
//! `PropertiesChanged` carries each change, so nothing is read again.

use crate::i18n::fl;
use std::collections::HashMap;
use std::pin::Pin;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The least time between two modem views for the UI.
const VIEW_GAP: Duration = Duration::from_millis(250);
/// The least time between two starts of mobile data on registration.
const DATA_RETRY_GAP: Duration = Duration::from_secs(60);
/// How long the radio stays on after an emergency call, for a callback.
const EMERGENCY_HOLD: Duration = Duration::from_mins(5);
/// The longest an emergency call waits for the radio to come on.
const WAKE_TIMEOUT: Duration = Duration::from_secs(30);
/// The phone's own modem software that could not be kept, one part a line
/// (modem, ims, gnss); written before the shell starts (q25-stock-copy).
const FIRMWARE_MISSING: &str = "/run/marathon-modem-firmware-missing";

use async_channel::{Receiver, Sender};
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QStringList, QVariant};
use futures_lite::{future, stream, StreamExt};
use zbus::fdo::{DBusProxy, ObjectManagerProxy, PropertiesProxy};
use zbus::message::Header;
use zbus::message::Type as MessageType;
use zbus::{fdo, MatchRule, MessageStream};
use zbus::{OwnedObjectPath, OwnedVariant as OwnedValue, Variant as Value};

use crate::data_backoff::{self, activation_failed, Backoff};
use crate::ipc::{self, value, State};
use crate::network::{
    new_uuid, DeviceProxy, NmProxy, NmSettingsProxy, SavedConnectionProxy, Settings,
};
use crate::{io, log};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, available, READ, NOTIFY)]
        #[qproperty(bool, modem_available, cxx_name = "modemAvailable", READ, NOTIFY)]
        #[qproperty(bool, modem_enabled, cxx_name = "modemEnabled", READ, NOTIFY)]
        #[qproperty(i32, signal_strength, cxx_name = "signalStrength", READ, NOTIFY)]
        #[qproperty(bool, registered, READ, NOTIFY)]
        #[qproperty(QString, operator_name, cxx_name = "operatorName", READ, NOTIFY)]
        #[qproperty(QString, network_type, cxx_name = "networkType", READ, NOTIFY)]
        #[qproperty(bool, roaming, READ, NOTIFY)]
        #[qproperty(bool, sim_present, cxx_name = "simPresent", READ, NOTIFY)]
        #[qproperty(bool, data_enabled, cxx_name = "dataEnabled", READ, NOTIFY)]
        /// Mobile data is up, not only on its way.
        #[qproperty(bool, data_connected, cxx_name = "dataConnected", READ, NOTIFY)]
        /// Mobile data stopped dialling after failing again and again.
        #[qproperty(bool, data_failed, cxx_name = "dataFailed", READ, NOTIFY)]
        #[qproperty(bool, data_roaming_allowed, cxx_name = "dataRoamingAllowed", READ, WRITE = set_data_roaming_allowed, NOTIFY)]
        #[qproperty(QList_QVariant, supported_modes, cxx_name = "supportedModes", READ, NOTIFY = modes_changed)]
        #[qproperty(u32, current_modes, cxx_name = "allowedModes", READ, NOTIFY)]
        #[qproperty(bool, emergency_only, cxx_name = "emergencyOnly", READ, NOTIFY)]
        #[qproperty(
            QStringList,
            sim_emergency_numbers,
            cxx_name = "simEmergencyNumbers",
            READ,
            NOTIFY
        )]
        /// Cell broadcasts not yet acknowledged, newest last.
        #[qproperty(
            QList_QVariant,
            active_broadcasts,
            cxx_name = "activeBroadcasts",
            READ,
            NOTIFY
        )]
        /// "idle", "dialing", "ringing", "incoming", "active", "held",
        /// "waiting" or "terminated".
        #[qproperty(QString, call_state, cxx_name = "callState", READ, NOTIFY = call_state_changed)]
        #[qproperty(QString, active_number, cxx_name = "activeNumber", READ, NOTIFY = active_number_changed)]
        /// The modem can make calls.
        #[qproperty(bool, has_modem, cxx_name = "hasModem", READ, NOTIFY = modem_changed)]
        /// Every call there is, the one in front first, as JSON:
        /// `[{number, state, incoming, answeredMs}]`.
        #[qproperty(QString, calls, READ, NOTIFY = calls_changed)]
        /// The call's audio: on the loudspeaker; the microphone muted.
        #[qproperty(bool, speakerphone, READ, NOTIFY = call_audio_changed)]
        #[qproperty(bool, call_muted, cxx_name = "callMuted", READ, NOTIFY = call_audio_changed)]
        type Modem = super::ModemRust;

        #[qsignal]
        #[cxx_name = "callsChanged"]
        fn calls_changed(self: Pin<&mut Self>);
        /// Another call comes in while one is up.
        #[qsignal]
        #[cxx_name = "waitingCall"]
        fn waiting_call(self: Pin<&mut Self>, number: &QString);
        /// The modem or the network refused to hold, swap or join.
        #[qsignal]
        #[cxx_name = "callActionFailed"]
        fn call_action_failed(self: Pin<&mut Self>);
        /// Holds the call, takes it back, or swaps it with the one on hold.
        #[qinvokable]
        #[cxx_name = "holdCall"]
        fn hold_call(self: Pin<&mut Modem>);
        /// Answers the waiting call; the one in front ends or goes on hold.
        #[qinvokable]
        #[cxx_name = "answerWaiting"]
        fn answer_waiting(self: Pin<&mut Modem>, end_current: bool);
        #[qinvokable]
        #[cxx_name = "declineWaiting"]
        fn decline_waiting(self: Pin<&mut Modem>);
        /// Joins the call on hold to the one in front.
        #[qinvokable]
        #[cxx_name = "mergeCalls"]
        fn merge_calls(self: &Modem);
        #[qsignal]
        #[cxx_name = "callAudioChanged"]
        fn call_audio_changed(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "setSpeakerphone"]
        fn set_speakerphone(self: Pin<&mut Modem>, on: bool);
        #[qinvokable]
        #[cxx_name = "setCallMuted"]
        fn set_call_muted(self: Pin<&mut Modem>, muted: bool);

        #[qsignal]
        #[cxx_name = "callStateChanged"]
        fn call_state_changed(self: Pin<&mut Self>, state: &QString);
        #[qsignal]
        #[cxx_name = "activeNumberChanged"]
        fn active_number_changed(self: Pin<&mut Self>, number: &QString);
        #[qsignal]
        #[cxx_name = "modemChanged"]
        fn modem_changed(self: Pin<&mut Self>, has_modem: bool);
        #[qsignal]
        #[cxx_name = "incomingCall"]
        fn incoming_call(self: Pin<&mut Self>, number: &QString);
        #[qsignal]
        #[cxx_name = "callFailed"]
        fn call_failed(self: Pin<&mut Self>, reason: &QString);
        /// `kind`: "incoming", "outgoing", "missed" or "rejected".
        #[qsignal]
        #[cxx_name = "callEnded"]
        fn call_ended(
            self: Pin<&mut Self>,
            number: &QString,
            kind: &QString,
            started_ms: i64,
            duration_seconds: i32,
        );

        #[qinvokable]
        fn dial(self: Pin<&mut Modem>, number: &QString);
        /// Dials after an audit line that lands whatever the modem does.
        #[qinvokable]
        #[cxx_name = "dialEmergency"]
        fn dial_emergency(self: Pin<&mut Modem>, number: &QString);
        #[qinvokable]
        fn answer(self: Pin<&mut Modem>);
        #[qinvokable]
        fn hangup(self: Pin<&mut Modem>);
        #[qinvokable]
        #[cxx_name = "sendDTMF"]
        fn send_dtmf(self: &Modem, digit: &QString);
        #[qinvokable]
        #[cxx_name = "simulateIncomingCall"]
        fn simulate_incoming_call(self: Pin<&mut Modem>, number: &QString);
        #[qinvokable]
        #[cxx_name = "simulateCallStateChange"]
        fn simulate_call_state_change(self: Pin<&mut Modem>, state: &QString);

        #[qsignal]
        #[cxx_name = "modesChanged"]
        fn modes_changed(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "broadcastReceived"]
        fn broadcast_received(self: Pin<&mut Self>, broadcast: &QMap_QString_QVariant);

        #[cxx_name = "setDataRoamingAllowed"]
        fn set_data_roaming_allowed(self: Pin<&mut Modem>, allowed: bool);
        #[qinvokable]
        fn enable(self: &Modem);
        #[qinvokable]
        fn disable(self: &Modem);
        #[qinvokable]
        #[cxx_name = "enableData"]
        fn enable_data(self: Pin<&mut Modem>);
        #[qinvokable]
        #[cxx_name = "disableData"]
        fn disable_data(self: Pin<&mut Modem>);
        /// One of `supportedModes`, each a ModemManager `MMModemMode` mask.
        #[qinvokable]
        #[cxx_name = "setAllowedModes"]
        fn set_allowed_modes(self: &Modem, allowed: u32);
        #[qinvokable]
        fn acknowledge(self: Pin<&mut Modem>, path: &QString);
    }

    impl cxx_qt::Threading for Modem {}
    impl cxx_qt::Initialize for Modem {}
}

use qobject::Modem;

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "the QML properties")]
pub struct ModemRust {
    available: bool,
    modem_available: bool,
    modem_enabled: bool,
    signal_strength: i32,
    registered: bool,
    operator_name: QString,
    network_type: QString,
    roaming: bool,
    sim_present: bool,
    data_enabled: bool,
    data_connected: bool,
    data_failed: bool,
    data_roaming_allowed: bool,
    supported_modes: QList<QVariant>,
    current_modes: u32,
    emergency_only: bool,
    sim_emergency_numbers: QStringList,
    active_broadcasts: QList<QVariant>,
    broadcasts: Vec<Broadcast>,
    call_state: QString,
    active_number: QString,
    has_modem: bool,
    speakerphone: bool,
    call_muted: bool,
    call: Option<String>,
    logged: Option<LoggedCall>,
    /// A second call: waiting, on hold, or joined to the first.
    other: Option<OtherCall>,
    /// The waiting call is being answered: it does not ring as the other ends.
    answering: bool,
    calls: QString,
    actor: Option<Sender<Command>>,
    firmware_missing: Vec<String>,
}

/// The call being logged for the history: who, which way, when.
struct LoggedCall {
    number: String,
    incoming: bool,
    started_ms: i64,
    answered_ms: Option<i64>,
    rejected: bool,
}

/// The call that is not in front.
struct OtherCall {
    path: Option<String>,
    number: String,
    state: String,
    logged: Option<LoggedCall>,
}

/// Whether the other call is the one spoken with now: the modem took it up
/// and left the one in front.
fn changes_places(front: &str, other: &str) -> bool {
    other == "active" && front != "active"
}

/// One call as QML reads it.
fn call_json(number: &str, state: &str, logged: Option<&LoggedCall>) -> serde_json::Value {
    serde_json::json!({
        "number": number,
        "state": state,
        "incoming": logged.is_some_and(|l| l.incoming),
        "answeredMs": logged.and_then(|l| l.answered_ms).unwrap_or(0),
    })
}

/// `ModemManager`'s `MMCallState`; a deleted call (None) is over.
fn state_name(state: Option<u32>) -> &'static str {
    match state {
        None => "idle",
        Some(1) => "dialing",
        Some(2) => "ringing",
        Some(3) => "incoming",
        Some(4) => "active",
        Some(5) => "held",
        Some(6) => "waiting",
        Some(7) => "terminated",
        Some(_) => "unknown",
    }
}

fn over(state: &str) -> bool {
    matches!(state, "idle" | "terminated")
}

impl LoggedCall {
    fn ringing(number: &str) -> Self {
        Self {
            number: number.to_owned(),
            incoming: true,
            started_ms: now_ms(),
            answered_ms: None,
            rejected: false,
        }
    }

    /// Follows a call's state: an outgoing call is logged from its dialing,
    /// answered or not.
    fn track(logged: &mut Option<Self>, state: &str, number: &str, now: i64) {
        if !matches!(state, "dialing" | "ringing" | "active") {
            return;
        }
        let call = logged.get_or_insert_with(|| Self {
            number: number.to_owned(),
            incoming: false,
            started_ms: now,
            answered_ms: None,
            rejected: false,
        });
        if state == "active" {
            call.answered_ms.get_or_insert(now);
        } else {
            call.answered_ms = None;
        }
    }

    fn kind(&self) -> &'static str {
        match (self.incoming, self.answered_ms, self.rejected) {
            (true, None, true) => "rejected",
            (true, None, false) => "missed",
            (true, Some(_), _) => "incoming",
            (false, _, _) => "outgoing",
        }
    }

    fn duration(&self, now: i64) -> i32 {
        self.answered_ms
            .map_or(0, |at| i32::try_from((now - at) / 1000).unwrap_or(0))
    }
}

const SIMULATED_CALL: &str = "/org/freedesktop/ModemManager1/Call/simulate";
const SIMULATED_WAITING: &str = "/org/freedesktop/ModemManager1/Call/simulate_waiting";

fn simulated(path: &str) -> bool {
    path.starts_with(SIMULATED_CALL)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

enum Command {
    Enable(bool),
    Data(bool, bool),
    /// A retry after failed activations, of the backoff's generation.
    DataRetry(u32),
    /// Data roaming allowed: written to the profile at once.
    Roaming(bool),
    Modes(u32),
    Dial(String),
    /// Powers the radio on for an emergency call to the number, then dials it.
    Wake(String),
    /// The emergency hold may have run out.
    HoldOver,
    Call(String, CallAction),
    /// Ends every call the modem has, tracked or not.
    HangupAll,
    /// Active calls on hold, or ended with `true`; then the waiting call, or
    /// else the one on hold, is taken up.
    Next(bool),
    Inhibit(bool),
}

enum CallAction {
    Accept,
    Hangup,
    /// Hangs up this call and no other.
    End,
    /// Joins this call, on hold, to the active one.
    Join,
    Dtmf(String),
}

/// Sets a property and emits its change signal if it changed.
static QT: std::sync::OnceLock<cxx_qt::CxxQtThread<Modem>> = std::sync::OnceLock::new();

/// Dials, from another of the shell's Rust objects.
pub(crate) fn dial(number: &str) {
    let number = QString::from(number);
    if let Some(qt) = QT.get() {
        qt.queue(move |obj| obj.dial(&number)).ok();
    }
}

impl cxx_qt::Initialize for Modem {
    fn initialize(mut self: Pin<&mut Self>) {
        QT.set(self.qt_thread()).ok();
        let (tx, rx) = async_channel::bounded(16);
        let qt = self.qt_thread();
        io::each_system_bus(move |_| run(qt.clone(), rx.clone()));
        let mut rust = self.as_mut().rust_mut();
        rust.actor = Some(tx);
        rust.call_state = QString::from("idle");
        rust.calls = QString::from("[]");
        rust.firmware_missing = firmware_missing(FIRMWARE_MISSING);
        let push = |obj: Pin<&mut Self>| ipc::signal("Modem", "StateChanged", (state(&obj),));
        self.as_mut().on_modem_available_changed(push).release();
        self.as_mut().on_modem_enabled_changed(push).release();
        self.as_mut().on_sim_present_changed(push).release();
        self.as_mut().on_registered_changed(push).release();
        self.as_mut().on_operator_name_changed(push).release();
        self.as_mut().on_signal_strength_changed(push).release();
        self.as_mut().on_network_type_changed(push).release();
        self.as_mut().on_roaming_changed(push).release();
        self.as_mut().on_data_enabled_changed(push).release();
        self.as_mut().on_data_connected_changed(push).release();
        self.as_mut().on_data_failed_changed(push).release();
        self.as_mut()
            .on_data_roaming_allowed_changed(push)
            .release();
        self.as_mut().on_modes_changed(push).release();
        self.as_mut()
            .on_call_state_changed(|_, s| {
                ipc::signal("Telephony", "CallStateChanged", (s.to_string(),));
            })
            .release();
        self.as_mut()
            .on_incoming_call(|_, n| ipc::signal("Telephony", "IncomingCall", (n.to_string(),)))
            .release();
        self.as_mut()
            .on_calls_changed(|obj| {
                ipc::signal("Telephony", "CallsChanged", (obj.calls.to_string(),));
            })
            .release();
        self.as_mut()
            .on_call_action_failed(|_| ipc::signal("Telephony", "CallActionFailed", ()))
            .release();
        self.as_mut()
            .on_call_failed(|_, r| ipc::signal("Telephony", "CallFailed", (r.to_string(),)))
            .release();
        self.as_mut()
            .on_modem_changed(|_, m| ipc::signal("Telephony", "ModemChanged", (m,)))
            .release();
        self.as_mut()
            .on_active_number_changed(|_, n| {
                ipc::signal("Telephony", "ActiveNumberChanged", (n.to_string(),));
            })
            .release();
        ipc::export(
            "Modem",
            Modem1 {
                qt: self.qt_thread(),
            },
        );
        ipc::export(
            "Telephony",
            Telephony1 {
                qt: self.qt_thread(),
            },
        );
    }
}

impl Modem {
    fn send(&self, command: Command) {
        if !self.modem_available {
            return;
        }
        if let Some(actor) = &self.actor {
            actor.try_send(command).ok();
        }
    }

    fn command(&self, command: Command) {
        if let Some(actor) = &self.actor {
            actor.try_send(command).ok();
        }
    }

    fn dial(self: Pin<&mut Self>, number: &QString) {
        let emergency = is_emergency(&number.to_string());
        self.place(number, emergency);
    }

    fn place(mut self: Pin<&mut Self>, number: &QString, emergency: bool) {
        if number.is_empty() {
            return;
        }
        if !self.has_modem {
            return self.call_failed(&QString::from(fl!("modem-none")));
        }
        // A call that is up goes on hold for the new one; the network has
        // room for two. An emergency call takes the place of either.
        if !over(&self.call_state.to_string()) {
            let front = self.call_state.to_string();
            let room = self.other.is_none() && matches!(front.as_str(), "active" | "held");
            if !room && !emergency {
                return self.call_action_failed();
            }
            self.as_mut().end_other();
            if front == "active" {
                self.command(Command::Next(false));
            }
            let mut front = self.as_mut().take_front();
            if front.state == "active" {
                "held".clone_into(&mut front.state);
            }
            self.as_mut().rust_mut().other = Some(front);
            self.as_mut().rust_mut().call_state = QString::from("idle");
        }
        // The call screen opens at once; ModemManager's call states follow.
        self.as_mut().set_active_number(&number.to_string());
        self.as_mut().set_call_state("dialing");
        let number = number.to_string();
        self.command(if emergency {
            Command::Wake(number)
        } else {
            Command::Dial(number)
        });
    }

    /// Dials once the radio is on, unless the call was given up meanwhile.
    fn dial_woken(&self, number: &str) {
        if self.call_state.to_string() == "dialing"
            && self.call.is_none()
            && self.active_number.to_string() == number
        {
            self.command(Command::Dial(number.to_owned()));
        }
    }

    fn dial_emergency(self: Pin<&mut Self>, number: &QString) {
        log::warn(
            "SECURITY",
            format_args!(
                "Emergency dial: number={number} operator={}",
                self.operator_name
            ),
        );
        self.place(number, true);
    }

    fn answer(mut self: Pin<&mut Self>) {
        let Some(call) = self.call.clone() else {
            return;
        };
        if !simulated(&call) {
            self.command(Command::Call(call, CallAction::Accept));
        }
        self.as_mut().set_call_state("active");
    }

    /// The call shown as answered still rings.
    fn answer_refused(mut self: Pin<&mut Self>, path: &str) {
        if self.call.as_deref() != Some(path) || self.call_state.to_string() != "active" {
            return;
        }
        if let Some(logged) = &mut self.as_mut().rust_mut().logged {
            logged.answered_ms = None;
        }
        self.as_mut().set_call_state("incoming");
        let number = self.active_number.clone();
        self.as_mut().incoming_call(&number);
        self.call_action_failed();
    }

    fn hangup(mut self: Pin<&mut Self>) {
        // Joined calls end together.
        if self.other.as_ref().is_some_and(|o| o.state == "active") {
            self.as_mut().end_other();
        }
        // With no call of ours the modem may still have one: end call ends it.
        let Some(call) = self.call.clone() else {
            self.command(Command::HangupAll);
            self.set_call_state("idle");
            return;
        };
        if self.call_state.to_string() == "incoming" {
            if let Some(logged) = &mut self.as_mut().rust_mut().logged {
                logged.rejected = true;
            }
        }
        if !simulated(&call) {
            let end = if self.other.is_some() {
                CallAction::End
            } else {
                CallAction::Hangup
            };
            self.command(Command::Call(call, end));
        }
        self.set_call_state("idle");
    }

    /// The call in front, taken from its place.
    fn take_front(mut self: Pin<&mut Self>) -> OtherCall {
        let (number, state) = (self.active_number.to_string(), self.call_state.to_string());
        let mut rust = self.as_mut().rust_mut();
        OtherCall {
            path: rust.call.take(),
            number,
            state,
            logged: rust.logged.take(),
        }
    }

    /// Puts a call in front, whose state it keeps.
    fn put_front(mut self: Pin<&mut Self>, call: OtherCall) {
        let state = QString::from(call.state.as_str());
        let mut rust = self.as_mut().rust_mut();
        rust.call = call.path;
        rust.logged = call.logged;
        rust.call_state = state.clone();
        self.as_mut().set_active_number(&call.number);
        self.as_mut().call_state_changed(&state);
        self.show_calls();
    }

    fn show_calls(mut self: Pin<&mut Self>) {
        let front = self.call_state.to_string();
        let mut calls = Vec::new();
        if !over(&front) {
            calls.push(call_json(
                &self.active_number.to_string(),
                &front,
                self.logged.as_ref(),
            ));
        }
        if let Some(other) = &self.other {
            calls.push(call_json(
                &other.number,
                &other.state,
                other.logged.as_ref(),
            ));
        }
        let calls = QString::from(serde_json::Value::from(calls).to_string().as_str());
        if self.calls != calls {
            self.as_mut().rust_mut().calls = calls;
            self.calls_changed();
        }
    }

    fn hold_call(self: Pin<&mut Self>) {
        self.next(false);
    }

    fn answer_waiting(mut self: Pin<&mut Self>, end_current: bool) {
        if self.other.as_ref().is_some_and(|o| o.state == "waiting") {
            self.as_mut().rust_mut().answering = true;
            self.next(end_current);
        }
    }

    fn next(mut self: Pin<&mut Self>, end_current: bool) {
        if !self.call.as_deref().is_some_and(simulated) {
            return self.command(Command::Next(end_current));
        }
        let held = self.call_state.to_string() == "held";
        self.as_mut()
            .set_call_state(if held { "active" } else { "held" });
        if self.other.is_some() {
            self.as_mut().other_changed("active");
            if end_current {
                self.other_over();
            }
        }
    }

    fn decline_waiting(mut self: Pin<&mut Self>) {
        if self.other.as_ref().is_none_or(|o| o.state != "waiting") {
            return;
        }
        if let Some(logged) = self
            .as_mut()
            .rust_mut()
            .other
            .as_mut()
            .and_then(|o| o.logged.as_mut())
        {
            logged.rejected = true;
        }
        self.end_other();
    }

    fn merge_calls(&self) {
        let Some(other) = &self.other else { return };
        let held = if other.state == "held" {
            other.path.clone()
        } else {
            self.call.clone()
        };
        if let Some(held) = held {
            self.command(Command::Call(held, CallAction::Join));
        }
    }

    /// Ends the call that is not in front.
    fn end_other(self: Pin<&mut Self>) {
        if let Some(path) = self.other.as_ref().and_then(|o| o.path.clone()) {
            if !simulated(&path) {
                self.command(Command::Call(path, CallAction::End));
            }
        }
        self.other_over();
    }

    /// The call that is not in front is over: into the history.
    fn other_over(mut self: Pin<&mut Self>) {
        let Some(other) = self.as_mut().rust_mut().other.take() else {
            return;
        };
        if let Some(call) = other.logged {
            self.as_mut().call_ended(
                &QString::from(call.number.as_str()),
                &QString::from(call.kind()),
                call.started_ms,
                call.duration(now_ms()),
            );
        }
        self.show_calls();
    }

    fn other_changed(mut self: Pin<&mut Self>, state: &str) {
        if over(state) {
            return self.other_over();
        }
        let front = self.call_state.to_string();
        if let Some(other) = self.as_mut().rust_mut().other.as_mut() {
            state.clone_into(&mut other.state);
            if state == "active" {
                if let Some(logged) = &mut other.logged {
                    logged.answered_ms.get_or_insert_with(now_ms);
                }
            }
        }
        if changes_places(&front, state) {
            self.as_mut().swap_places();
        }
        self.show_calls();
    }

    fn swap_places(mut self: Pin<&mut Self>) {
        let Some(other) = self.as_mut().rust_mut().other.take() else {
            return;
        };
        let front = self.as_mut().take_front();
        self.as_mut().rust_mut().other = Some(front);
        self.put_front(other);
    }

    fn send_dtmf(&self, digit: &QString) {
        if let (Some(call), true) = (&self.call, self.call_state.to_string() == "active") {
            self.command(Command::Call(
                call.clone(),
                CallAction::Dtmf(digit.to_string()),
            ));
        }
    }

    fn simulate_incoming_call(self: Pin<&mut Self>, number: &QString) {
        let path = if self.call.is_some() {
            SIMULATED_WAITING
        } else {
            SIMULATED_CALL
        };
        self.call_added(path.to_owned(), true, &number.to_string());
    }

    fn simulate_call_state_change(self: Pin<&mut Self>, state: &QString) {
        self.set_call_state(&state.to_string());
    }

    fn set_speakerphone(mut self: Pin<&mut Self>, on: bool) {
        if self.speakerphone != on {
            self.as_mut().rust_mut().speakerphone = on;
            self.as_mut().call_audio_changed();
            route_audio("SetSpeakerphone", on);
        }
    }

    fn set_call_muted(mut self: Pin<&mut Self>, muted: bool) {
        if self.call_muted != muted {
            self.as_mut().rust_mut().call_muted = muted;
            self.as_mut().call_audio_changed();
            route_audio(
                "SetInputMuted",
                muted || crate::privacy::microphone_blocked(),
            );
        }
    }

    fn set_active_number(mut self: Pin<&mut Self>, number: &str) {
        if self.active_number.to_string() != number {
            let number = QString::from(number);
            self.as_mut().rust_mut().active_number = number.clone();
            self.as_mut().active_number_changed(&number);
            self.show_calls();
        }
    }

    /// A call's new state: logged for the history, held against suspend
    /// while it lasts, forgotten when it ends.
    fn set_call_state(mut self: Pin<&mut Self>, state: &str) {
        if self.call_state.to_string() == state {
            return;
        }
        if over(state) && self.other.is_some() {
            return self.front_over();
        }
        let qstate = QString::from(state);
        self.as_mut().rust_mut().call_state = qstate.clone();
        self.as_mut().call_state_changed(&qstate);
        let in_call = matches!(
            state,
            "active"
                | "ringing"
                | "incoming"
                | "dialing"
                | "outgoing"
                | "alerting"
                | "held"
                | "waiting"
        );
        crate::tasks::with(move |t| t.call_active(in_call));
        let ended = matches!(state, "idle" | "terminated");
        if matches!(state, "active" | "dialing" | "incoming") {
            self.command(Command::Inhibit(true));
        } else if ended {
            self.command(Command::Inhibit(false));
        }
        let number = self.active_number.to_string();
        LoggedCall::track(
            &mut self.as_mut().rust_mut().logged,
            state,
            &number,
            now_ms(),
        );
        self.as_mut().show_calls();
        if ended {
            // The next call starts on the earpiece with the microphone open.
            self.as_mut().set_speakerphone(false);
            self.as_mut().set_call_muted(false);
            self.as_mut().rust_mut().call = None;
            self.as_mut().set_active_number("");
            if let Some(call) = self.as_mut().rust_mut().logged.take() {
                self.call_ended(
                    &QString::from(call.number.as_str()),
                    &QString::from(call.kind()),
                    call.started_ms,
                    call.duration(now_ms()),
                );
            }
        }
    }

    /// The call in front is over and there is another: that one comes to the
    /// front, and rings if nobody has answered it.
    fn front_over(mut self: Pin<&mut Self>) {
        let Some(mut next) = self.as_mut().rust_mut().other.take() else {
            return;
        };
        let ended = self.as_mut().take_front();
        let waited = next.state == "waiting";
        if waited {
            "incoming".clone_into(&mut next.state);
        }
        let rings = waited && !self.answering;
        let number = QString::from(next.number.as_str());
        self.as_mut().put_front(next);
        if rings {
            self.as_mut().incoming_call(&number);
        }
        if let Some(call) = ended.logged {
            self.call_ended(
                &QString::from(call.number.as_str()),
                &QString::from(call.kind()),
                call.started_ms,
                call.duration(now_ms()),
            );
        }
    }

    fn call_added(mut self: Pin<&mut Self>, path: String, incoming: bool, number: &str) {
        if incoming && !over(&self.call_state.to_string()) {
            if self.call.as_deref() == Some(path.as_str()) || self.is_other(&path) {
                return;
            }
            let logged = LoggedCall::ringing(number);
            if self.other.is_some() {
                // A third call: there is no room for it.
                self.command(Command::Call(path, CallAction::End));
                return self.call_ended(
                    &QString::from(number),
                    &QString::from(logged.kind()),
                    logged.started_ms,
                    0,
                );
            }
            self.as_mut().rust_mut().answering = false;
            self.as_mut().rust_mut().other = Some(OtherCall {
                path: Some(path),
                number: number.to_owned(),
                state: "waiting".to_owned(),
                logged: Some(logged),
            });
            self.as_mut().show_calls();
            self.waiting_call(&QString::from(number));
        } else if incoming {
            self.as_mut().rust_mut().call = Some(path);
            self.as_mut().rust_mut().logged = Some(LoggedCall::ringing(number));
            self.as_mut().set_active_number(number);
            self.as_mut().incoming_call(&QString::from(number));
            self.set_call_state("incoming");
        } else if self.call.is_none() {
            // An outgoing call is adopted here whenever CreateCall's reply is late.
            self.as_mut().rust_mut().call = Some(path);
            if self.active_number.is_empty() {
                self.as_mut().set_active_number(number);
            }
            self.command(Command::Inhibit(true));
        }
    }

    fn call_number(mut self: Pin<&mut Self>, path: &str, number: &str) {
        if self.is_other(path) {
            if let Some(other) = self.as_mut().rust_mut().other.as_mut() {
                number.clone_into(&mut other.number);
                if let Some(logged) = &mut other.logged {
                    number.clone_into(&mut logged.number);
                }
            }
            self.show_calls();
            return;
        }
        if self.call.as_deref() != Some(path) {
            return;
        }
        if let Some(logged) = self.as_mut().rust_mut().logged.as_mut() {
            number.clone_into(&mut logged.number);
        }
        self.set_active_number(number);
    }

    fn is_other(&self, path: &str) -> bool {
        self.other
            .as_ref()
            .is_some_and(|o| o.path.as_deref() == Some(path))
    }

    fn call_changed(mut self: Pin<&mut Self>, path: &str, state: Option<u32>) {
        let state = state_name(state);
        if self.is_other(path) {
            return self.other_changed(state);
        }
        if self.call.as_deref() != Some(path) {
            return;
        }
        self.as_mut().set_call_state(state);
        // The other may have been taken up before this one's hold was heard of.
        if self
            .other
            .as_ref()
            .is_some_and(|o| changes_places(state, &o.state))
        {
            self.swap_places();
        }
    }

    fn enable(&self) {
        self.send(Command::Enable(true));
    }

    fn disable(&self) {
        self.send(Command::Enable(false));
    }

    // Optimistic: the tile answers at once, the modem's state confirms.
    fn enable_data(mut self: Pin<&mut Self>) {
        self.send(Command::Data(true, self.data_roaming_allowed));
        set!(self, data_enabled, data_enabled_changed, true);
    }

    fn disable_data(mut self: Pin<&mut Self>) {
        self.send(Command::Data(false, false));
        set!(self, data_enabled, data_enabled_changed, false);
    }

    fn set_allowed_modes(&self, allowed: u32) {
        self.send(Command::Modes(allowed));
    }

    fn set_data_roaming_allowed(mut self: Pin<&mut Self>, allowed: bool) {
        set!(
            self,
            data_roaming_allowed,
            data_roaming_allowed_changed,
            allowed
        );
        self.send(Command::Roaming(allowed));
        if !allowed && self.roaming && self.data_enabled {
            self.disable_data();
        }
    }

    fn acknowledge(mut self: Pin<&mut Self>, path: &QString) {
        let path = path.to_string();
        self.as_mut()
            .rust_mut()
            .broadcasts
            .retain(|b| b.path != path);
        self.publish_broadcasts();
    }

    fn apply(mut self: Pin<&mut Self>, view: &View) {
        set!(self, available, available_changed, view.daemon);
        set!(self, modem_available, modem_available_changed, view.modem);
        set!(self, modem_enabled, modem_enabled_changed, view.enabled);
        set!(self, data_enabled, data_enabled_changed, view.data);
        set!(
            self,
            data_connected,
            data_connected_changed,
            view.data_connected
        );
        set!(self, data_failed, data_failed_changed, view.data_failed);
        set!(
            self,
            signal_strength,
            signal_strength_changed,
            view.strength
        );
        set!(self, registered, registered_changed, view.registered);
        set!(self, roaming, roaming_changed, view.roaming);
        // The profile's home-only is written only when data is switched on,
        // so data started at home would keep running once roaming.
        if self.roaming && self.data_enabled && !self.data_roaming_allowed {
            self.as_mut().disable_data();
        }
        set!(self, sim_present, sim_present_changed, view.sim);
        set!(
            self,
            emergency_only,
            emergency_only_changed,
            view.emergency_only
        );
        if self.has_modem != view.voice {
            self.as_mut().rust_mut().has_modem = view.voice;
            self.as_mut().modem_changed(view.voice);
        }
        if !view.operator.is_empty() {
            set!(
                self,
                operator_name,
                operator_name_changed,
                QString::from(view.operator.as_str())
            );
        }
        set!(
            self,
            network_type,
            network_type_changed,
            QString::from(view.network_type)
        );
        let numbers = QStringList::from(
            &view
                .emergency_numbers
                .iter()
                .map(|n| QString::from(n.as_str()))
                .collect::<QList<QString>>(),
        );
        set!(
            self,
            sim_emergency_numbers,
            sim_emergency_numbers_changed,
            numbers
        );
        let modes: QList<QVariant> = view.modes.iter().map(QVariant::from).collect();
        let allowed = view.allowed;
        if self.supported_modes != modes || self.current_modes != allowed {
            let mut rust = self.as_mut().rust_mut();
            rust.supported_modes = modes;
            rust.current_modes = allowed;
            self.as_mut().current_modes_changed();
            self.as_mut().modes_changed();
        }
    }

    fn broadcast(mut self: Pin<&mut Self>, broadcast: Broadcast) {
        self.as_mut().broadcast_received(&broadcast.to_map());
        self.as_mut().rust_mut().broadcasts.push(broadcast);
        self.publish_broadcasts();
    }

    fn broadcast_gone(mut self: Pin<&mut Self>, path: &str) {
        self.as_mut()
            .rust_mut()
            .broadcasts
            .retain(|b| b.path != path);
        self.publish_broadcasts();
    }

    fn publish_broadcasts(mut self: Pin<&mut Self>) {
        let list: QList<QVariant> = self
            .broadcasts
            .iter()
            .map(|b| QVariant::from(&b.to_map()))
            .collect();
        set!(self, active_broadcasts, active_broadcasts_changed, list);
    }
}

fn state(modem: &Modem) -> State {
    let supported = modem
        .supported_modes
        .iter()
        .filter_map(QVariant::value::<u32>)
        .map(OwnedValue::from);
    State::from([
        ("available".to_owned(), value(modem.modem_available)),
        ("enabled".to_owned(), value(modem.modem_enabled)),
        ("simPresent".to_owned(), value(modem.sim_present)),
        ("registered".to_owned(), value(modem.registered)),
        (
            "operatorName".to_owned(),
            value(modem.operator_name.to_string()),
        ),
        ("signalStrength".to_owned(), value(modem.signal_strength)),
        (
            "networkType".to_owned(),
            value(modem.network_type.to_string()),
        ),
        ("roaming".to_owned(), value(modem.roaming)),
        ("dataEnabled".to_owned(), value(modem.data_enabled)),
        ("dataConnected".to_owned(), value(modem.data_connected)),
        ("dataFailed".to_owned(), value(modem.data_failed)),
        (
            "dataRoamingAllowed".to_owned(),
            value(modem.data_roaming_allowed),
        ),
        (
            "supportedModes".to_owned(),
            value(supported.collect::<Vec<_>>()),
        ),
        ("allowedModes".to_owned(), value(modem.current_modes)),
        (
            "firmwareMissing".to_owned(),
            value(modem.firmware_missing.clone()),
        ),
    ])
}

/// The parts of the modem software the file at `path` names as missing.
fn firmware_missing(path: &str) -> Vec<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Clone)]
struct Modem1 {
    qt: cxx_qt::CxxQtThread<Modem>,
}

#[zbus::interface(name = "org.marathonos.Shell.Modem1")]
impl Modem1 {
    async fn get_state(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<State> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, |obj| state(&obj)).await
    }

    async fn enable_data(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, Modem::enable_data).await
    }

    async fn disable_data(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, Modem::disable_data).await
    }

    async fn set_data_roaming_allowed(
        &self,
        allowed: bool,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| obj.set_data_roaming_allowed(allowed)).await
    }

    async fn set_allowed_modes(
        &self,
        allowed: u32,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        ipc::on_gui(&self.qt, move |obj| obj.set_allowed_modes(allowed)).await
    }

    /// The APN data uses now, the one set ("" for automatic), and the
    /// carrier's (name, apn, user, password) for the SIM.
    #[zbus(name = "GetApn")]
    async fn get_apn(
        &self,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<(String, String, Vec<crate::apn::Suggestion>)> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        let bus = io::system_bus()
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok(crate::apn::read(&bus).await)
    }

    /// Whether the network lets a second call through; the SIM's operator
    /// keeps it, so this asks there.
    async fn get_call_waiting(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        ipc::admit(&h, "Modem", &["network", "system"]).await?;
        call_waiting(None)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    async fn set_call_waiting(&self, on: bool, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        ipc::admit(&h, "Modem", &["system"]).await?;
        call_waiting(Some(on))
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok(())
    }

    /// "" for automatic: the carrier's attach APN. Mobile data, if on,
    /// comes up again on it as if switched on.
    #[zbus(name = "SetApn")]
    async fn set_apn(
        &self,
        apn: String,
        user: String,
        password: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        ipc::admit(&h, "Modem", &["system"]).await?;
        let bus = io::system_bus()
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        let on = crate::apn::set(&bus, apn.trim(), &user, &password)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        if on {
            ipc::on_gui(&self.qt, Modem::enable_data).await?;
        }
        Ok(())
    }
}

/// `WirePlumber`'s call routing follows marathon-audiod's speakerphone.
/// The input's mute once the privacy switch moved: muted while it cuts the
/// microphone, else as the call has it.
pub fn reroute_input() {
    let blocked = crate::privacy::microphone_blocked();
    match QT.get() {
        Some(qt) => {
            qt.queue(move |obj| route_audio("SetInputMuted", obj.call_muted || blocked))
                .ok();
        }
        None => route_audio("SetInputMuted", blocked),
    }
}

fn route_audio(method: &'static str, on: bool) {
    io::spawn(async move {
        let routed = async { crate::audio::call(&io::session_bus().await?, method, &(on,)).await };
        if let Err(e) = routed.await {
            log::warn("modem", format_args!("{method}: {e}"));
        }
    });
}

#[derive(Clone)]
struct Telephony1 {
    qt: cxx_qt::CxxQtThread<Modem>,
}

async fn phone(h: &Header<'_>) -> fdo::Result<()> {
    ipc::admit(h, "Telephony", &["telephony", "phone"])
        .await
        .map(drop)
}

/// The simulated calls: an app with only `telephony` could fake a caller.
async fn test_hook(h: &Header<'_>) -> fdo::Result<()> {
    ipc::admit(h, "Telephony", &["system"]).await.map(drop)
}

#[zbus::interface(name = "org.marathonos.Shell.Telephony1")]
impl Telephony1 {
    async fn call_state(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<String> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.call_state.to_string()).await
    }

    async fn has_modem(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.has_modem).await
    }

    async fn active_number(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<String> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.active_number.to_string()).await
    }

    async fn dial(&self, number: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.dial(&QString::from(&number))).await
    }

    async fn answer(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, Modem::answer).await
    }

    async fn hangup(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, Modem::hangup).await
    }

    /// Every call there is, the one in front first, as `calls` in QML.
    async fn calls(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<String> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.calls.to_string()).await
    }

    async fn hold_call(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, Modem::hold_call).await
    }

    async fn answer_waiting(
        &self,
        end_current: bool,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.answer_waiting(end_current)).await
    }

    async fn decline_waiting(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, Modem::decline_waiting).await
    }

    async fn merge_calls(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.merge_calls()).await
    }

    #[zbus(name = "SendDTMF")]
    async fn send_dtmf(&self, digit: String, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.send_dtmf(&QString::from(&digit))).await
    }

    async fn set_speakerphone(&self, on: bool, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.set_speakerphone(on)).await
    }

    async fn set_call_muted(&self, muted: bool, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.set_call_muted(muted)).await
    }

    async fn is_speakerphone_on(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.speakerphone).await
    }

    async fn is_call_muted(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<bool> {
        phone(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.call_muted).await
    }

    async fn simulate_incoming_call(
        &self,
        number: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        test_hook(&h).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.simulate_incoming_call(&QString::from(&number));
        })
        .await
    }

    async fn simulate_call_state_change(
        &self,
        state: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        test_hook(&h).await?;
        ipc::on_gui(&self.qt, move |obj| {
            obj.simulate_call_state_change(&QString::from(&state));
        })
        .await
    }

    /// An emergency call's radio wake without the call, for testing on a phone.
    async fn simulate_emergency_wake(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        test_hook(&h).await?;
        ipc::on_gui(&self.qt, |obj| obj.command(Command::Wake(String::new()))).await
    }
}

/// The modem as the shell shows it.
#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "the QML properties it sets")]
struct View {
    daemon: bool,
    modem: bool,
    enabled: bool,
    data: bool,
    data_connected: bool,
    data_failed: bool,
    strength: i32,
    registered: bool,
    roaming: bool,
    sim: bool,
    voice: bool,
    emergency_only: bool,
    operator: String,
    network_type: &'static str,
    emergency_numbers: Vec<String>,
    modes: Vec<u32>,
    allowed: u32,
}

/// The modem's properties across its interfaces, as `ModemManager` last said.
#[derive(Default)]
struct Snapshot {
    path: Option<OwnedObjectPath>,
    voice: bool,
    sim: Option<OwnedObjectPath>,
    state: i32,
    quality: u32,
    rssi: f64,
    access: u32,
    operator: String,
    registration: u32,
    emergency_only: bool,
    emergency_numbers: Vec<String>,
    supported: Vec<(u32, u32)>,
    current: u32,
    nm_device: Option<OwnedObjectPath>,
    nm_state: u32,
    power: u32,
    failed_reason: u32,
    /// The power state last asked for this modem object.
    power_asked: Option<u32>,
    /// Low power was asked for this modem object.
    radio_off: bool,
    data_retries: Backoff,
}

// ModemManager's MM_MODEM_MODE_CS: calls, not a choice of data mode.
const CIRCUIT_SWITCHED: u32 = 1;
const MODEM_FAILED: i32 = -1;
const MODEM_DISABLED: i32 = 3;
// MM_MODEM_STATE_FAILED_REASON_SIM_MISSING
const SIM_MISSING: u32 = 2;
const POWER_LOW: u32 = 2;
const POWER_ON: u32 = 3;
/// The numbers `ModemManager` lets a modem with no SIM call (3GPP TS 22.101).
const NO_SIM_EMERGENCY: [&str; 8] = ["112", "911", "000", "08", "110", "999", "118", "119"];

fn is_emergency(number: &str) -> bool {
    NO_SIM_EMERGENCY.contains(&number.trim())
}

impl Snapshot {
    fn set(&mut self, name: &str, value: &Value<'_>) {
        let owned = || value.try_to_owned().ok();
        match name {
            "State" => self.state = value.downcast_ref().unwrap_or(self.state),
            "PowerState" => self.power = value.downcast_ref().unwrap_or(self.power),
            "StateFailedReason" => {
                self.failed_reason = value.downcast_ref().unwrap_or(self.failed_reason);
            }
            "Sim" => {
                self.sim = owned()
                    .and_then(|v| OwnedObjectPath::try_from(v).ok())
                    .filter(|p| p.as_str() != "/");
            }
            "SignalQuality" => {
                self.quality = owned()
                    .and_then(|v| <(u32, bool)>::try_from(v).ok())
                    .map_or(self.quality, |q| q.0);
            }
            "Rssi" => self.rssi = value.downcast_ref().unwrap_or(self.rssi),
            "AccessTechnologies" => self.access = value.downcast_ref().unwrap_or(self.access),
            "OperatorName" => {
                self.operator = owned()
                    .and_then(|v| String::try_from(v).ok())
                    .unwrap_or_default();
            }
            "RegistrationState" => {
                self.registration = value.downcast_ref().unwrap_or(self.registration);
            }
            "EmergencyOnly" => {
                self.emergency_only = value.downcast_ref().unwrap_or(self.emergency_only);
            }
            "SupportedModes" => {
                self.supported = owned()
                    .and_then(|v| Vec::try_from(v).ok())
                    .unwrap_or_default();
            }
            "CurrentModes" => {
                self.current = owned()
                    .and_then(|v| <(u32, u32)>::try_from(v).ok())
                    .map_or(self.current, |m| m.0 & !CIRCUIT_SWITCHED);
            }
            _ => {}
        }
    }

    fn sim_missing(&self) -> bool {
        self.state == MODEM_FAILED && self.failed_reason == SIM_MISSING
    }

    /// The power the shell gives the modem: low with no SIM to search a
    /// network for, on for an emergency call and once a SIM is back.
    /// Airplane mode is the user's, and a low power the shell didn't set stays.
    fn sim_power(&self, airplane: bool, emergency: bool, ours: bool) -> Option<u32> {
        if airplane {
            None
        } else if emergency {
            Some(POWER_ON)
        } else if self.sim_missing() {
            Some(POWER_LOW)
        } else {
            ours.then_some(POWER_ON)
        }
    }

    fn nm_changed(&mut self, device: &OwnedObjectPath, state: u32) {
        if self.nm_device.as_ref() == Some(device) {
            self.nm_state = state;
        }
    }

    // Each allowed mask once, widest first.
    fn modes(&self) -> Vec<u32> {
        let mut modes: Vec<u32> = self
            .supported
            .iter()
            .map(|&(allowed, _)| allowed & !CIRCUIT_SWITCHED)
            .collect();
        modes.sort_unstable_by(|a, b| b.cmp(a));
        modes.dedup();
        modes
    }

    // The preferred mode for `allowed`: its fastest, if the modem offers it.
    fn preferred(&self, allowed: u32) -> Option<u32> {
        let choices: Vec<u32> = self
            .supported
            .iter()
            .filter(|(a, _)| a & !CIRCUIT_SWITCHED == allowed)
            .map(|&(_, p)| p)
            .collect();
        let fastest = if allowed == 0 {
            0
        } else {
            1 << allowed.ilog2()
        };
        choices
            .contains(&fastest)
            .then_some(fastest)
            .or_else(|| choices.first().copied())
    }

    fn view(&self, daemon: bool) -> View {
        // ModemManager's states: 6 enabled and up. Data is NetworkManager's
        // device state from prepare (40) to activated (100). 3GPP
        // registration: 1 home, 5 roaming. Signal.Rssi, when something set
        // it up, beats the coarser SignalQuality.
        let strength = if self.rssi == 0.0 {
            i32::try_from(self.quality.min(100)).unwrap_or(0)
        } else {
            #[allow(clippy::cast_possible_truncation, reason = "clamped to 0..=100")]
            let s = ((self.rssi + 100.0) * 2.0).clamp(0.0, 100.0) as i32;
            s
        };
        View {
            daemon,
            modem: self.path.is_some(),
            enabled: self.state >= 6,
            data: (40..=100).contains(&self.nm_state),
            data_connected: self.nm_state == 100,
            data_failed: self.data_retries.stopped(),
            strength,
            registered: matches!(self.registration, 1 | 5),
            roaming: self.registration == 5,
            sim: self.sim.is_some(),
            voice: self.voice,
            emergency_only: self.emergency_only,
            operator: self.operator.clone(),
            network_type: network_type(self.access),
            emergency_numbers: self.emergency_numbers.clone(),
            modes: self.modes(),
            allowed: self.current,
        }
    }
}

fn network_type(access: u32) -> &'static str {
    [
        (0x8000, "5G"),
        (0x4000, "LTE"),
        (0x0600, "HSPA+"),
        (0x0100, "HSPA"),
        (0x0020, "UMTS"),
        (0x0010, "EDGE"),
        (0x0002, "GPRS"),
        (0x0001, "GSM"),
    ]
    .iter()
    .find(|(bit, _)| access & bit != 0)
    .map_or("Unknown", |&(_, name)| name)
}

/// An emergency alert, as the overlay reads it.
struct Broadcast {
    path: String,
    text: String,
    channel: u32,
    fields: [(&'static str, u32); 4],
    received_ms: i64,
}

impl Broadcast {
    fn category(&self) -> &'static str {
        match self.channel {
            4370 => "presidential",
            4371..=4378 | 4380..=4395 => "imminent",
            4379 => "amber",
            4396 => "test",
            4352..=4356 => "ETWS",
            _ => "other",
        }
    }

    fn to_map(&self) -> QMap<QMapPair_QString_QVariant> {
        let mut map = QMap::<QMapPair_QString_QVariant>::default();
        let category = self.category();
        map.insert(
            QString::from("path"),
            QVariant::from(&QString::from(self.path.as_str())),
        );
        map.insert(
            QString::from("text"),
            QVariant::from(&QString::from(self.text.as_str())),
        );
        map.insert(QString::from("channelId"), QVariant::from(&self.channel));
        for (key, value) in self.fields {
            map.insert(QString::from(key), QVariant::from(&value));
        }
        map.insert(
            QString::from("category"),
            QVariant::from(&QString::from(category)),
        );
        map.insert(
            QString::from("nonDismissable"),
            QVariant::from(&matches!(category, "presidential" | "ETWS")),
        );
        map.insert(
            QString::from("receivedMsecsSinceEpoch"),
            QVariant::from(&self.received_ms),
        );
        map
    }
}

const MM: &str = "org.freedesktop.ModemManager1";
const MODEM: &str = "org.freedesktop.ModemManager1.Modem";
const CELL_BROADCAST: &str = "org.freedesktop.ModemManager1.Modem.CellBroadcast";
const VOICE: &str = "org.freedesktop.ModemManager1.Modem.Voice";
const CALL: &str = "org.freedesktop.ModemManager1.Call";
const NM: &str = "org.freedesktop.NetworkManager";

#[zbus::proxy(
    interface = "org.freedesktop.ModemManager1.Modem",
    default_service = "org.freedesktop.ModemManager1"
)]
trait ManagedModem {
    fn enable(&self, enable: bool) -> zbus::Result<()>;
    fn set_current_modes(&self, modes: &(u32, u32)) -> zbus::Result<()>;
    fn set_power_state(&self, state: u32) -> zbus::Result<()>;
}

type Qt = cxx_qt::CxxQtThread<Modem>;

enum Event {
    Command(Command),
    Closed,
    Objects,
    /// `ModemManager` started again: the same modem path, new signals to follow.
    Restarted,
    Changed(HashMap<String, OwnedValue>),
    BroadcastAdded(OwnedObjectPath),
    BroadcastGone(OwnedObjectPath),
    CallAdded(OwnedObjectPath),
    CallChanged(String, Option<u32>),
    /// The caller's number, which can come after the call does.
    CallNumber(String, String),
    NmDevices,
    NmState(OwnedObjectPath, u32),
    /// `NetworkManager`'s WWAN switch, off in airplane mode.
    Wwan(bool),
}

#[allow(
    clippy::too_many_lines,
    reason = "the modem actor keeps its connection and event-loop state in one task"
)]
async fn run(qt: Qt, commands: Receiver<Command>) {
    let Ok(bus) = io::system_bus().await else {
        return;
    };
    let Ok(manager) = ObjectManagerProxy::builder(&bus)
        .destination(MM)
        .path("/org/freedesktop/ModemManager1")
        .build()
        .await
    else {
        return;
    };
    // The modem coming or going, or ModemManager starting: look again.
    let mut objects = stream::empty().boxed();
    if let (Ok(added), Ok(removed)) = (
        manager.receive_interfaces_added().await,
        manager.receive_interfaces_removed().await,
    ) {
        objects = added
            .map(|_| Event::Objects)
            .or(removed.map(|_| Event::Objects))
            .boxed();
    }
    if let Ok(dbus) = DBusProxy::new(&bus).await {
        if let Ok(owners) = dbus.receive_name_owner_changed_with_args(&[(0, MM)]).await {
            objects = objects.or(owners.map(|_| Event::Restarted)).boxed();
        }
    }
    objects = objects.or(nm_events(&bus).await).boxed();
    let shared = commands
        .map(Event::Command)
        .chain(stream::once(Event::Closed))
        .or(objects);
    let mut shared = std::pin::pin!(shared);
    let mut state = Snapshot::default();
    let mut modem_events: Option<stream::Boxed<Event>> = None;
    let mut call_inhibit: Option<zbus::OwnedFd> = None;
    let mut wwan = match NmProxy::new(&bus).await {
        Ok(nm) => nm.wwan_enabled().await.unwrap_or(true),
        Err(_) => true,
    };
    let mut daemon = discover(&bus, &manager, &qt, &mut state, &mut modem_events).await;
    // The UI hears the modem at most every VIEW_GAP: a modem in trouble
    // flips its registration many times a second, and each view re-renders
    // the status bar. A change held back goes out when the gap ends.
    let mut shown: Option<Instant> = None;
    let mut view_held = false;
    let mut was_registered = false;
    let mut data_tried: Option<Instant> = None;
    // The no-SIM low power is the shell's; it outlives the modem object,
    // which ModemManager makes again when a SIM comes.
    let mut sim_low = false;
    // The radio stays on through an emergency call and until this after it.
    let mut emergency: Option<Instant> = None;
    let mut in_call = false;
    loop {
        if !wwan {
            radio_off(&bus, &mut state);
        }
        if emergency.is_some_and(|until| !in_call && Instant::now() >= until) {
            emergency = None;
        }
        follow_sim(&bus, &mut state, !wwan, emergency.is_some(), &mut sim_low);
        let next = async {
            match &mut modem_events {
                Some(own) => future::or(shared.next(), own.next()).await,
                None => shared.next().await,
            }
        };
        let since = |shown: Option<Instant>| shown.map_or(VIEW_GAP, |t| t.elapsed());
        let event = if view_held {
            let wait = VIEW_GAP.saturating_sub(since(shown));
            future::or(async { Some(next.await) }, async {
                async_io::Timer::after(wait).await;
                None
            })
            .await
        } else {
            Some(next.await)
        };
        let Some(event) = event else {
            let view = state.view(daemon);
            qt.queue(move |obj| obj.apply(&view)).ok();
            shown = Some(Instant::now());
            view_held = false;
            continue;
        };
        match event {
            None | Some(Event::Closed) => return,
            Some(Event::Command(Command::Inhibit(hold))) => {
                // A call blocks suspend while it lasts.
                if !hold {
                    call_inhibit = None;
                } else if call_inhibit.is_none() {
                    call_inhibit = inhibit_calls(&bus).await;
                }
                in_call = hold;
                if !hold && emergency.is_some() {
                    emergency = Some(Instant::now() + EMERGENCY_HOLD);
                    hold_over(&qt);
                }
            }
            Some(Event::Command(Command::Wake(number))) => {
                emergency = Some(Instant::now() + EMERGENCY_HOLD);
                hold_over(&qt);
                let dial = {
                    let qt = qt.clone();
                    move || {
                        qt.queue(move |obj| obj.dial_woken(&number)).ok();
                    }
                };
                // Airplane mode is the user's: the call goes as it is.
                let wake = wwan && state.power != POWER_ON;
                match state.path.clone().filter(|_| wake) {
                    Some(path) => {
                        state.power_asked = Some(POWER_ON);
                        set_power(&bus, path, POWER_ON, dial);
                    }
                    None => dial(),
                }
            }
            Some(Event::Command(Command::Data(on, roaming))) => {
                data_retries_reset(&bus, &mut state).await;
                // NetworkManager's device state confirms the toggle as it
                // changes; only a refusal resets it here.
                match mobile_data(&bus, &state, on, roaming).await {
                    Ok(()) => continue,
                    Err(e) => log::warn("modem", e),
                }
            }
            Some(Event::Command(Command::DataRetry(generation))) => {
                if wwan && state.data_retries.due(generation) {
                    if crate::apn::fill_without_attach(&bus).await {
                        log::warn(
                            "modem",
                            "mobile data: no LTE attach PDN, using the carrier's APN",
                        );
                    }
                    if let Err(e) = data_on_register(&bus, &state).await {
                        log::warn("modem", format_args!("mobile data retry: {e}"));
                    }
                }
            }
            Some(Event::Command(command)) => {
                if let Err(e) = act(&bus, &state, command, &qt).await {
                    log::warn("modem", e);
                }
            }
            Some(Event::Objects) => {
                daemon = discover(&bus, &manager, &qt, &mut state, &mut modem_events).await;
            }
            Some(Event::Restarted) => {
                state.path = None;
                daemon = discover(&bus, &manager, &qt, &mut state, &mut modem_events).await;
            }
            Some(Event::NmDevices) => follow_nm(&bus, &mut state).await,
            Some(Event::NmState(path, nm_state)) => {
                let was = state.nm_state;
                state.nm_changed(&path, nm_state);
                if wwan && state.nm_device.as_ref() == Some(&path) {
                    data_attempt(&bus, &qt, &mut state, was, nm_state).await;
                }
            }
            Some(Event::Wwan(on)) => {
                wwan = on;
                if on {
                    state.radio_off = false;
                    data_retries_reset(&bus, &mut state).await;
                }
            }
            Some(Event::Changed(changed)) => {
                let sim = state.sim.clone();
                for (name, value) in &changed {
                    state.set(name, value);
                }
                if state.sim != sim {
                    state.emergency_numbers = emergency_numbers(&bus, state.sim.as_ref()).await;
                }
            }
            Some(Event::BroadcastAdded(path)) => load_broadcast(&bus, &qt, path).await,
            Some(Event::BroadcastGone(path)) => {
                qt.queue(move |obj| obj.broadcast_gone(path.as_str())).ok();
            }
            Some(Event::CallAdded(path)) => {
                // A call object just exported may not answer yet: ask again
                // before taking a ringing call for one of ours.
                let mut props = properties(&bus, &path, CALL).await;
                for _ in 0..5 {
                    if props.contains_key("Direction") {
                        break;
                    }
                    async_io::Timer::after(Duration::from_millis(100)).await;
                    props = properties(&bus, &path, CALL).await;
                }
                let get = |key: &str| props.get(key).and_then(mm_enum);
                // MMCallState: 0 unknown, 3 ringing in, 6 waiting. An incoming
                // call already answered (one ModemManager adopted) doesn't ring.
                let call_state = get("State");
                let incoming = matches!(call_state, Some(3 | 6))
                    || (get("Direction") == Some(1) && matches!(call_state, None | Some(0)));
                log::warn(
                    "modem",
                    format_args!(
                        "call {path} added, incoming {incoming}, {} properties",
                        props.len()
                    ),
                );
                let number = props.get("Number").and_then(text).unwrap_or_default();
                // The state it had before this saw it: a change may have come first.
                let followed = path.to_string();
                qt.queue(move |obj| obj.call_added(path.to_string(), incoming, &number))
                    .ok();
                if let Some(state) = call_state.filter(|s| !matches!(s, 0 | 3 | 6)) {
                    qt.queue(move |obj| obj.call_changed(&followed, Some(state)))
                        .ok();
                }
            }
            Some(Event::CallChanged(path, state)) => {
                qt.queue(move |obj| obj.call_changed(&path, state)).ok();
            }
            Some(Event::CallNumber(path, number)) => {
                qt.queue(move |obj| obj.call_number(&path, &number)).ok();
            }
        }
        let registered = matches!(state.registration, 1 | 5);
        if registered && !was_registered && wwan && !state.data_retries.waiting() {
            // NetworkManager and the shell give up after a few tries; a new
            // registration is a new chance. At most once a minute, for a
            // modem that flaps.
            if data_tried.is_none_or(|t| t.elapsed() >= DATA_RETRY_GAP) {
                data_tried = Some(Instant::now());
                data_retries_reset(&bus, &mut state).await;
                if let Err(e) = data_on_register(&bus, &state).await {
                    log::warn("modem", format_args!("mobile data on registration: {e}"));
                }
            }
        }
        was_registered = registered;
        if since(shown) < VIEW_GAP {
            view_held = true;
            continue;
        }
        let view = state.view(daemon);
        qt.queue(move |obj| obj.apply(&view)).ok();
        shown = Some(Instant::now());
        view_held = false;
    }
}

/// Finds the modem in `ModemManager`'s objects, taking every interface's
/// properties from the same reply; whether `ModemManager` answered.
async fn discover(
    bus: &zbus::Connection,
    manager: &ObjectManagerProxy<'_>,
    qt: &Qt,
    state: &mut Snapshot,
    events: &mut Option<stream::Boxed<Event>>,
) -> bool {
    let Ok(objects) = manager.get_managed_objects().await else {
        *state = Snapshot::default();
        *events = None;
        return false;
    };
    let found = objects
        .into_iter()
        .find(|(_, interfaces)| interfaces.keys().any(|i| i.as_str() == MODEM));
    let Some((path, interfaces)) = found else {
        *state = Snapshot::default();
        *events = None;
        return true;
    };
    if state.path.as_ref() == Some(&path) {
        return true;
    }
    // Listened to before it is read: a property that changed in between, the
    // operator's name as the modem registers, would never be heard of.
    *events = Some(modem_events(bus, path.clone()).await);
    let interfaces = match manager.get_managed_objects().await {
        Ok(mut objects) => objects.remove(&path).unwrap_or(interfaces),
        Err(_) => interfaces,
    };
    let voice = interfaces.keys().any(|i| i.as_str() == VOICE);
    *state = Snapshot {
        path: Some(path.clone()),
        voice,
        ..Snapshot::default()
    };
    for properties in interfaces.values() {
        for (name, value) in properties {
            state.set(name, value);
        }
    }
    state.emergency_numbers = emergency_numbers(bus, state.sim.as_ref()).await;
    follow_nm(bus, state).await;
    if let Err(e) = default_data_on(bus).await {
        log::warn("modem", e);
    }
    if let Some((_, settings)) = gsm_profile(bus).await {
        let allowed = roaming_allowed(&settings);
        qt.queue(move |mut obj| {
            set!(
                obj,
                data_roaming_allowed,
                data_roaming_allowed_changed,
                allowed
            );
        })
        .ok();
    }
    let broadcasts = interfaces
        .iter()
        .find(|(i, _)| i.as_str() == CELL_BROADCAST)
        .and_then(|(_, p)| p.get("CellBroadcasts"))
        .and_then(|v| Vec::<OwnedObjectPath>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    for broadcast in broadcasts {
        load_broadcast(bus, qt, broadcast).await;
    }
    true
}

// NetworkManager's devices coming and going, each one's state, and its
// WWAN switch.
async fn nm_events(bus: &zbus::Connection) -> stream::Boxed<Event> {
    let mut events = stream::empty().boxed();
    if let Ok(nm) = NmProxy::new(bus).await {
        let wwan = nm
            .receive_wwan_enabled_changed()
            .await
            .then(|change| async move { change.get().await.ok().map(Event::Wwan) })
            .filter_map(|event| event);
        events = nm
            .receive_devices_changed()
            .await
            .map(|_| Event::NmDevices)
            .or(wwan)
            .boxed();
    }
    let states = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(NM)
        .interface("org.freedesktop.NetworkManager.Device")
        .member("StateChanged")
        .path_namespace("/org/freedesktop/NetworkManager/Devices");
    if let Some(states) = signals(bus, states).await {
        let states = states.filter_map(|m| {
            let m = m.ok()?;
            let path = OwnedObjectPath::from(m.header().path()?.clone());
            let (state, _, _): (u32, u32, u32) = m.body().deserialize().ok()?;
            Some(Event::NmState(path, state))
        });
        events = events.or(states).boxed();
    }
    events
}

// With WWAN switched off (airplane mode) NetworkManager only disables the
// modem, and ModemManager leaves a disabled modem's radio on. Its enable
// when WWAN is back powers the radio up again.
fn radio_off(bus: &zbus::Connection, state: &mut Snapshot) {
    if state.radio_off || state.state != MODEM_DISABLED || state.power == POWER_LOW {
        return;
    }
    let Some(path) = state.path.clone() else {
        return;
    };
    state.radio_off = true;
    let bus = bus.clone();
    // Off the actor: the modem takes seconds to answer.
    io::spawn(async move {
        let low = async {
            ManagedModemProxy::builder(&bus)
                .path(path)
                .build()
                .await?
                .set_power_state(POWER_LOW)
                .await
        };
        match low.await {
            Ok(()) => log::warn("modem", "radio off: WWAN is switched off"),
            Err(e) => log::warn("modem", format_args!("radio off: {e}")),
        }
    });
}

/// Holds the modem's power where `Snapshot::sim_power` puts it, asking once for each
/// change. `ModemManager` powers a modem on only while disabled or failed.
fn follow_sim(
    bus: &zbus::Connection,
    state: &mut Snapshot,
    airplane: bool,
    emergency: bool,
    sim_low: &mut bool,
) {
    let Some(power) = state.sim_power(airplane, emergency, *sim_low) else {
        return;
    };
    if state.power != power && state.power_asked != Some(power) {
        let Some(path) = state.path.clone() else {
            return;
        };
        if !matches!(state.state, MODEM_FAILED | MODEM_DISABLED) {
            return;
        }
        state.power_asked = Some(power);
        set_power(bus, path, power, || {});
    }
    *sim_low = power == POWER_LOW;
}

/// Asks for a power state off the actor, as the modem takes seconds to
/// answer; `then` runs once it has, or after `WAKE_TIMEOUT`.
fn set_power(
    bus: &zbus::Connection,
    path: OwnedObjectPath,
    power: u32,
    then: impl FnOnce() + Send + 'static,
) {
    let bus = bus.clone();
    io::spawn(async move {
        let set = async {
            ManagedModemProxy::builder(&bus)
                .path(path)
                .build()
                .await?
                .set_power_state(power)
                .await
        };
        let timeout = async {
            async_io::Timer::after(WAKE_TIMEOUT).await;
            None
        };
        match future::or(async { Some(set.await) }, timeout).await {
            Some(Ok(())) => log::warn("modem", format_args!("power state {power}")),
            Some(Err(e)) => log::warn("modem", format_args!("power state {power}: {e}")),
            None => log::warn("modem", format_args!("power state {power}: no answer yet")),
        }
        then();
    });
}

/// Looks again once an emergency hold may have run out.
fn hold_over(qt: &Qt) {
    let qt = qt.clone();
    io::spawn(async move {
        async_io::Timer::after(EMERGENCY_HOLD).await;
        qt.queue(|obj| obj.command(Command::HoldOver)).ok();
    });
}

// NetworkManager's device for the modem, whose udi is the modem's path.
async fn follow_nm(bus: &zbus::Connection, state: &mut Snapshot) {
    state.nm_device = None;
    state.nm_state = 0;
    let (Some(modem), Ok(nm)) = (&state.path, NmProxy::new(bus).await) else {
        return;
    };
    for path in nm.get_devices().await.unwrap_or_default() {
        let Ok(device) = DeviceProxy::builder(bus)
            .path(path.clone())
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
        else {
            continue;
        };
        if device.udi().await.is_ok_and(|udi| udi == modem.as_str()) {
            state.nm_state = device.state().await.unwrap_or(0);
            state.nm_device = Some(path);
            return;
        }
    }
}

// The modem's property changes and its cell broadcasts arriving and going.
async fn modem_events(bus: &zbus::Connection, path: OwnedObjectPath) -> stream::Boxed<Event> {
    let mut events = stream::empty().boxed();
    if let Ok(props) = PropertiesProxy::builder(bus)
        .destination(MM)
        .path(path.clone())
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await
    {
        if let Ok(changes) = props.receive_properties_changed().await {
            events = changes
                .filter_map(|signal| {
                    let args = signal.args().ok()?;
                    let changed = args
                        .changed_properties()
                        .iter()
                        .filter_map(|(k, v)| Some(((*k).to_owned(), v.try_to_owned().ok()?)))
                        .collect();
                    Some(Event::Changed(changed))
                })
                .boxed();
        }
    }
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(MM)
        .interface(CELL_BROADCAST)
        .path(path.clone());
    if let Some(signals) = signals(bus, rule).await {
        let broadcasts = signals.filter_map(|m| {
            let m = m.ok()?;
            match m.header().member()?.as_str() {
                "Added" => {
                    let (path, received): (OwnedObjectPath, bool) = m.body().deserialize().ok()?;
                    received.then_some(Event::BroadcastAdded(path))
                }
                "Deleted" => Some(Event::BroadcastGone(m.body().deserialize().ok()?)),
                _ => None,
            }
        });
        events = events.or(broadcasts).boxed();
    }
    events.or(call_events(bus, path).await).boxed()
}

// Calls arriving on the modem, and every call's state as it changes.
async fn call_events(bus: &zbus::Connection, modem: OwnedObjectPath) -> stream::Boxed<Event> {
    let mut events = stream::empty().boxed();
    let voice = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(MM)
        .interface(VOICE)
        .path(modem);
    if let Some(voice) = signals(bus, voice).await {
        events = voice
            .filter_map(|m| {
                let m = m.ok()?;
                let path: OwnedObjectPath = m.body().deserialize().ok()?;
                match m.header().member()?.as_str() {
                    "CallAdded" => Some(Event::CallAdded(path)),
                    "CallDeleted" => Some(Event::CallChanged(path.to_string(), None)),
                    _ => None,
                }
            })
            .boxed();
    }
    let states = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(MM)
        .interface("org.freedesktop.DBus.Properties")
        .path_namespace("/org/freedesktop/ModemManager1/Call");
    if let Some(states) = signals(bus, states).await {
        let states = states.flat_map(|m| {
            let changes = m.ok().and_then(|m| {
                let path = m.header().path()?.to_string();
                let (interface, changed, _): (String, HashMap<String, OwnedValue>, Vec<String>) =
                    m.body().deserialize().ok()?;
                (interface == CALL).then(|| call_change(&path, &changed))
            });
            stream::iter(changes.unwrap_or_default())
        });
        events = events.or(states).boxed();
    }
    events
}

async fn signals(
    bus: &zbus::Connection,
    rule: zbus::match_rule::Builder<'static>,
) -> Option<MessageStream> {
    MessageStream::for_match_rule(rule.build().ok()?, bus, std::num::NonZeroUsize::new(16))
        .await
        .ok()
}

/// A `ModemManager` enum: int32 on the bus for calls (`MMCallState`,
/// `MMCallDirection`), uint32 elsewhere.
fn text(value: &OwnedValue) -> Option<String> {
    String::try_from(value.try_clone().ok()?).ok()
}

/// A call's changed properties as events: its state, and its number once
/// the network has given it (caller ID can follow the call).
fn call_change(path: &str, changed: &HashMap<String, OwnedValue>) -> Vec<Event> {
    let mut events = Vec::new();
    if let Some(number) = changed
        .get("Number")
        .and_then(text)
        .filter(|n| !n.is_empty())
    {
        events.push(Event::CallNumber(path.to_owned(), number));
    }
    if let Some(state) = changed.get("State").and_then(mm_enum) {
        events.push(Event::CallChanged(path.to_owned(), Some(state)));
    }
    events
}

fn mm_enum(value: &OwnedValue) -> Option<u32> {
    u32::try_from(value).ok().or_else(|| {
        i32::try_from(value)
            .ok()
            .and_then(|v| u32::try_from(v).ok())
    })
}

async fn properties(
    bus: &zbus::Connection,
    path: &OwnedObjectPath,
    interface: &'static str,
) -> HashMap<String, OwnedValue> {
    let props = async {
        let props = PropertiesProxy::builder(bus)
            .destination(MM)
            .path(path.clone());
        let props = props
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await
            .ok()?;
        props
            .get_all(zbus::names::InterfaceName::try_from(interface).ok()?)
            .await
            .ok()
    };
    props.await.unwrap_or_default()
}

// The SIM's EF_ECC list: readable while it is PIN-locked.
async fn emergency_numbers(bus: &zbus::Connection, sim: Option<&OwnedObjectPath>) -> Vec<String> {
    let Some(sim) = sim else { return Vec::new() };
    properties(bus, sim, "org.freedesktop.ModemManager1.Sim")
        .await
        .remove("EmergencyNumbers")
        .and_then(|v| Vec::try_from(v).ok())
        .unwrap_or_default()
}

async fn load_broadcast(bus: &zbus::Connection, qt: &Qt, path: OwnedObjectPath) {
    let props = properties(bus, &path, "org.freedesktop.ModemManager1.CellBroadcast").await;
    let number = |k: &str| {
        props
            .get(k)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0)
    };
    let broadcast = Broadcast {
        text: props
            .get("Text")
            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
            .unwrap_or_default(),
        channel: number("ChannelId"),
        fields: [
            ("messageCode", number("MessageCode")),
            ("updateNumber", number("UpdateNumber")),
            ("serial", number("Serial")),
            ("state", number("State")),
        ],
        received_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0)),
        path: path.to_string(),
    };
    qt.queue(move |obj| obj.broadcast(broadcast)).ok();
}

async fn act(
    bus: &zbus::Connection,
    state: &Snapshot,
    command: Command,
    qt: &Qt,
) -> zbus::Result<()> {
    let Some(path) = state.path.clone() else {
        return Ok(());
    };
    match command {
        Command::Enable(on) => {
            ManagedModemProxy::builder(bus)
                .path(path)
                .build()
                .await?
                .enable(on)
                .await
        }
        Command::Modes(allowed) => match state.preferred(allowed) {
            Some(preferred) => {
                ManagedModemProxy::builder(bus)
                    .path(path)
                    .build()
                    .await?
                    .set_current_modes(&(allowed, preferred))
                    .await
            }
            None => Ok(()),
        },
        Command::Dial(number) => {
            let voice = VoiceProxy::builder(bus).path(path).build().await?;
            let created = voice
                .create_call(HashMap::from([("number", Value::from(number.as_str()))]))
                .await;
            let call = match created {
                Ok(call) => call,
                Err(e) => {
                    let reason = format!("CreateCall: {e}");
                    qt.queue(move |mut obj| {
                        // A call on hold for this one comes back to the front.
                        if obj.call.is_none() && obj.call_state.to_string() == "dialing" {
                            obj.as_mut().set_call_state("idle");
                        }
                        obj.call_failed(&QString::from(reason.as_str()));
                    })
                    .ok();
                    return Err(e);
                }
            };
            let added = call.to_string();
            qt.queue(move |obj| obj.call_added(added, false, &number))
                .ok();
            CallProxy::builder(bus)
                .path(call)
                .build()
                .await?
                .start()
                .await
        }
        Command::Call(call, action) => {
            let call = CallProxy::builder(bus).path(call).build().await?;
            match action {
                CallAction::Accept => {
                    let path = call.inner().path().to_string();
                    let answer = call.accept().await;
                    if answer.is_err() {
                        qt.queue(move |obj| obj.answer_refused(&path)).ok();
                    }
                    answer
                }
                // A call ModemManager already ended may still be up at the modem.
                CallAction::Hangup => match call.hangup().await {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        log::warn("modem", format_args!("hangup: {e}; ending every call"));
                        hangup_all(bus, path).await
                    }
                },
                CallAction::End => call.hangup().await,
                CallAction::Dtmf(digit) => call.send_dtmf(&digit).await,
                CallAction::Join => refused(qt, call.join_multiparty().await),
            }
        }
        Command::HangupAll => hangup_all(bus, path).await,
        Command::Next(end_current) => {
            let voice = VoiceProxy::builder(bus).path(path).build().await?;
            let taken = if end_current {
                voice.hangup_and_accept().await
            } else {
                voice.hold_and_accept().await
            };
            refused(qt, taken)
        }
        Command::Roaming(allowed) => data_roaming(bus, allowed).await,
        Command::Data(..)
        | Command::DataRetry(_)
        | Command::Inhibit(_)
        | Command::Wake(_)
        | Command::HoldOver => Ok(()),
    }
}

/// Tells the person when the modem or the network said no.
fn refused(qt: &Qt, answer: zbus::Result<()>) -> zbus::Result<()> {
    if answer.is_err() {
        qt.queue(|mut obj| {
            obj.as_mut().rust_mut().answering = false;
            obj.call_action_failed();
        })
        .ok();
    }
    answer
}

/// Turns call waiting on or off if told to; whether it is on.
async fn call_waiting(set: Option<bool>) -> zbus::Result<bool> {
    let bus = io::system_bus().await?;
    let objects = ObjectManagerProxy::builder(&bus)
        .destination(MM)
        .path("/org/freedesktop/ModemManager1")
        .build()
        .await?
        .get_managed_objects()
        .await?;
    let (modem, _) = objects
        .into_iter()
        .find(|(_, interfaces)| interfaces.keys().any(|i| i.as_str() == VOICE))
        .ok_or(zbus::Error::InterfaceNotFound)?;
    let voice = VoiceProxy::builder(&bus).path(modem).build().await?;
    if let Some(on) = set {
        voice.call_waiting_setup(on).await?;
        return Ok(on);
    }
    voice.call_waiting_query().await
}

async fn hangup_all(bus: &zbus::Connection, modem: OwnedObjectPath) -> zbus::Result<()> {
    VoiceProxy::builder(bus)
        .path(modem)
        .build()
        .await?
        .hangup_all()
        .await
}

// NetworkManager brings the bearer up through ModemManager and puts its
// addresses and DNS on the ccmni interface. The profile's autoconnect is the
// toggle, so it holds across reboots and modem resets.
async fn mobile_data(
    bus: &zbus::Connection,
    state: &Snapshot,
    on: bool,
    roaming: bool,
) -> zbus::Result<()> {
    let Some(device) = state.nm_device.clone() else {
        return Err(zbus::Error::Failure(
            "NetworkManager has no device for the modem".to_owned(),
        ));
    };
    let nm = NmProxy::new(bus).await?;
    let none = zbus::ObjectPath::from_static_str_unchecked("/");
    if let Some((path, mut settings)) = gsm_profile(bus).await {
        set_data(&mut settings, on, roaming);
        save_profile(bus, &path, &settings).await?;
        if on {
            return nm
                .activate_connection(&path, &device, &none)
                .await
                .map(drop);
        }
    } else if on {
        let uuid = new_uuid();
        return nm
            .add_and_activate_connection(gsm_settings(&uuid, roaming), &device, &none)
            .await
            .map(drop);
    }
    let active = DeviceProxy::builder(bus)
        .path(device)
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?
        .active_connection()
        .await?;
    if active.as_str() == "/" {
        return Ok(());
    }
    nm.deactivate_connection(&active).await
}

/// Counts a failed activation of mobile data and blocks `NetworkManager`
/// from dialling again on its own (see `data_backoff`); the shell then dials
/// after a growing wait, until it stops. A success unblocks it.
async fn data_attempt(bus: &zbus::Connection, qt: &Qt, state: &mut Snapshot, was: u32, now: u32) {
    let Some(device) = state.nm_device.clone() else {
        return;
    };
    if now == 100 {
        data_retries_reset(bus, state).await;
        return;
    }
    if !activation_failed(was, now) {
        return;
    }
    if let Err(e) = data_backoff::set_autoconnect(bus, device, false).await {
        log::warn("modem", format_args!("mobile data autoconnect: {e}"));
    }
    let Some((wait, generation)) = state.data_retries.failed() else {
        log::warn("modem", "mobile data failed again: stopped trying");
        return;
    };
    log::warn(
        "modem",
        format_args!("mobile data failed: trying again in {}s", wait.as_secs()),
    );
    let qt = qt.clone();
    io::spawn(async move {
        async_io::Timer::after(wait).await;
        qt.queue(move |obj| obj.send(Command::DataRetry(generation)))
            .ok();
    });
}

/// Forgets failed activations and lets `NetworkManager` dial again.
async fn data_retries_reset(bus: &zbus::Connection, state: &mut Snapshot) {
    if !state.data_retries.reset() {
        return;
    }
    if let Some(device) = state.nm_device.clone() {
        if let Err(e) = data_backoff::set_autoconnect(bus, device, true).await {
            log::warn("modem", format_args!("mobile data autoconnect: {e}"));
        }
    }
}

/// Brings mobile data up on the modem that just registered, unless it is up
/// already or was switched off.
async fn data_on_register(bus: &zbus::Connection, state: &Snapshot) -> zbus::Result<()> {
    let Some(device) = state.nm_device.clone() else {
        return Ok(());
    };
    if (40..=100).contains(&state.nm_state) {
        return Ok(());
    }
    let Some((path, settings)) = gsm_profile(bus).await else {
        return Ok(());
    };
    let wanted = settings
        .get("connection")
        .and_then(|c| c.get("autoconnect"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(true);
    if !wanted {
        return Ok(());
    }
    let none = zbus::ObjectPath::from_static_str_unchecked("/");
    NmProxy::new(bus)
        .await?
        .activate_connection(&path, &device, &none)
        .await
        .map(drop)
}

type SavedSettings = HashMap<String, HashMap<String, OwnedValue>>;

async fn save_profile(
    bus: &zbus::Connection,
    path: &OwnedObjectPath,
    settings: &SavedSettings,
) -> zbus::Result<()> {
    let settings: Settings<'_> = settings
        .iter()
        .map(|(group, props)| {
            let props = props
                .iter()
                .filter_map(|(k, v)| Some((k.as_str(), Value::try_from(v).ok()?)))
                .collect();
            (group.as_str(), props)
        })
        .collect();
    SavedConnectionProxy::builder(bus)
        .path(path.clone())
        .build()
        .await?
        .update(settings)
        .await
}

/// The profile's `home-only` is the data roaming switch, kept where
/// `NetworkManager` reads it, so it holds across restarts and needs no
/// switching data off and on.
async fn data_roaming(bus: &zbus::Connection, allowed: bool) -> zbus::Result<()> {
    let Some((path, mut settings)) = gsm_profile(bus).await else {
        return Ok(());
    };
    settings
        .entry("gsm".to_owned())
        .or_default()
        .insert("home-only".to_owned(), OwnedValue::from(!allowed));
    save_profile(bus, &path, &settings).await
}

/// `home-only` defaults to false, and `NetworkManager` leaves defaults out.
fn roaming_allowed(settings: &SavedSettings) -> bool {
    settings
        .get("gsm")
        .and_then(|g| g.get("home-only"))
        .and_then(|v| bool::try_from(v).ok())
        != Some(true)
}

// The first saved gsm profile: Marathon's, or one the person made.
pub(crate) async fn gsm_profile(
    bus: &zbus::Connection,
) -> Option<(OwnedObjectPath, SavedSettings)> {
    let paths = NmSettingsProxy::new(bus)
        .await
        .ok()?
        .list_connections()
        .await
        .ok()?;
    for path in paths {
        let Ok(connection) = SavedConnectionProxy::builder(bus)
            .path(path.clone())
            .build()
            .await
        else {
            continue;
        };
        let Ok(mut settings) = connection.get_settings().await else {
            continue;
        };
        let kind = settings
            .get("connection")
            .and_then(|c| c.get("type"))
            .and_then(|t| String::try_from(t.try_clone().ok()?).ok());
        if kind.as_deref() == Some("gsm") {
            // Update replaces the whole profile, secrets too.
            for (group, secrets) in connection.get_secrets("gsm").await.unwrap_or_default() {
                settings.entry(group).or_default().extend(secrets);
            }
            return Some((path, settings));
        }
    }
    None
}

// Mobile data starts on, as on Android: with no gsm profile yet, save one
// for NetworkManager to bring up once the modem registers.
async fn default_data_on(bus: &zbus::Connection) -> zbus::Result<()> {
    if let Some((path, mut settings)) = gsm_profile(bus).await {
        let connection = settings.entry("connection".to_owned()).or_default();
        let retries = connection.remove("autoconnect-retries").is_some();
        if add_check_route(&mut settings) || retries {
            save_profile(bus, &path, &settings).await?;
        }
        return Ok(());
    }
    let uuid = new_uuid();
    NmSettingsProxy::new(bus)
        .await?
        .add_connection(gsm_settings(&uuid, false))
        .await
        .map(drop)
}

// No APN: ModemManager's mtk-ccci plugin then reuses the LTE attach PDN. An
// APN set on the profile later takes its place.
fn gsm_settings(uuid: &str, roaming: bool) -> Settings<'_> {
    HashMap::from([
        (
            "connection",
            HashMap::from([
                ("type", Value::from("gsm")),
                ("uuid", Value::from(uuid)),
                ("id", Value::from("Mobile data")),
                ("autoconnect", Value::from(true)),
            ]),
        ),
        ("gsm", HashMap::from([("home-only", Value::from(!roaming))])),
        (
            "ipv4",
            HashMap::from([
                ("method", Value::from("auto")),
                ("route-data", Value::from(vec![check_route()])),
            ]),
        ),
        ("ipv6", HashMap::from([("method", Value::from("auto"))])),
    ])
}

// NetworkManager before 1.60 checks connectivity only on a device with a
// global-scope route. A modem without a gateway (MediaTek's ccmni) has only
// a link-scope default, so mobile data stayed LIMITED, 20000 behind even a
// dead Wi-Fi. A global default that is never chosen lets the check run.
fn check_route() -> HashMap<String, OwnedValue> {
    HashMap::from([
        (
            "dest".to_owned(),
            OwnedValue::from(zbus::Str::from("0.0.0.0")),
        ),
        ("prefix".to_owned(), OwnedValue::from(0u32)),
        ("metric".to_owned(), OwnedValue::from(u32::MAX)),
        ("scope".to_owned(), OwnedValue::from(0u8)),
    ])
}

fn is_check_route(route: &HashMap<String, OwnedValue>) -> bool {
    let u32_of = |key: &str| route.get(key).and_then(|v| u32::try_from(v).ok());
    u32_of("prefix") == Some(0) && u32_of("metric") == Some(u32::MAX)
}

// A profile saved before the route gets it; whether it changed.
fn add_check_route(settings: &mut SavedSettings) -> bool {
    let ipv4 = settings.entry("ipv4".to_owned()).or_default();
    let mut routes: Vec<HashMap<String, OwnedValue>> = ipv4
        .get("route-data")
        .and_then(|v| v.try_clone().ok())
        .and_then(|v| v.try_into().ok())
        .unwrap_or_default();
    if routes.iter().any(is_check_route) {
        return false;
    }
    routes.push(check_route());
    let Ok(data) = OwnedValue::try_from(Value::from(routes)) else {
        return false;
    };
    // route-data replaces the legacy "routes" array.
    ipv4.remove("routes");
    ipv4.insert("route-data".to_owned(), data);
    true
}

fn set_data(settings: &mut SavedSettings, on: bool, roaming: bool) {
    let connection = settings.entry("connection".to_owned()).or_default();
    connection.insert("autoconnect".to_owned(), OwnedValue::from(on));
    // Endless retries dial a modem that fails at once many times a second.
    connection.remove("autoconnect-retries");
    if on {
        settings
            .entry("gsm".to_owned())
            .or_default()
            .insert("home-only".to_owned(), OwnedValue::from(!roaming));
    }
}

async fn inhibit_calls(bus: &zbus::Connection) -> Option<zbus::OwnedFd> {
    let logind = crate::power::LogindProxy::new(bus).await.ok()?;
    match logind
        .inhibit(
            "sleep",
            "marathon-shell",
            "Active call inhibits system suspend",
            "block",
        )
        .await
    {
        Ok(fd) => Some(fd),
        Err(e) => {
            log::warn("modem", format_args!("no call inhibitor: {e}"));
            None
        }
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.ModemManager1.Modem.Voice",
    default_service = "org.freedesktop.ModemManager1"
)]
trait Voice {
    fn create_call(&self, properties: HashMap<&str, Value<'_>>) -> zbus::Result<OwnedObjectPath>;
    fn hangup_all(&self) -> zbus::Result<()>;
    fn hold_and_accept(&self) -> zbus::Result<()>;
    fn hangup_and_accept(&self) -> zbus::Result<()>;
    fn call_waiting_setup(&self, enable: bool) -> zbus::Result<()>;
    fn call_waiting_query(&self) -> zbus::Result<bool>;
}

#[zbus::proxy(
    interface = "org.freedesktop.ModemManager1.Call",
    default_service = "org.freedesktop.ModemManager1"
)]
trait Call {
    fn start(&self) -> zbus::Result<()>;
    fn accept(&self) -> zbus::Result<()>;
    fn hangup(&self) -> zbus::Result<()>;
    fn send_dtmf(&self, dtmf: &str) -> zbus::Result<()>;
    fn join_multiparty(&self) -> zbus::Result<()>;
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::{
        add_check_route, call_change, call_json, changes_places, firmware_missing, gsm_settings,
        is_check_route, is_emergency, mm_enum, network_type, set_data, state_name, Event,
        LoggedCall, SavedSettings, Snapshot, POWER_LOW, POWER_ON,
    };

    #[test]
    fn missing_modem_software_is_read_a_part_a_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing");
        let path = path.to_str().unwrap();
        assert!(
            firmware_missing(path).is_empty(),
            "no file: nothing missing"
        );
        std::fs::write(path, "ims\ngnss\n\n").unwrap();
        assert_eq!(firmware_missing(path), ["ims", "gnss"]);
    }

    #[test]
    fn a_callers_number_that_comes_after_the_call_is_taken() {
        use std::collections::HashMap;
        let changed =
            |key: &str, value: zbus::Variant<'_>| -> HashMap<String, zbus::OwnedVariant> {
                zbus::OwnedVariant::try_from(value)
                    .ok()
                    .map(|v| (key.to_owned(), v))
                    .into_iter()
                    .collect()
            };
        let events = call_change("/c/1", &changed("Number", zbus::Variant::from("+15550100")));
        assert!(
            matches!(&events[..], [Event::CallNumber(p, n)] if p == "/c/1" && n == "+15550100")
        );
        let events = call_change("/c/1", &changed("State", zbus::Variant::from(4_i32)));
        assert!(matches!(&events[..], [Event::CallChanged(_, Some(4))]));
        let events = call_change("/c/1", &changed("Number", zbus::Variant::from("")));
        assert!(events.is_empty());
    }

    #[test]
    fn an_outgoing_call_is_logged_from_its_dialing_answered_or_not() {
        let mut unanswered = None;
        LoggedCall::track(&mut unanswered, "dialing", "1234", 1_000);
        // ModemManager says "active" for a moment as it dials.
        LoggedCall::track(&mut unanswered, "active", "1234", 1_005);
        LoggedCall::track(&mut unanswered, "dialing", "1234", 1_010);
        LoggedCall::track(&mut unanswered, "ringing", "1234", 3_000);
        assert_eq!(
            unanswered.map(|c| (c.kind(), c.started_ms, c.duration(9_000))),
            Some(("outgoing", 1_000, 0))
        );

        let mut answered = None;
        LoggedCall::track(&mut answered, "dialing", "1234", 1_000);
        LoggedCall::track(&mut answered, "active", "1234", 11_000);
        assert_eq!(
            answered.map(|c| (c.kind(), c.started_ms, c.duration(28_000))),
            Some(("outgoing", 1_000, 17))
        );
    }

    #[test]
    fn the_call_taken_up_comes_to_the_front() {
        assert!(changes_places("held", "active"));
        // The network answers the second before the first's hold is heard of.
        assert!(!changes_places("active", "active"));
        assert!(!changes_places("active", "held"));
        assert!(!changes_places("active", "waiting"));
        assert_eq!(state_name(Some(5)), "held");
        assert_eq!(state_name(None), "idle");
    }

    #[test]
    fn a_call_tells_when_it_was_answered() {
        let mut logged = Some(LoggedCall::ringing("+15550100"));
        assert_eq!(
            call_json("+15550100", "waiting", logged.as_ref())["answeredMs"],
            0
        );
        LoggedCall::track(&mut logged, "active", "+15550100", 5_000);
        let shown = call_json("+15550100", "active", logged.as_ref());
        assert_eq!(shown["answeredMs"], 5_000);
        assert_eq!(shown["incoming"], true);
    }

    #[test]
    fn call_enums_read_as_either_width() {
        // ModemManager sends a call's Direction and State as int32.
        assert_eq!(mm_enum(&zbus::OwnedVariant::from(3_i32)), Some(3));
        assert_eq!(mm_enum(&zbus::OwnedVariant::from(4_u32)), Some(4));
        assert_eq!(mm_enum(&zbus::OwnedVariant::from(-1_i32)), None);
    }
    use zbus::Variant as Value;

    #[test]
    fn the_fastest_access_technology_names_the_network() {
        assert_eq!(network_type(0x4000 | 0x0020), "LTE");
        assert_eq!(network_type(0x0400), "HSPA+");
        assert_eq!(network_type(0), "Unknown");
    }

    #[test]
    fn modes_are_offered_widest_first_with_their_fastest_preferred() {
        // 2G|3G|4G with 4G or 3G preferred, 2G|3G, and 4G only; CS bit set.
        let state = Snapshot {
            supported: vec![(0b1111, 8), (0b1111, 4), (0b0111, 4), (0b1001, 8)],
            ..Snapshot::default()
        };
        assert_eq!(state.modes(), [0b1110, 0b1000, 0b0110]);
        assert_eq!(state.preferred(0b1110), Some(8));
        assert_eq!(state.preferred(0b0110), Some(4));
        assert_eq!(state.preferred(0b0001), None);
    }

    #[test]
    fn rssi_wins_over_signal_quality() {
        let mut state = Snapshot {
            quality: 40,
            ..Snapshot::default()
        };
        assert_eq!(state.view(true).strength, 40);
        state.rssi = -70.0;
        assert_eq!(state.view(true).strength, 60);
    }

    #[test]
    fn mobile_data_is_on_from_prepare_to_activated() {
        let data = |nm_state| {
            Snapshot {
                nm_state,
                ..Snapshot::default()
            }
            .view(true)
            .data
        };
        assert!(!data(30));
        assert!(data(40));
        assert!(data(100));
        assert!(!data(110));
    }

    #[test]
    fn the_modem_state_and_power_state_are_read() {
        let mut state = Snapshot::default();
        state.set("State", &Value::from(3_i32));
        state.set("PowerState", &Value::from(2_u32));
        assert_eq!((state.state, state.power), (3, 2));
        assert!(!state.view(true).enabled);
        state.set("State", &Value::from(6_i32));
        assert!(state.view(true).enabled);
    }

    #[test]
    fn only_a_missing_sim_is_missing() {
        let mut state = Snapshot::default();
        state.set("State", &Value::from(-1_i32));
        state.set("StateFailedReason", &Value::from(2_u32));
        assert!(state.sim_missing());
        // A SIM that errors, or one that is PIN-locked.
        state.set("StateFailedReason", &Value::from(3_u32));
        assert!(!state.sim_missing());
        state.set("State", &Value::from(2_i32));
        state.set("StateFailedReason", &Value::from(0_u32));
        assert!(!state.sim_missing());
    }

    // A modem that failed for want of a SIM, or one disabled with its SIM in.
    fn modem(sim_missing: bool) -> Snapshot {
        Snapshot {
            state: if sim_missing { -1 } else { 3 },
            failed_reason: if sim_missing { 2 } else { 0 },
            ..Snapshot::default()
        }
    }

    #[test]
    fn with_no_sim_the_radio_is_low_until_an_emergency_call() {
        // (airplane, emergency, low power ours)
        assert_eq!(modem(true).sim_power(false, false, false), Some(POWER_LOW));
        assert_eq!(modem(true).sim_power(false, false, true), Some(POWER_LOW));
        assert_eq!(modem(true).sim_power(false, true, true), Some(POWER_ON));
    }

    #[test]
    fn a_sim_coming_back_powers_the_radio_on_if_the_shell_lowered_it() {
        assert_eq!(modem(false).sim_power(false, false, true), Some(POWER_ON));
        assert_eq!(modem(false).sim_power(false, false, false), None);
    }

    #[test]
    fn airplane_mode_is_left_alone() {
        for (missing, emergency, ours) in [
            (true, false, false),
            (true, true, true),
            (false, false, true),
        ] {
            assert_eq!(modem(missing).sim_power(true, emergency, ours), None);
        }
    }

    #[test]
    fn emergency_numbers_are_those_callable_with_no_sim() {
        for number in ["112", "911", " 999 ", "000", "08", "110", "118", "119"] {
            assert!(is_emergency(number), "{number}");
        }
        for number in ["", "1120", "5551234", "+112"] {
            assert!(!is_emergency(number), "{number}");
        }
    }

    #[test]
    fn the_toggle_is_the_profiles_autoconnect() {
        let mut settings = SavedSettings::new();
        let get = |s: &SavedSettings, group: &str, key: &str| bool::try_from(&s[group][key]).ok();
        set_data(&mut settings, true, false);
        assert_eq!(get(&settings, "connection", "autoconnect"), Some(true));
        assert_eq!(get(&settings, "gsm", "home-only"), Some(true));
        set_data(&mut settings, false, false);
        assert_eq!(get(&settings, "connection", "autoconnect"), Some(false));
        assert_eq!(get(&settings, "gsm", "home-only"), Some(true));
    }

    #[test]
    fn mobile_data_has_one_global_route_for_the_connectivity_check() {
        let mut saved = SavedSettings::new();
        assert!(add_check_route(&mut saved));
        assert!(!add_check_route(&mut saved));
        let routes: Vec<std::collections::HashMap<String, zbus::OwnedVariant>> = saved["ipv4"]
            ["route-data"]
            .try_clone()
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(routes.len(), 1);
        assert_eq!(u8::try_from(&routes[0]["scope"]).ok(), Some(0));
        assert!(is_check_route(&routes[0]));
        let new = gsm_settings("uuid", false);
        assert!(new["ipv4"].contains_key("route-data"));
    }

    #[test]
    fn a_new_profile_leaves_the_apn_to_the_modem() {
        let settings = gsm_settings("uuid", true);
        assert_eq!(settings["connection"]["type"], Value::from("gsm"));
        assert_eq!(settings["gsm"]["home-only"], Value::from(false));
        assert!(!settings["gsm"].contains_key("apn"));
    }
}
