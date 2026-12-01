//! `Security`: the shell's Security1, the PIN, authentication, erasing the
//! device and remote connection, for system apps.

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};

use crate::shell::{get, mirror, relay, Service, Update};
use marathon_rt::io;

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
        #[qproperty(i32, auth_mode, cxx_name = "authMode", READ, NOTIFY = state_changed)]
        #[qproperty(bool, has_quick_pin, cxx_name = "hasQuickPIN", READ, NOTIFY = state_changed)]
        #[qproperty(bool, fingerprint_available, cxx_name = "fingerprintAvailable", READ, NOTIFY = state_changed)]
        #[qproperty(bool, has_fingerprint_reader, cxx_name = "hasFingerprintReader", READ, NOTIFY = state_changed)]
        /// fprintd's names, such as "right-index-finger".
        #[qproperty(QStringList, enrolled_fingers, cxx_name = "enrolledFingers", READ, NOTIFY = state_changed)]
        /// Touches an enrolment takes.
        #[qproperty(i32, fingerprint_stages, cxx_name = "fingerprintStages", READ, NOTIFY = state_changed)]
        /// "press" or "swipe".
        #[qproperty(QString, fingerprint_scan_type, cxx_name = "fingerprintScanType", READ, NOTIFY = state_changed)]
        /// "", "restart" or "attempts": why a finger can't unlock now.
        #[qproperty(QString, fingerprint_blocked, cxx_name = "fingerprintBlocked", READ, NOTIFY = state_changed)]
        /// A finger is on the sensor while it enrols.
        #[qproperty(bool, fingerprint_touching, cxx_name = "fingerprintTouching", READ, NOTIFY = state_changed)]
        #[qproperty(bool, is_locked_out, cxx_name = "isLockedOut", READ, NOTIFY = state_changed)]
        #[qproperty(i32, lockout_seconds_remaining, cxx_name = "lockoutSecondsRemaining", READ, NOTIFY = state_changed)]
        #[qproperty(i32, failed_attempts, cxx_name = "failedAttempts", READ, NOTIFY = state_changed)]
        #[qproperty(bool, can_erase_all_content, cxx_name = "canEraseAllContent", READ, NOTIFY = state_changed)]
        #[qproperty(QString, data_encryption, cxx_name = "dataEncryption", READ, NOTIFY = state_changed)]
        /// "unavailable", "off" or "on".
        #[qproperty(QString, remote_connection, cxx_name = "remoteConnection", READ, NOTIFY = state_changed)]
        #[qproperty(bool, has_trackpad_combo, cxx_name = "hasTrackpadCombo", READ, NOTIFY = state_changed)]
        /// While recording, the strokes so far, one of U D L R each.
        #[qproperty(bool, recording_combo, cxx_name = "recordingCombo", READ, NOTIFY = state_changed)]
        #[qproperty(QString, recorded_combo, cxx_name = "recordedCombo", READ, NOTIFY = state_changed)]
        type Security = super::SecurityRust;

        #[qsignal]
        #[cxx_name = "stateChanged"]
        fn state_changed(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "authenticationFailed"]
        fn authentication_failed(self: Pin<&mut Self>, reason: &QString);
        #[qsignal]
        #[cxx_name = "authenticationSuccess"]
        fn authentication_success(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "quickPINChanged"]
        fn quick_pin_changed(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "trackpadComboSaved"]
        fn trackpad_combo_saved(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "eraseFailed"]
        fn erase_failed(self: Pin<&mut Self>, reason: &QString);
        #[qsignal]
        #[cxx_name = "remoteConnectionApplied"]
        fn remote_connection_applied(self: Pin<&mut Self>);
        #[qsignal]
        #[cxx_name = "remoteConnectionFailed"]
        fn remote_connection_failed(self: Pin<&mut Self>, reason: &QString);
        #[qsignal]
        #[cxx_name = "bugReportCreated"]
        fn bug_report_created(self: Pin<&mut Self>, path: &QString);
        #[qsignal]
        #[cxx_name = "bugReportFailed"]
        fn bug_report_failed(self: Pin<&mut Self>, reason: &QString);
        /// fprintd's result for one touch, with the touches passed so far.
        #[qsignal]
        #[cxx_name = "fingerprintEnrollStatus"]
        fn fingerprint_enroll_status(
            self: Pin<&mut Self>,
            result: &QString,
            passed: i32,
            stages: i32,
        );
        #[qsignal]
        #[cxx_name = "fingerprintEnrolled"]
        fn fingerprint_enrolled(self: Pin<&mut Self>, finger: &QString);
        #[qsignal]
        #[cxx_name = "fingerprintDeleted"]
        fn fingerprint_deleted(self: Pin<&mut Self>, finger: &QString);
        #[qsignal]
        #[cxx_name = "fingerprintFailed"]
        fn fingerprint_failed(self: Pin<&mut Self>, reason: &QString);

        #[qinvokable]
        #[cxx_name = "setQuickPIN"]
        fn set_quick_pin(self: &Security, pin: &QString, system_password: &QString);
        /// After the PIN; an empty combination removes it.
        #[qinvokable]
        #[cxx_name = "setTrackpadCombo"]
        fn set_trackpad_combo(self: &Security, combo: &QString, pin: &QString);
        #[qinvokable]
        #[cxx_name = "recordTrackpadCombo"]
        fn record_trackpad_combo(self: &Security, on: bool);
        #[qinvokable]
        #[cxx_name = "removeQuickPIN"]
        fn remove_quick_pin(self: &Security, system_password: &QString);
        #[qinvokable]
        #[cxx_name = "authenticatePassword"]
        fn authenticate_password(self: &Security, password: &QString);
        #[qinvokable]
        #[cxx_name = "authenticateQuickPIN"]
        fn authenticate_quick_pin(self: &Security, pin: &QString);
        #[qinvokable]
        #[cxx_name = "authenticateBiometric"]
        fn authenticate_biometric(self: &Security, kind: i32);
        #[qinvokable]
        #[cxx_name = "cancelAuthentication"]
        fn cancel_authentication(self: &Security);
        #[qinvokable]
        #[cxx_name = "resetLockout"]
        fn reset_lockout(self: &Security);
        #[qinvokable]
        #[cxx_name = "isBiometricEnrolled"]
        fn is_biometric_enrolled(self: &Security, kind: i32) -> bool;
        #[qinvokable]
        #[cxx_name = "currentUsername"]
        fn current_username(self: &Security) -> QString;
        /// A saved Wi-Fi network's password once `secret` is the owner's PIN;
        /// "" when refused.
        #[qinvokable]
        #[cxx_name = "wifiPassword"]
        fn wifi_password(self: &Security, ssid: &QString, secret: &QString) -> QString;
        /// Answers only by `eraseFailed`: on success the device restarts.
        #[qinvokable]
        #[cxx_name = "eraseAllContent"]
        fn erase_all_content(self: &Security, secret: &QString);
        /// `pin` is the quick PIN, which turning on takes where one is set.
        /// Answers with `remoteConnectionApplied` or `remoteConnectionFailed`.
        #[qinvokable]
        #[cxx_name = "setRemoteConnection"]
        fn set_remote_connection(self: &Security, on: bool, password: &QString, pin: &QString);
        /// The system's logs in a file in Documents. Answers with
        /// `bugReportCreated` and its path, or `bugReportFailed`.
        #[qinvokable]
        #[cxx_name = "createBugReport"]
        fn create_bug_report(self: &Security);
        /// Answers with `fingerprintEnrollStatus` for each touch, then
        /// `fingerprintEnrolled` or `fingerprintFailed`.
        #[qinvokable]
        #[cxx_name = "enrollFingerprint"]
        fn enroll_fingerprint(self: &Security, finger: &QString, pin: &QString);
        #[qinvokable]
        #[cxx_name = "cancelFingerprintEnroll"]
        fn cancel_fingerprint_enroll(self: &Security);
        /// An empty `finger` deletes every one. Answers with
        /// `fingerprintDeleted` or `fingerprintFailed`.
        #[qinvokable]
        #[cxx_name = "deleteFingerprint"]
        fn delete_fingerprint(self: &Security, finger: &QString, pin: &QString);
    }

    impl cxx_qt::Threading for Security {}
    impl cxx_qt::Initialize for Security {}
}

use qobject::Security;

const SECURITY: Service = Service::shell("Security");

#[derive(Default)]
#[allow(clippy::struct_excessive_bools, reason = "the QML properties")]
pub struct SecurityRust {
    auth_mode: i32,
    has_quick_pin: bool,
    fingerprint_available: bool,
    has_fingerprint_reader: bool,
    enrolled_fingers: QStringList,
    fingerprint_stages: i32,
    fingerprint_scan_type: QString,
    fingerprint_blocked: QString,
    fingerprint_touching: bool,
    is_locked_out: bool,
    lockout_seconds_remaining: i32,
    failed_attempts: i32,
    can_erase_all_content: bool,
    data_encryption: QString,
    remote_connection: QString,
    has_trackpad_combo: bool,
    recording_combo: bool,
    recorded_combo: QString,
}

impl cxx_qt::Initialize for Security {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().data_encryption = QString::from("none");
        self.as_mut().rust_mut().remote_connection = QString::from("unavailable");
        let qt = self.qt_thread();
        relay(
            qt.clone(),
            SECURITY,
            "AuthenticationFailed",
            |obj, (r,): (String,)| {
                obj.authentication_failed(&QString::from(&r));
            },
        );
        relay(qt.clone(), SECURITY, "AuthenticationSuccess", |obj, ()| {
            obj.authentication_success();
        });
        relay(qt.clone(), SECURITY, "QuickPINChanged", |obj, ()| {
            obj.quick_pin_changed();
        });
        relay(qt.clone(), SECURITY, "TrackpadComboSaved", |obj, ()| {
            obj.trackpad_combo_saved();
        });
        relay(
            qt.clone(),
            SECURITY,
            "EraseFailed",
            |obj, (r,): (String,)| obj.erase_failed(&QString::from(&r)),
        );
        relay(
            qt.clone(),
            SECURITY,
            "RemoteConnectionApplied",
            |obj, ()| {
                obj.remote_connection_applied();
            },
        );
        relay(
            qt.clone(),
            SECURITY,
            "RemoteConnectionFailed",
            |obj, (r,): (String,)| obj.remote_connection_failed(&QString::from(&r)),
        );
        relay(
            qt.clone(),
            SECURITY,
            "BugReportCreated",
            |obj, (p,): (String,)| obj.bug_report_created(&QString::from(&p)),
        );
        relay(
            qt.clone(),
            SECURITY,
            "BugReportFailed",
            |obj, (r,): (String,)| obj.bug_report_failed(&QString::from(&r)),
        );
        relay_fingerprint(&qt);
        mirror(qt, SECURITY, "system", |mut obj, update| {
            let Update::State(s) = update else { return };
            let mut x = obj.as_mut().rust_mut();
            x.auth_mode = get(&s, "authMode");
            x.has_quick_pin = get(&s, "hasQuickPIN");
            x.has_trackpad_combo = get(&s, "hasTrackpadCombo");
            x.recording_combo = get(&s, "recordingCombo");
            x.recorded_combo = get(&s, "recordedCombo");
            x.fingerprint_available = get(&s, "fingerprintAvailable");
            x.has_fingerprint_reader = get(&s, "hasFingerprintReader");
            x.enrolled_fingers = get(&s, "enrolledFingers");
            x.fingerprint_stages = get(&s, "fingerprintStages");
            x.fingerprint_scan_type = get(&s, "fingerprintScanType");
            x.fingerprint_blocked = get(&s, "fingerprintBlocked");
            x.fingerprint_touching = get(&s, "fingerprintTouching");
            x.is_locked_out = get(&s, "isLockedOut");
            x.lockout_seconds_remaining = get(&s, "lockoutSecondsRemaining");
            x.failed_attempts = get(&s, "failedAttempts");
            x.can_erase_all_content = get(&s, "canEraseAllContent");
            x.data_encryption = s
                .get("dataEncryption")
                .map_or_else(|| QString::from("none"), |_| get(&s, "dataEncryption"));
            x.remote_connection = s.get("remoteConnection").map_or_else(
                || QString::from("unavailable"),
                |_| get(&s, "remoteConnection"),
            );
            obj.state_changed();
        });
    }
}

/// Relays the fingerprint enrolment signals.
fn relay_fingerprint(qt: &cxx_qt::CxxQtThread<Security>) {
    relay(
        qt.clone(),
        SECURITY,
        "FingerprintEnrollStatus",
        |obj, (r, passed, stages): (String, i32, i32)| {
            obj.fingerprint_enroll_status(&QString::from(&r), passed, stages);
        },
    );
    relay(
        qt.clone(),
        SECURITY,
        "FingerprintEnrolled",
        |obj, (f,): (String,)| obj.fingerprint_enrolled(&QString::from(&f)),
    );
    relay(
        qt.clone(),
        SECURITY,
        "FingerprintDeleted",
        |obj, (f,): (String,)| obj.fingerprint_deleted(&QString::from(&f)),
    );
    relay(
        qt.clone(),
        SECURITY,
        "FingerprintFailed",
        |obj, (r,): (String,)| obj.fingerprint_failed(&QString::from(&r)),
    );
}

impl Security {
    crate::shell::calls! { SECURITY;
        set_quick_pin(pin: &QString, system_password: &QString) => "SetQuickPIN";
        set_trackpad_combo(combo: &QString, pin: &QString) => "SetTrackpadCombo";
        record_trackpad_combo(on: bool) => "RecordTrackpadCombo";
        remove_quick_pin(system_password: &QString) => "RemoveQuickPIN";
        authenticate_password(password: &QString) => "AuthenticatePassword";
        authenticate_quick_pin(pin: &QString) => "AuthenticateQuickPIN";
        authenticate_biometric(kind: i32) => "AuthenticateBiometric";
        cancel_authentication() => "CancelAuthentication";
        cancel_fingerprint_enroll() => "CancelFingerprintEnroll";
        reset_lockout() => "ResetLockout";
    }
    crate::shell::asks! { SECURITY;
        is_biometric_enrolled(kind: i32) -> bool => "IsBiometricEnrolled";
        current_username() -> QString => "CurrentUsername";
        wifi_password(ssid: &QString, secret: &QString) -> QString => "WifiPassword";
    }

    fn erase_all_content(&self, secret: &QString) {
        let (qt, secret) = (self.qt_thread(), secret.to_string());
        io::spawn(async move {
            if let Err(e) = SECURITY.reply("EraseAllContent", &(secret,)).await {
                let reason = QString::from(&crate::shell::message(&e));
                qt.queue(move |obj| obj.erase_failed(&reason)).ok();
            }
        });
    }

    fn set_remote_connection(&self, on: bool, password: &QString, pin: &QString) {
        let (qt, args) = (
            self.qt_thread(),
            (on, password.to_string(), pin.to_string()),
        );
        io::spawn(async move {
            if let Err(e) = SECURITY.reply("SetRemoteConnection", &args).await {
                let reason = QString::from(&crate::shell::message(&e));
                qt.queue(move |obj| obj.remote_connection_failed(&reason))
                    .ok();
            }
        });
    }

    fn enroll_fingerprint(&self, finger: &QString, pin: &QString) {
        self.fingerprint_call("EnrollFingerprint", finger, pin);
    }

    fn delete_fingerprint(&self, finger: &QString, pin: &QString) {
        self.fingerprint_call("DeleteFingerprint", finger, pin);
    }

    // A refused call answers as the work's own failure would.
    fn fingerprint_call(&self, method: &'static str, finger: &QString, pin: &QString) {
        let (qt, args) = (self.qt_thread(), (finger.to_string(), pin.to_string()));
        io::spawn(async move {
            if let Err(e) = SECURITY.reply(method, &args).await {
                let reason = QString::from(&crate::shell::message(&e));
                qt.queue(move |obj| obj.fingerprint_failed(&reason)).ok();
            }
        });
    }

    fn create_bug_report(&self) {
        let qt = self.qt_thread();
        io::spawn(async move {
            if let Err(e) = SECURITY.reply("CreateBugReport", &()).await {
                let reason = QString::from(&crate::shell::message(&e));
                qt.queue(move |obj| obj.bug_report_failed(&reason)).ok();
            }
        });
    }
}
