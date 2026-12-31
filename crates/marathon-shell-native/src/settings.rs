//! `marathon::Settings`: the shell's settings, which QML binds and the
//! shell's services read, kept in `QSettings`' file (`marathon-os/Marathon
//! Shell.conf`) so an older image still reads them, and served as
//! `Settings1` to the Settings app and every app's own keys.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use async_channel::Sender;
use async_io::Timer;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QList, QMap, QMapPair_QString_QVariant, QString, QStringList, QUrl, QVariant};
use futures_lite::StreamExt;
use marathon_qt as qvariant;
use marathon_rt::dirs;
use marathon_rt::units::{local_zone, Units};
use zbus::fdo;
use zbus::message::Header;
use zbus::OwnedVariant as OwnedValue;

use crate::ipc::{self, State};
use crate::qsettings::{Ini, Value};
use crate::{app_ids, gate, io, log, permissions};

#[cxx_qt::bridge(namespace = "marathon")]
pub mod qobject {
    #[namespace = ""]
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qmap.h");
        type QMap_QString_QVariant = cxx_qt_lib::QMap<cxx_qt_lib::QMapPair_QString_QVariant>;
        include!("cxx-qt-lib/qlist.h");
        type QList_QVariant = cxx_qt_lib::QList<cxx_qt_lib::QVariant>;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(f64, user_scale_factor, cxx_name = "userScaleFactor", READ, WRITE = set_user_scale_factor, NOTIFY)]
        #[qproperty(
            f64,
            default_user_scale_factor,
            cxx_name = "defaultUserScaleFactor",
            READ,
            NOTIFY
        )]
        #[qproperty(QString, wallpaper_path, cxx_name = "wallpaperPath", READ, WRITE = set_wallpaper_path, NOTIFY)]
        #[qproperty(QString, device_name, cxx_name = "deviceName", READ, WRITE = set_device_name, NOTIFY)]
        #[qproperty(bool, auto_lock, cxx_name = "autoLock", READ, WRITE = set_auto_lock, NOTIFY)]
        #[qproperty(i32, auto_lock_timeout, cxx_name = "autoLockTimeout", READ, WRITE = set_auto_lock_timeout, NOTIFY)]
        #[qproperty(bool, show_notification_previews, cxx_name = "showNotificationPreviews", READ, WRITE = set_show_notification_previews, NOTIFY)]
        #[qproperty(QString, time_format, cxx_name = "timeFormat", READ, WRITE = set_time_format, NOTIFY)]
        #[qproperty(QString, date_format, cxx_name = "dateFormat", READ, WRITE = set_date_format, NOTIFY)]
        /// Weather units: "auto" (the time zone's country), "metric" or "imperial".
        #[qproperty(QString, units, READ, WRITE = set_units, NOTIFY)]
        /// Weather in °F (and inches of rain), and wind in mph, as units resolves.
        #[qproperty(bool, fahrenheit, READ, NOTIFY)]
        #[qproperty(bool, miles_per_hour, cxx_name = "milesPerHour", READ, NOTIFY)]
        #[qproperty(QString, ringtone, READ, WRITE = set_ringtone, NOTIFY)]
        #[qproperty(QString, notification_sound, cxx_name = "notificationSound", READ, WRITE = set_notification_sound, NOTIFY)]
        #[qproperty(QString, alarm_sound, cxx_name = "alarmSound", READ, WRITE = set_alarm_sound, NOTIFY)]
        #[qproperty(QString, timer_sound, cxx_name = "timerSound", READ, WRITE = set_timer_sound, NOTIFY)]
        #[qproperty(f64, media_volume, cxx_name = "mediaVolume", READ, WRITE = set_media_volume, NOTIFY)]
        #[qproperty(f64, ringtone_volume, cxx_name = "ringtoneVolume", READ, WRITE = set_ringtone_volume, NOTIFY)]
        #[qproperty(f64, alarm_volume, cxx_name = "alarmVolume", READ, WRITE = set_alarm_volume, NOTIFY)]
        #[qproperty(f64, notification_volume, cxx_name = "notificationVolume", READ, WRITE = set_notification_volume, NOTIFY)]
        #[qproperty(f64, system_volume, cxx_name = "systemVolume", READ, WRITE = set_system_volume, NOTIFY)]
        #[qproperty(bool, dnd_enabled, cxx_name = "dndEnabled", READ, WRITE = set_dnd_enabled, NOTIFY)]
        #[qproperty(bool, vibration_enabled, cxx_name = "vibrationEnabled", READ, WRITE = set_vibration_enabled, NOTIFY)]
        /// The system's location switch: off, nothing is located.
        #[qproperty(bool, location_enabled, cxx_name = "locationEnabled", READ, WRITE = set_location_enabled, NOTIFY)]
        #[qproperty(bool, nfc_enabled, cxx_name = "nfcEnabled", READ, WRITE = set_nfc_enabled, NOTIFY)]
        #[qproperty(bool, reduce_motion, cxx_name = "reduceMotion", READ, WRITE = set_reduce_motion, NOTIFY)]
        #[qproperty(QString, time_zone, cxx_name = "timeZone", READ, WRITE = set_time_zone, NOTIFY)]
        #[qproperty(bool, automatic_time, cxx_name = "automaticTime", READ, WRITE = set_automatic_time, NOTIFY)]
        #[qproperty(bool, automatic_time_zone, cxx_name = "automaticTimeZone", READ, WRITE = set_automatic_time_zone, NOTIFY)]
        #[qproperty(QString, audio_profile, cxx_name = "audioProfile", READ, WRITE = set_audio_profile, NOTIFY)]
        #[qproperty(i32, screen_timeout, cxx_name = "screenTimeout", READ, WRITE = set_screen_timeout, NOTIFY)]
        #[qproperty(bool, auto_brightness, cxx_name = "autoBrightness", READ, WRITE = set_auto_brightness, NOTIFY)]
        /// Nightshade: on the charger within its hours, the idle timer leaves a
        /// dim bedside clock up instead of turning the screen off.
        #[qproperty(bool, nightshade_enabled, cxx_name = "nightshadeEnabled", READ, WRITE = set_nightshade_enabled, NOTIFY)]
        #[qproperty(bool, double_tap_to_wake, cxx_name = "doubleTapToWake", READ, WRITE = set_double_tap_to_wake, NOTIFY)]
        /// Minutes after midnight.
        #[qproperty(i32, nightshade_from, cxx_name = "nightshadeFrom", READ, WRITE = set_nightshade_from, NOTIFY)]
        #[qproperty(i32, nightshade_to, cxx_name = "nightshadeTo", READ, WRITE = set_nightshade_to, NOTIFY)]
        /// Of clock, battery, weather and notifications.
        #[qproperty(QStringList, nightshade_items, cxx_name = "nightshadeItems", READ, WRITE = set_nightshade_items, NOTIFY)]
        /// red, amber or green.
        #[qproperty(QString, nightshade_tint, cxx_name = "nightshadeTint", READ, WRITE = set_nightshade_tint, NOTIFY)]
        #[qproperty(QString, status_bar_clock_position, cxx_name = "statusBarClockPosition", READ, WRITE = set_status_bar_clock_position, NOTIFY)]
        #[qproperty(bool, show_notifications_on_lock_screen, cxx_name = "showNotificationsOnLockScreen", READ, WRITE = set_show_notifications_on_lock_screen, NOTIFY)]
        #[qproperty(bool, filter_mobile_friendly_apps, cxx_name = "filterMobileFriendlyApps", READ, WRITE = set_filter_mobile_friendly_apps, NOTIFY)]
        #[qproperty(QStringList, hidden_apps, cxx_name = "hiddenApps", READ, WRITE = set_hidden_apps, NOTIFY)]
        #[qproperty(QString, app_sort_order, cxx_name = "appSortOrder", READ, WRITE = set_app_sort_order, NOTIFY)]
        #[qproperty(QString, assist_key_press, cxx_name = "assistKeyPress", READ, WRITE = set_assist_key_press, NOTIFY)]
        #[qproperty(QString, assist_key_hold, cxx_name = "assistKeyHold", READ, WRITE = set_assist_key_hold, NOTIFY)]
        #[qproperty(bool, pilot_enabled, cxx_name = "pilotEnabled", READ, WRITE = set_pilot_enabled, NOTIFY)]
        #[qproperty(QString, privacy_switch, cxx_name = "privacySwitch", READ, WRITE = set_privacy_switch, NOTIFY)]
        #[qproperty(QString, trackpad_mode, cxx_name = "trackpadMode", READ, WRITE = set_trackpad_mode, NOTIFY)]
        #[qproperty(bool, trackpad_natural_scroll, cxx_name = "trackpadNaturalScroll", READ, WRITE = set_trackpad_natural_scroll, NOTIFY)]
        #[qproperty(i32, trackpad_speed, cxx_name = "trackpadSpeed", READ, WRITE = set_trackpad_speed, NOTIFY)]
        #[qproperty(bool, trackpad_android_arrows, cxx_name = "trackpadAndroidArrows", READ, WRITE = set_trackpad_android_arrows, NOTIFY)]
        #[qproperty(bool, show_navigation_bar, cxx_name = "showNavigationBar", READ, WRITE = set_show_navigation_bar, NOTIFY)]
        #[qproperty(i32, app_grid_columns, cxx_name = "appGridColumns", READ, WRITE = set_app_grid_columns, NOTIFY)]
        #[qproperty(bool, search_native_apps, cxx_name = "searchNativeApps", READ, WRITE = set_search_native_apps, NOTIFY)]
        #[qproperty(bool, show_notification_badges, cxx_name = "showNotificationBadges", READ, WRITE = set_show_notification_badges, NOTIFY)]
        #[qproperty(QMap_QString_QVariant, app_notification_settings, cxx_name = "appNotificationSettings", READ, WRITE = set_app_notification_settings, NOTIFY)]
        #[qproperty(QMap_QString_QVariant, speed_keys, cxx_name = "speedKeys", READ, WRITE = set_speed_keys, NOTIFY)]
        #[qproperty(QMap_QString_QVariant, key_remaps, cxx_name = "keyRemaps", READ, WRITE = set_key_remaps, NOTIFY)]
        #[qproperty(bool, key_capture, cxx_name = "keyCapture", READ, WRITE = set_key_capture, NOTIFY)]
        #[qproperty(bool, show_frequent_apps, cxx_name = "showFrequentApps", READ, WRITE = set_show_frequent_apps, NOTIFY)]
        #[qproperty(QMap_QString_QVariant, default_apps, cxx_name = "defaultApps", READ, WRITE = set_default_apps, NOTIFY)]
        #[qproperty(bool, first_run_complete, cxx_name = "firstRunComplete", READ, WRITE = set_first_run_complete, NOTIFY)]
        #[qproperty(QStringList, enabled_quick_settings_tiles, cxx_name = "enabledQuickSettingsTiles", READ, WRITE = set_enabled_quick_settings_tiles, NOTIFY)]
        #[qproperty(QStringList, quick_settings_tile_order, cxx_name = "quickSettingsTileOrder", READ, WRITE = set_quick_settings_tile_order, NOTIFY)]
        #[qproperty(bool, keyboard_auto_correction, cxx_name = "keyboardAutoCorrection", READ, WRITE = set_keyboard_auto_correction, NOTIFY)]
        #[qproperty(bool, keyboard_auto_capitalize, cxx_name = "keyboardAutoCapitalize", READ, WRITE = set_keyboard_auto_capitalize, NOTIFY)]
        #[qproperty(bool, keyboard_predictive_text, cxx_name = "keyboardPredictiveText", READ, WRITE = set_keyboard_predictive_text, NOTIFY)]
        #[qproperty(bool, keyboard_swipe_typing, cxx_name = "keyboardSwipeTyping", READ, WRITE = set_keyboard_swipe_typing, NOTIFY)]
        #[qproperty(QString, keyboard_haptic_strength, cxx_name = "keyboardHapticStrength", READ, WRITE = set_keyboard_haptic_strength, NOTIFY)]
        #[qproperty(QString, keyboard_language, cxx_name = "keyboardLanguage", READ, WRITE = set_keyboard_language, NOTIFY)]
        #[qproperty(QString, language, READ, WRITE = set_language, NOTIFY)]
        #[qproperty(QList_QVariant, available_languages, cxx_name = "availableLanguages", READ = available_languages, CONSTANT)]
        #[qproperty(bool, unified_push_fallback_enabled, cxx_name = "unifiedPushFallbackEnabled", READ, WRITE = set_unified_push_fallback_enabled, NOTIFY)]
        #[qproperty(bool, gtk_theming, cxx_name = "gtkTheming", READ, WRITE = set_gtk_theming, NOTIFY)]
        #[qproperty(bool, kde_theming, cxx_name = "kdeTheming", READ, WRITE = set_kde_theming, NOTIFY)]
        #[qproperty(bool, android_theming, cxx_name = "androidTheming", READ, WRITE = set_android_theming, NOTIFY)]
        #[qproperty(QStringList, unthemed_apps, cxx_name = "unthemedApps", READ, WRITE = set_unthemed_apps, NOTIFY)]
        #[qproperty(bool, notification_light, cxx_name = "notificationLight", READ, WRITE = set_notification_light, NOTIFY)]
        #[qproperty(bool, has_notification_light, cxx_name = "hasNotificationLight", READ, WRITE = set_has_notification_light, NOTIFY)]
        #[qproperty(QStringList, unlit_apps, cxx_name = "unlitApps", READ, WRITE = set_unlit_apps, NOTIFY)]
        #[qproperty(bool, follow_cover, cxx_name = "followCover", READ, WRITE = set_follow_cover, NOTIFY)]
        #[qproperty(QString, cover_name, cxx_name = "coverName", READ, WRITE = set_cover_name, NOTIFY)]
        #[qproperty(bool, cover_lit, cxx_name = "coverLit", READ, WRITE = set_cover_lit, NOTIFY)]
        type Settings = super::SettingsRust;

        /// timedated refused a time zone, automatic time or clock change.
        #[qsignal]
        #[cxx_name = "dateTimeChangeFailed"]
        fn date_time_change_failed(self: Pin<&mut Self>, reason: &QString);

        #[cxx_name = "setUserScaleFactor"]
        fn set_user_scale_factor(self: Pin<&mut Settings>, value: f64);
        #[cxx_name = "setWallpaperPath"]
        fn set_wallpaper_path(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setDeviceName"]
        fn set_device_name(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setAutoLock"]
        fn set_auto_lock(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setAutoLockTimeout"]
        fn set_auto_lock_timeout(self: Pin<&mut Settings>, value: i32);
        #[cxx_name = "setShowNotificationPreviews"]
        fn set_show_notification_previews(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setTimeFormat"]
        fn set_time_format(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setDateFormat"]
        fn set_date_format(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setUnits"]
        fn set_units(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setRingtone"]
        fn set_ringtone(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setNotificationSound"]
        fn set_notification_sound(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setAlarmSound"]
        fn set_alarm_sound(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setTimerSound"]
        fn set_timer_sound(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setMediaVolume"]
        fn set_media_volume(self: Pin<&mut Settings>, value: f64);
        #[cxx_name = "setRingtoneVolume"]
        fn set_ringtone_volume(self: Pin<&mut Settings>, value: f64);
        #[cxx_name = "setAlarmVolume"]
        fn set_alarm_volume(self: Pin<&mut Settings>, value: f64);
        #[cxx_name = "setNotificationVolume"]
        fn set_notification_volume(self: Pin<&mut Settings>, value: f64);
        #[cxx_name = "setSystemVolume"]
        fn set_system_volume(self: Pin<&mut Settings>, value: f64);
        #[cxx_name = "setDndEnabled"]
        fn set_dnd_enabled(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setVibrationEnabled"]
        fn set_vibration_enabled(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setLocationEnabled"]
        fn set_location_enabled(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setNfcEnabled"]
        fn set_nfc_enabled(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setReduceMotion"]
        fn set_reduce_motion(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setTimeZone"]
        fn set_time_zone(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setAutomaticTime"]
        fn set_automatic_time(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setAutomaticTimeZone"]
        fn set_automatic_time_zone(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setAudioProfile"]
        fn set_audio_profile(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setScreenTimeout"]
        fn set_screen_timeout(self: Pin<&mut Settings>, value: i32);
        #[cxx_name = "setAutoBrightness"]
        fn set_auto_brightness(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setNightshadeEnabled"]
        fn set_nightshade_enabled(self: Pin<&mut Settings>, value: bool);
        fn set_double_tap_to_wake(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setNightshadeFrom"]
        fn set_nightshade_from(self: Pin<&mut Settings>, value: i32);
        #[cxx_name = "setNightshadeTo"]
        fn set_nightshade_to(self: Pin<&mut Settings>, value: i32);
        #[cxx_name = "setNightshadeItems"]
        fn set_nightshade_items(self: Pin<&mut Settings>, value: &QStringList);
        #[cxx_name = "setNightshadeTint"]
        fn set_nightshade_tint(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setStatusBarClockPosition"]
        fn set_status_bar_clock_position(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setShowNotificationsOnLockScreen"]
        fn set_show_notifications_on_lock_screen(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setFilterMobileFriendlyApps"]
        fn set_filter_mobile_friendly_apps(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setHiddenApps"]
        fn set_hidden_apps(self: Pin<&mut Settings>, value: &QStringList);
        #[cxx_name = "setAppSortOrder"]
        fn set_app_sort_order(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setAssistKeyPress"]
        fn set_assist_key_press(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setAssistKeyHold"]
        fn set_assist_key_hold(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setPilotEnabled"]
        fn set_pilot_enabled(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setPrivacySwitch"]
        fn set_privacy_switch(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setTrackpadMode"]
        fn set_trackpad_mode(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setTrackpadNaturalScroll"]
        fn set_trackpad_natural_scroll(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setTrackpadSpeed"]
        fn set_trackpad_speed(self: Pin<&mut Settings>, value: i32);
        #[cxx_name = "setTrackpadAndroidArrows"]
        fn set_trackpad_android_arrows(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setShowNavigationBar"]
        fn set_show_navigation_bar(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setAppGridColumns"]
        fn set_app_grid_columns(self: Pin<&mut Settings>, value: i32);
        #[cxx_name = "setSearchNativeApps"]
        fn set_search_native_apps(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setShowNotificationBadges"]
        fn set_show_notification_badges(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setAppNotificationSettings"]
        fn set_app_notification_settings(self: Pin<&mut Settings>, value: &QMap_QString_QVariant);
        #[cxx_name = "setSpeedKeys"]
        fn set_speed_keys(self: Pin<&mut Settings>, value: &QMap_QString_QVariant);
        #[cxx_name = "setKeyRemaps"]
        fn set_key_remaps(self: Pin<&mut Settings>, value: &QMap_QString_QVariant);
        #[cxx_name = "setKeyCapture"]
        fn set_key_capture(self: Pin<&mut Settings>, value: bool);
        /// The key the compositor took while `keyCapture` was on, by evdev code.
        #[qinvokable]
        #[cxx_name = "keyCaptured"]
        fn key_captured(self: Pin<&mut Settings>, code: i32);
        #[cxx_name = "setShowFrequentApps"]
        fn set_show_frequent_apps(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setDefaultApps"]
        fn set_default_apps(self: Pin<&mut Settings>, value: &QMap_QString_QVariant);
        #[cxx_name = "setFirstRunComplete"]
        fn set_first_run_complete(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setEnabledQuickSettingsTiles"]
        fn set_enabled_quick_settings_tiles(self: Pin<&mut Settings>, value: &QStringList);
        #[cxx_name = "setQuickSettingsTileOrder"]
        fn set_quick_settings_tile_order(self: Pin<&mut Settings>, value: &QStringList);
        #[cxx_name = "setKeyboardAutoCorrection"]
        fn set_keyboard_auto_correction(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setKeyboardAutoCapitalize"]
        fn set_keyboard_auto_capitalize(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setKeyboardPredictiveText"]
        fn set_keyboard_predictive_text(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setKeyboardSwipeTyping"]
        fn set_keyboard_swipe_typing(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setKeyboardHapticStrength"]
        fn set_keyboard_haptic_strength(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setKeyboardLanguage"]
        fn set_keyboard_language(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setLanguage"]
        fn set_language(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "availableLanguages"]
        fn available_languages(self: &Settings) -> QList_QVariant;
        #[cxx_name = "setUnifiedPushFallbackEnabled"]
        fn set_unified_push_fallback_enabled(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setGtkTheming"]
        fn set_gtk_theming(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setKdeTheming"]
        fn set_kde_theming(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setAndroidTheming"]
        fn set_android_theming(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setUnthemedApps"]
        fn set_unthemed_apps(self: Pin<&mut Settings>, value: &QStringList);
        #[cxx_name = "setNotificationLight"]
        fn set_notification_light(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setHasNotificationLight"]
        fn set_has_notification_light(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setUnlitApps"]
        fn set_unlit_apps(self: Pin<&mut Settings>, value: &QStringList);
        #[cxx_name = "setFollowCover"]
        fn set_follow_cover(self: Pin<&mut Settings>, value: bool);
        #[cxx_name = "setCoverName"]
        fn set_cover_name(self: Pin<&mut Settings>, value: &QString);
        #[cxx_name = "setCoverLit"]
        fn set_cover_lit(self: Pin<&mut Settings>, value: bool);

        /// Reads the file; `screen_timeout` and `user_scale` are the device's defaults.
        fn load(self: Pin<&mut Settings>, screen_timeout: i32, user_scale: f64);
        /// Any key: an app's own `<appId>/...` or one of the shell's.
        #[qinvokable]
        fn get(self: &Settings, key: &QString, default_value: &QVariant) -> QVariant;
        #[qinvokable]
        fn set(self: Pin<&mut Settings>, key: &QString, value: &QVariant);
        #[qinvokable]
        fn sync(self: &Settings);
        #[cxx_name = "isNotificationsEnabledForApp"]
        fn is_notifications_enabled_for_app(self: &Settings, app_id: &QString) -> bool;
        /// Whether the idle timer brings up Nightshade instead of turning the
        /// screen off, `minute` after local midnight.
        #[qinvokable]
        #[cxx_name = "nightshadeDue"]
        fn nightshade_due(self: &Settings, plugged_in: bool, in_call: bool, minute: i32) -> bool;
        /// The app's own keys, when it is uninstalled.
        #[cxx_name = "removeAppKeys"]
        fn remove_app_keys(self: Pin<&mut Settings>, app_id: &QString);
    }

    impl cxx_qt::Threading for Settings {}
    impl cxx_qt::Initialize for Settings {}
}

use qobject::Settings;

type Map = QMap<QMapPair_QString_QVariant>;

/// A property's type, as the file and D-Bus keep it.
trait Field: Sized + PartialEq {
    type Arg<'a>;
    fn read(value: &Value) -> Option<Self>;
    fn value(&self) -> Value;
    fn own(arg: Self::Arg<'_>) -> Self;
    fn arg(&self) -> Self::Arg<'_>;
}

macro_rules! copy_field {
    ($ty:ty, $read:expr, $value:path) => {
        impl Field for $ty {
            type Arg<'a> = $ty;
            fn read(value: &Value) -> Option<Self> {
                $read(value)
            }
            fn value(&self) -> Value {
                $value((*self).into())
            }
            fn own(arg: $ty) -> Self {
                arg
            }
            fn arg(&self) -> $ty {
                *self
            }
        }
    };
}

copy_field!(bool, Value::as_bool, Value::Bool);
copy_field!(f64, Value::as_f64, Value::Double);
copy_field!(
    i32,
    |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok()),
    Value::Int
);

impl Field for QString {
    type Arg<'a> = &'a QString;
    fn read(value: &Value) -> Option<Self> {
        value.as_text().map(|s| QString::from(&s))
    }
    fn value(&self) -> Value {
        Value::Text(self.to_string())
    }
    fn own(arg: &QString) -> Self {
        arg.clone()
    }
    fn arg(&self) -> &QString {
        self
    }
}

const SPEED_KEYS: [(&str, &str); 15] = [
    ("a", "maps"),
    ("b", "shipwright-pacific"),
    ("c", "camera"),
    ("e", "email"),
    ("f", "files"),
    ("g", "gallery"),
    ("k", "clock"),
    ("l", "calendar"),
    ("m", "messages"),
    ("n", "notes"),
    ("p", "phone"),
    ("r", "shipwright-reef"),
    ("s", "settings"),
    ("u", "music"),
    ("x", "calculator"),
];

/// The speed keys added after the first ten shipped.
const SPEED_KEYS_ADDED: [&str; 5] = ["a", "f", "r", "u", "x"];

fn speed_key_defaults() -> Map {
    let mut keys = Map::default();
    for (letter, app) in SPEED_KEYS {
        keys.insert(QString::from(letter), QVariant::from(&QString::from(app)));
    }
    keys
}

fn string_list(items: &[String]) -> QStringList {
    let mut list = QList::<QString>::default();
    for s in items {
        list.append(QString::from(s));
    }
    QStringList::from(&list)
}

impl Field for QStringList {
    type Arg<'a> = &'a QStringList;
    fn read(value: &Value) -> Option<Self> {
        Some(string_list(&value.as_list()))
    }
    fn value(&self) -> Value {
        Value::List(
            QList::<QString>::from(self)
                .iter()
                .map(ToString::to_string)
                .collect(),
        )
    }
    fn own(arg: &QStringList) -> Self {
        arg.clone()
    }
    fn arg(&self) -> &QStringList {
        self
    }
}

impl Field for Map {
    type Arg<'a> = &'a Map;
    fn read(value: &Value) -> Option<Self> {
        let Value::Map(entries) = value else {
            return None;
        };
        let mut map = Map::default();
        for (k, v) in entries {
            map.insert(QString::from(k), qvariant::to_qt(&v.to_dbus()));
        }
        Some(map)
    }
    fn value(&self) -> Value {
        Value::Map(
            self.iter()
                .map(|(k, v)| {
                    (
                        k.to_string(),
                        qvariant::from_qt(v).map_or(Value::Invalid, |v| Value::from_dbus(&v)),
                    )
                })
                .collect(),
        )
    }
    fn own(arg: &Map) -> Self {
        arg.clone()
    }
    fn arg(&self) -> &Map {
        self
    }
}

/// The properties: field, type and default, the file's key ("" for none),
/// the D-Bus name, the change signal and its hook, and the setter (`custom`
/// when written out below).
macro_rules! properties {
    (@setter custom $($rest:tt)*) => {};
    (@setter $field:ident, $changed:ident, $setter:ident($arg:ty)) => {
        pub(crate) fn $setter(mut self: Pin<&mut Self>, value: $arg) {
            let value = Field::own(value);
            if self.$field != value {
                self.as_mut().rust_mut().$field = value;
                self.as_mut().$changed();
            }
        }
    };
    ($($field:ident: $ty:ty = $default:expr, $key:literal, $name:literal, $changed:ident, $hook:ident, $setter:ident($arg:ty) $($custom:ident)?;)*) => {
        pub struct SettingsRust {
            $($field: $ty,)*
            fahrenheit: bool,
            miles_per_hour: bool,
            ini: Ini,
            saves: u64,
            dirty: bool,
        }

        impl Default for SettingsRust {
            fn default() -> Self {
                Self { $($field: $default,)* fahrenheit: false, miles_per_hour: false, ini: Ini::default(), saves: 0, dirty: false }
            }
        }

        impl Settings {
            $(properties!(@setter $($custom)? $field, $changed, $setter($arg));)*

            /// The properties from the file, each one's default where it has none.
            fn read_properties(mut self: Pin<&mut Self>) {
                let mut rust = self.as_mut().rust_mut();
                $(if let Some(value) = rust.ini.0.get($key).and_then(<$ty>::read) {
                    rust.$field = value;
                })*
            }

            fn write_properties(mut self: Pin<&mut Self>) {
                let mut rust = self.as_mut().rust_mut();
                $(if !$key.is_empty() {
                    let value = rust.$field.value();
                    rust.ini.0.insert($key.to_owned(), value);
                })*
            }

            /// Sets a property by its D-Bus name; false for no such property.
            fn set_named(mut self: Pin<&mut Self>, name: &str, value: &Value) -> bool {
                match name {
                    $($name => {
                        if let Some(value) = <$ty>::read(value) {
                            self.as_mut().$setter(Field::arg(&value));
                        }
                    })*
                    _ => return false,
                }
                true
            }

            fn watch(mut self: Pin<&mut Self>) {
                $(self.as_mut().$hook(|obj| obj.changed($name)).release();)*
            }
        }

        fn state(rust: &SettingsRust) -> State {
            [$(($name, rust.$field.value()),)*]
                .into_iter()
                .filter_map(|(name, value)| Some((name.to_owned(), value.to_dbus().try_to_owned().ok()?)))
                .collect()
        }
    };
}

properties! {
    user_scale_factor: f64 = 1.0, "ui/userScaleFactor", "userScaleFactor", user_scale_factor_changed, on_user_scale_factor_changed, set_user_scale_factor(f64) custom;
    default_user_scale_factor: f64 = 1.0, "", "defaultUserScaleFactor", default_user_scale_factor_changed, on_default_user_scale_factor_changed, set_default_user_scale_factor(f64) custom;
    wallpaper_path: QString = QString::from(&asset_url("wallpapers/carbon.svg")), "ui/wallpaperPath", "wallpaperPath", wallpaper_path_changed, on_wallpaper_path_changed, set_wallpaper_path(&QString);
    device_name: QString = QString::from(&model_name()), "system/deviceName", "deviceName", device_name_changed, on_device_name_changed, set_device_name(&QString) custom;
    auto_lock: bool = true, "system/autoLock", "autoLock", auto_lock_changed, on_auto_lock_changed, set_auto_lock(bool);
    auto_lock_timeout: i32 = 0, "system/autoLockTimeout", "autoLockTimeout", auto_lock_timeout_changed, on_auto_lock_timeout_changed, set_auto_lock_timeout(i32);
    show_notification_previews: bool = true, "system/showNotificationPreviews", "showNotificationPreviews", show_notification_previews_changed, on_show_notification_previews_changed, set_show_notification_previews(bool);
    time_format: QString = QString::from(""), "system/timeFormat", "timeFormat", time_format_changed, on_time_format_changed, set_time_format(&QString);
    date_format: QString = QString::from("US"), "system/dateFormat", "dateFormat", date_format_changed, on_date_format_changed, set_date_format(&QString);
    units: QString = QString::from("auto"), "system/units", "units", units_changed, on_units_changed, set_units(&QString);
    ringtone: QString = QString::from(&asset_url(RINGTONE)), "audio/ringtone", "ringtone", ringtone_changed, on_ringtone_changed, set_ringtone(&QString);
    notification_sound: QString = QString::from(&asset_url(NOTIFICATION_SOUND)), "audio/notificationSound", "notificationSound", notification_sound_changed, on_notification_sound_changed, set_notification_sound(&QString);
    alarm_sound: QString = QString::from(&asset_url(ALARM_SOUND)), "audio/alarmSound", "alarmSound", alarm_sound_changed, on_alarm_sound_changed, set_alarm_sound(&QString);
    timer_sound: QString = QString::from(&asset_url(TIMER_SOUND)), "audio/timerSound", "timerSound", timer_sound_changed, on_timer_sound_changed, set_timer_sound(&QString);
    media_volume: f64 = 0.6, "audio/mediaVolume", "mediaVolume", media_volume_changed, on_media_volume_changed, set_media_volume(f64) custom;
    ringtone_volume: f64 = 0.8, "audio/ringtoneVolume", "ringtoneVolume", ringtone_volume_changed, on_ringtone_volume_changed, set_ringtone_volume(f64) custom;
    alarm_volume: f64 = 0.9, "audio/alarmVolume", "alarmVolume", alarm_volume_changed, on_alarm_volume_changed, set_alarm_volume(f64) custom;
    notification_volume: f64 = 0.7, "audio/notificationVolume", "notificationVolume", notification_volume_changed, on_notification_volume_changed, set_notification_volume(f64) custom;
    system_volume: f64 = 0.5, "audio/systemVolume", "systemVolume", system_volume_changed, on_system_volume_changed, set_system_volume(f64) custom;
    dnd_enabled: bool = false, "audio/dndEnabled", "dndEnabled", dnd_enabled_changed, on_dnd_enabled_changed, set_dnd_enabled(bool);
    vibration_enabled: bool = true, "audio/vibrationEnabled", "vibrationEnabled", vibration_enabled_changed, on_vibration_enabled_changed, set_vibration_enabled(bool);
    location_enabled: bool = true, "location/enabled", "locationEnabled", location_enabled_changed, on_location_enabled_changed, set_location_enabled(bool);
    nfc_enabled: bool = true, "nfc/enabled", "nfcEnabled", nfc_enabled_changed, on_nfc_enabled_changed, set_nfc_enabled(bool);
    reduce_motion: bool = false, "accessibility/reduceMotion", "reduceMotion", reduce_motion_changed, on_reduce_motion_changed, set_reduce_motion(bool);
    time_zone: QString = QString::from(&local_zone()), "", "timeZone", time_zone_changed, on_time_zone_changed, set_time_zone(&QString) custom;
    automatic_time: bool = true, "", "automaticTime", automatic_time_changed, on_automatic_time_changed, set_automatic_time(bool) custom;
    automatic_time_zone: bool = true, "time/automaticTimeZone", "automaticTimeZone", automatic_time_zone_changed, on_automatic_time_zone_changed, set_automatic_time_zone(bool);
    audio_profile: QString = QString::from("normal"), "audio/audioProfile", "audioProfile", audio_profile_changed, on_audio_profile_changed, set_audio_profile(&QString);
    screen_timeout: i32 = 30_000, "display/screenTimeout", "screenTimeout", screen_timeout_changed, on_screen_timeout_changed, set_screen_timeout(i32);
    auto_brightness: bool = true, "display/autoBrightness", "autoBrightness", auto_brightness_changed, on_auto_brightness_changed, set_auto_brightness(bool);
    nightshade_enabled: bool = false, "display/nightshade", "nightshadeEnabled", nightshade_enabled_changed, on_nightshade_enabled_changed, set_nightshade_enabled(bool);
    double_tap_to_wake: bool = true, "display/doubleTapToWake", "doubleTapToWake", double_tap_to_wake_changed, on_double_tap_to_wake_changed, set_double_tap_to_wake(bool);
    nightshade_from: i32 = 22 * 60, "display/nightshadeFrom", "nightshadeFrom", nightshade_from_changed, on_nightshade_from_changed, set_nightshade_from(i32);
    nightshade_to: i32 = 7 * 60, "display/nightshadeTo", "nightshadeTo", nightshade_to_changed, on_nightshade_to_changed, set_nightshade_to(i32);
    nightshade_items: QStringList = string_list(&["clock".into(), "battery".into(), "weather".into(), "notifications".into()]), "display/nightshadeItems", "nightshadeItems", nightshade_items_changed, on_nightshade_items_changed, set_nightshade_items(&QStringList);
    nightshade_tint: QString = QString::from("red"), "display/nightshadeTint", "nightshadeTint", nightshade_tint_changed, on_nightshade_tint_changed, set_nightshade_tint(&QString);
    status_bar_clock_position: QString = QString::from("center"), "display/statusBarClockPosition", "statusBarClockPosition", status_bar_clock_position_changed, on_status_bar_clock_position_changed, set_status_bar_clock_position(&QString) custom;
    show_notifications_on_lock_screen: bool = true, "notifications/showOnLockScreen", "showNotificationsOnLockScreen", show_notifications_on_lock_screen_changed, on_show_notifications_on_lock_screen_changed, set_show_notifications_on_lock_screen(bool);
    filter_mobile_friendly_apps: bool = true, "apps/filterMobileFriendly", "filterMobileFriendlyApps", filter_mobile_friendly_apps_changed, on_filter_mobile_friendly_apps_changed, set_filter_mobile_friendly_apps(bool);
    hidden_apps: QStringList = string_list(&["terminal".into(), "test".into()]), "apps/hiddenApps", "hiddenApps", hidden_apps_changed, on_hidden_apps_changed, set_hidden_apps(&QStringList);
    app_sort_order: QString = QString::from("alphabetical"), "apps/sortOrder", "appSortOrder", app_sort_order_changed, on_app_sort_order_changed, set_app_sort_order(&QString);
    // The key between the volume keys: "camera", "pilot", "pilot-voice" or "none".
    assist_key_press: QString = QString::from("camera"), "keys/assistPress", "assistKeyPress", assist_key_press_changed, on_assist_key_press_changed, set_assist_key_press(&QString);
    assist_key_hold: QString = QString::from("pilot-voice"), "keys/assistHold", "assistKeyHold", assist_key_hold_changed, on_assist_key_hold_changed, set_assist_key_hold(&QString);
    // Pilot, the assistant: off, it and the models it runs on stay stopped.
    pilot_enabled: bool = true, "pilot/enabled", "pilotEnabled", pilot_enabled_changed, on_pilot_enabled_changed, set_pilot_enabled(bool);
    // The privacy switch: "silent", else what it cuts, of "microphone,camera,location".
    privacy_switch: QString = QString::from("microphone,camera,location"), "keys/privacySwitch", "privacySwitch", privacy_switch_changed, on_privacy_switch_changed, set_privacy_switch(&QString);
    // The keyboard's trackpad: "gesture" (scroll, caret, Enter) or "mouse" (pointer).
    trackpad_mode: QString = QString::from("gesture"), "keys/trackpadMode", "trackpadMode", trackpad_mode_changed, on_trackpad_mode_changed, set_trackpad_mode(&QString);
    trackpad_natural_scroll: bool = true, "keys/trackpadNaturalScroll", "trackpadNaturalScroll", trackpad_natural_scroll_changed, on_trackpad_natural_scroll_changed, set_trackpad_natural_scroll(bool);
    // How far a swipe goes, 1 (least) to 5; 3 is TrackpadGesture's own tuning.
    trackpad_speed: i32 = 3, "keys/trackpadSpeed", "trackpadSpeed", trackpad_speed_changed, on_trackpad_speed_changed, set_trackpad_speed(i32);
    // In Android apps, swipes are the arrow pad (as a TV remote's), the press OK.
    trackpad_android_arrows: bool = false, "keys/trackpadAndroidArrows", "trackpadAndroidArrows", trackpad_android_arrows_changed, on_trackpad_android_arrows_changed, set_trackpad_android_arrows(bool);
    // Shown at first, as setup teaches it; hidden from Settings where keys do its work.
    show_navigation_bar: bool = true, "ui/showNavigationBar", "showNavigationBar", show_navigation_bar_changed, on_show_navigation_bar_changed, set_show_navigation_bar(bool);
    app_grid_columns: i32 = 0, "apps/gridColumns", "appGridColumns", app_grid_columns_changed, on_app_grid_columns_changed, set_app_grid_columns(i32);
    search_native_apps: bool = true, "apps/searchNativeApps", "searchNativeApps", search_native_apps_changed, on_search_native_apps_changed, set_search_native_apps(bool);
    show_notification_badges: bool = true, "apps/showBadges", "showNotificationBadges", show_notification_badges_changed, on_show_notification_badges_changed, set_show_notification_badges(bool);
    app_notification_settings: Map = Map::default(), "notifications/appSettings", "appNotificationSettings", app_notification_settings_changed, on_app_notification_settings_changed, set_app_notification_settings(&Map);
    // Hold a letter on the home screen to open its app: letter to app id.
    speed_keys: Map = speed_key_defaults(), "keys/speed", "speedKeys", speed_keys_changed, on_speed_keys_changed, set_speed_keys(&Map);
    // Settings > Keyboard > Key remapping: evdev code to "key:<code>", "app:<id>" or "action:<name>".
    key_remaps: Map = Map::default(), "keys/remap", "keyRemaps", key_remaps_changed, on_key_remaps_changed, set_key_remaps(&Map);
    // The next key pressed is the Settings app's to map (KeyCaptured), not typed.
    key_capture: bool = false, "", "keyCapture", key_capture_changed, on_key_capture_changed, set_key_capture(bool);
    show_frequent_apps: bool = false, "apps/showFrequentApps", "showFrequentApps", show_frequent_apps_changed, on_show_frequent_apps_changed, set_show_frequent_apps(bool);
    default_apps: Map = Map::default(), "", "defaultApps", default_apps_changed, on_default_apps_changed, set_default_apps(&Map);
    first_run_complete: bool = false, "system/firstRunComplete", "firstRunComplete", first_run_complete_changed, on_first_run_complete_changed, set_first_run_complete(bool);
    enabled_quick_settings_tiles: QStringList = string_list(&tiles()), "quicksettings/tiles", "enabledQuickSettingsTiles", enabled_quick_settings_tiles_changed, on_enabled_quick_settings_tiles_changed, set_enabled_quick_settings_tiles(&QStringList);
    quick_settings_tile_order: QStringList = string_list(&tiles()), "quicksettings/tileOrder", "quickSettingsTileOrder", quick_settings_tile_order_changed, on_quick_settings_tile_order_changed, set_quick_settings_tile_order(&QStringList);
    keyboard_auto_correction: bool = true, "keyboard/autoCorrection", "keyboardAutoCorrection", keyboard_auto_correction_changed, on_keyboard_auto_correction_changed, set_keyboard_auto_correction(bool);
    keyboard_auto_capitalize: bool = true, "keyboard/autoCapitalize", "keyboardAutoCapitalize", keyboard_auto_capitalize_changed, on_keyboard_auto_capitalize_changed, set_keyboard_auto_capitalize(bool);
    keyboard_predictive_text: bool = true, "keyboard/predictiveText", "keyboardPredictiveText", keyboard_predictive_text_changed, on_keyboard_predictive_text_changed, set_keyboard_predictive_text(bool);
    keyboard_swipe_typing: bool = true, "keyboard/swipeTyping", "keyboardSwipeTyping", keyboard_swipe_typing_changed, on_keyboard_swipe_typing_changed, set_keyboard_swipe_typing(bool);
    keyboard_haptic_strength: QString = QString::from("medium"), "keyboard/hapticStrength", "keyboardHapticStrength", keyboard_haptic_strength_changed, on_keyboard_haptic_strength_changed, set_keyboard_haptic_strength(&QString);
    keyboard_language: QString = QString::from("en_US"), "keyboard/language", "keyboardLanguage", keyboard_language_changed, on_keyboard_language_changed, set_keyboard_language(&QString);
    language: QString = QString::default(), "system/language", "language", language_changed, on_language_changed, set_language(&QString);
    unified_push_fallback_enabled: bool = false, "notifications/unifiedPushFallback", "unifiedPushFallbackEnabled", unified_push_fallback_enabled_changed, on_unified_push_fallback_enabled_changed, set_unified_push_fallback_enabled(bool);
    // The ambience's colours in GTK, KDE and Android apps, and the Flatpaks left without them.
    gtk_theming: bool = true, "theming/gtk", "gtkTheming", gtk_theming_changed, on_gtk_theming_changed, set_gtk_theming(bool);
    kde_theming: bool = true, "theming/kde", "kdeTheming", kde_theming_changed, on_kde_theming_changed, set_kde_theming(bool);
    android_theming: bool = true, "theming/android", "androidTheming", android_theming_changed, on_android_theming_changed, set_android_theming(bool);
    unthemed_apps: QStringList = string_list(&[]), "theming/unthemedApps", "unthemedApps", unthemed_apps_changed, on_unthemed_apps_changed, set_unthemed_apps(&QStringList);
    notification_light: bool = true, "notifications/light", "notificationLight", notification_light_changed, on_notification_light_changed, set_notification_light(bool);
    has_notification_light: bool = crate::status_led::present(), "", "hasNotificationLight", has_notification_light_changed, on_has_notification_light_changed, set_has_notification_light(bool);
    // The apps that do not light it.
    unlit_apps: QStringList = string_list(&[]), "notifications/unlitApps", "unlitApps", unlit_apps_changed, on_unlit_apps_changed, set_unlit_apps(&QStringList);
    // A back cover that brings an ambience: worn while the cover is on, and
    // the cover's name then.
    follow_cover: bool = true, "cover/follow", "followCover", follow_cover_changed, on_follow_cover_changed, set_follow_cover(bool);
    cover_name: QString = QString::default(), "", "coverName", cover_name_changed, on_cover_name_changed, set_cover_name(&QString);
    // It has a light behind its logo.
    cover_lit: bool = false, "", "coverLit", cover_lit_changed, on_cover_lit_changed, set_cover_lit(bool);
}

impl Settings {
    fn key_captured(self: Pin<&mut Self>, code: i32) {
        self.set_key_capture(false);
        ipc::signal("Settings", "KeyCaptured", (code,));
    }

    #[allow(clippy::unused_self, reason = "the property getter takes the object")]
    fn available_languages(&self) -> QList<QVariant> {
        qvariant::languages()
    }

    fn nightshade_due(&self, plugged_in: bool, in_call: bool, minute: i32) -> bool {
        nightshade_due(
            self.nightshade_enabled,
            plugged_in,
            in_call,
            (self.nightshade_from, self.nightshade_to),
            minute,
        )
    }
}

fn nightshade_due(
    enabled: bool,
    plugged_in: bool,
    in_call: bool,
    (from, to): (i32, i32),
    minute: i32,
) -> bool {
    enabled && plugged_in && !in_call && within(from, to, minute)
}

/// Whether `minute` falls from `from` up to `to`, all minutes after midnight;
/// a span past midnight runs into the next day, and one that ends where it
/// starts is empty, as the night light's.
fn within(from: i32, to: i32, minute: i32) -> bool {
    let (from, to, minute) = (
        from.rem_euclid(1440),
        to.rem_euclid(1440),
        minute.rem_euclid(1440),
    );
    if from <= to {
        from <= minute && minute < to
    } else {
        minute >= from || minute < to
    }
}

/// `MarathonQuickSettings.qml`'s tile ids.
fn tiles() -> Vec<String> {
    [
        "wifi",
        "cellular",
        "bluetooth",
        "airplane",
        "silent",
        "torch",
        "location",
        "hotspot",
        "nightlight",
        "rotation",
        "autobrightness",
        "trackpad",
        "vibration",
        "power",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Where the shell's wallpapers and sounds are installed.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var("MARATHON_DATA_DIR")
        .ok()
        .filter(|d| !d.trim().is_empty())
    {
        return Some(PathBuf::from(dir.trim()));
    }
    [
        PathBuf::from("/usr/share/marathon-shell"),
        dirs::home().join(".local/share/marathon-shell"),
    ]
    .into_iter()
    .find(|d| d.is_dir())
}

fn file_url(path: &Path) -> String {
    QUrl::from_local_file(&QString::from(&*path.to_string_lossy())).to_string()
}

/// The model as the firmware names it, the default device name as on Android.
fn model_name() -> String {
    [
        "/sys/firmware/devicetree/base/model",
        "/sys/devices/virtual/dmi/id/product_name",
    ]
    .into_iter()
    .filter_map(|path| fs::read_to_string(path).ok())
    .map(|name| {
        name.trim_matches(|c: char| c == '\0' || c.is_whitespace())
            .to_owned()
    })
    .find(|name| !name.is_empty())
    .unwrap_or_else(|| "Marathon OS".to_owned())
}

/// An installed asset's file URL, else the wallpaper built into the shell.
pub fn asset_url(relative: &str) -> String {
    if let Some(path) = data_dir().map(|d| d.join(relative)).filter(|p| p.exists()) {
        return file_url(&path);
    }
    relative.strip_prefix("wallpapers/").map_or_else(
        || relative.to_owned(),
        |file| format!("qrc:/wallpapers/{file}"),
    )
}

/// A built-in wallpaper or sound of an older image, at its installed path.
fn installed(path: &str) -> Option<String> {
    let relative = path
        .strip_prefix("qrc:/wallpapers/")
        .map(|f| format!("wallpapers/{f}"))
        .or_else(|| {
            path.strip_prefix("qrc:/sounds/resources/sounds/")
                .map(|f| format!("sounds/{f}"))
        })?;
    let file = data_dir()?.join(relative);
    file.exists().then(|| file_url(&file))
}

const RINGTONE: &str = "sounds/ringtones/ridgeline.ogg";
const NOTIFICATION_SOUND: &str = "sounds/notifications/crest.ogg";
const ALARM_SOUND: &str = "sounds/alarms/first-light.ogg";
const TIMER_SOUND: &str = "sounds/timers/hourglass.ogg";

/// The nearest Marathon sound to each BlackBerry 10 sound the shell shipped
/// until it had its own; the rest become the default.
const BB10_SOUNDS: &[(&str, &str)] = &[
    ("bbpro1", "ringtones/switchboard"),
    ("bbpro2", "ringtones/switchboard"),
    ("bbpro3", "ringtones/switchboard"),
    ("bbpro4", "ringtones/switchboard"),
    ("classicphone", "ringtones/switchboard"),
    ("tranquility", "ringtones/harbour"),
    ("levitate", "ringtones/second-wind"),
    ("soar", "ringtones/second-wind"),
    ("fresh", "ringtones/second-wind"),
    ("epiphany", "ringtones/meridian"),
    ("radiant", "ringtones/meridian"),
    ("nimblebeat", "ringtones/tempo"),
    ("lively", "ringtones/tempo"),
    ("calypso", "ringtones/tempo"),
    ("asianmorning", "ringtones/long-run"),
    ("smoothlatin", "ringtones/lantern"),
    ("pianola", "ringtones/lantern"),
    ("bikebell", "notifications/glint"),
    ("crystal", "notifications/glint"),
    ("glimmer", "notifications/glint"),
    ("sparkle", "notifications/glint"),
    ("brief", "notifications/pebble"),
    ("tight", "notifications/pebble"),
    ("keen", "notifications/pebble"),
    ("eager", "notifications/ripple"),
    ("lightspeed", "notifications/ripple"),
    ("vivid", "notifications/ripple"),
    ("warm", "notifications/nudge"),
    ("contentment", "notifications/nudge"),
    ("chigong", "notifications/waypoint"),
    ("bbm_ping", "notifications/waypoint"),
    ("sonar", "notifications/droplet"),
    ("pure", "notifications/droplet"),
    ("greeter", "notifications/signal"),
    ("present", "notifications/signal"),
    ("alarm_earlyriser", "alarms/daybreak"),
    ("alarm_transition", "alarms/lighthouse"),
    ("alarm_antelope", "alarms/pacer"),
    ("alarm_definite", "alarms/carillon"),
    ("alarm_bbproalarm", "alarms/reveille"),
    ("alarm_electronic", "alarms/reveille"),
    ("alarm_highalert", "alarms/reveille"),
    ("alarm_vintagealarm", "alarms/reveille"),
];

/// What a removed BlackBerry 10 sound becomes, so a ringtone or alarm never
/// falls silent.
#[derive(Debug, PartialEq)]
enum Replacement {
    Nearest(String),
    Default,
}

/// `None` for a sound that is not a removed BlackBerry 10 one.
fn replaced_sound(key: &str, sound: &str) -> Option<Replacement> {
    let path = if sound.starts_with("file:") {
        QUrl::from(&QString::from(sound))
            .to_local_file_or_default()
            .to_string()
    } else {
        sound.to_owned()
    };
    let file = Path::new(&path);
    let bb10 = file.extension().is_some_and(|e| e == "wav")
        && file
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|dir| dir == "sounds");
    if !bb10 || file.exists() {
        return None;
    }
    let category = match key {
        "audio/ringtone" => "ringtones/",
        "audio/notificationSound" => "notifications/",
        _ => "alarms/",
    };
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    Some(
        BB10_SOUNDS
            .iter()
            .find(|(old, new)| *old == stem && new.starts_with(category))
            .map_or(Replacement::Default, |(_, new)| {
                Replacement::Nearest(asset_url(&format!("sounds/{new}.ogg")))
            }),
    )
}

/// The sounds installed under `sounds/<dir>`, as file URLs.
fn sounds(dirs: &[&str]) -> QStringList {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path
                .extension()
                .is_some_and(|e| ["wav", "ogg", "mp3", "m4a"].iter().any(|x| e == *x))
            {
                out.push(path);
            }
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        let mut files = Vec::new();
        if let Some(base) = data_dir() {
            walk(&base.join("sounds").join(dir), &mut files);
        }
        files.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        found.extend(files.iter().map(|p| file_url(p)));
    }
    string_list(&found)
}

const SCREEN_TIMEOUTS: [(&str, i32); 5] = [
    ("30 seconds", 30_000),
    ("1 minute", 60_000),
    ("2 minutes", 120_000),
    ("5 minutes", 300_000),
    ("Never", 0),
];

/// `file:///usr/share/sounds/ring_old_phone.ogg` is "Old Phone".
fn sound_name(path: &str) -> String {
    let path = path.strip_prefix("file://").unwrap_or(path);
    let file = path.rsplit('/').next().unwrap_or(path);
    let base = file
        .split('.')
        .next()
        .unwrap_or(file)
        .replace("alarm_", "")
        .replace("ring_", "");
    base.split(['_', '-', ' '])
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

extern "C" {
    fn tzset();
}

/// libc keeps the zone it read at start; local time and children follow `TZ`.
fn follow_zone(zone: &str) {
    std::env::set_var("TZ", format!(":{zone}"));
    // SAFETY: tzset only rereads TZ, on the GUI thread like every local-time call.
    unsafe { tzset() };
}

#[zbus::proxy(
    interface = "org.freedesktop.timedate1",
    default_service = "org.freedesktop.timedate1",
    default_path = "/org/freedesktop/timedate1"
)]
trait Timedate {
    fn set_timezone(&self, timezone: &str, interactive: bool) -> zbus::Result<()>;
    #[zbus(name = "SetNTP")]
    fn set_ntp(&self, use_ntp: bool, interactive: bool) -> zbus::Result<()>;
    fn set_time(&self, usec_utc: i64, relative: bool, interactive: bool) -> zbus::Result<()>;
    #[zbus(property)]
    fn timezone(&self) -> zbus::Result<String>;
    #[zbus(property, name = "NTP")]
    fn ntp(&self) -> zbus::Result<bool>;
}

#[zbus::proxy(
    interface = "org.freedesktop.hostname1",
    default_service = "org.freedesktop.hostname1",
    default_path = "/org/freedesktop/hostname1"
)]
trait Hostname {
    fn set_pretty_hostname(&self, hostname: &str, interactive: bool) -> zbus::Result<()>;
}

async fn timedate() -> zbus::Result<TimedateProxy<'static>> {
    TimedateProxy::new(&io::system_bus().await?).await
}

type Qt = cxx_qt::CxxQtThread<Settings>;

static QT: OnceLock<Qt> = OnceLock::new();

/// Runs `f` on the settings, on the GUI thread: how the shell's other Rust
/// objects read and change them.
pub(crate) fn with(f: impl FnOnce(Pin<&mut Settings>) + Send + 'static) {
    if let Some(qt) = QT.get() {
        qt.queue(f).ok();
    }
}

pub(crate) fn thread() -> Option<&'static Qt> {
    QT.get()
}

/// `unthemedApps`, for launches off the settings' thread.
static UNTHEMED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn set_unthemed(apps: &QStringList) {
    *UNTHEMED.lock().unwrap_or_else(|_| std::process::abort()) = strings(apps);
}

fn strings(list: &QStringList) -> Vec<String> {
    QList::<QString>::from(list)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Whether `app_id` launches with the ambience's colours.
pub(crate) fn themed(app_id: &str) -> bool {
    !UNTHEMED
        .lock()
        .unwrap_or_else(|_| std::process::abort())
        .iter()
        .any(|id| id == app_id)
}

enum Timedated {
    Ntp(bool),
    Zone(String),
}

/// Runs a timedated change; a refusal resets `reset` and is reported.
fn ask_timedate<F, R>(
    qt: Qt,
    change: F,
    reset: fn(Pin<&mut Settings>),
    done: impl FnOnce(Pin<&mut Settings>) + Send + 'static,
) where
    F: FnOnce(TimedateProxy<'static>) -> R + Send + 'static,
    R: std::future::Future<Output = zbus::Result<()>> + Send,
{
    io::spawn(async move {
        let result = match timedate().await {
            Ok(proxy) => change(proxy).await,
            Err(e) => Err(e),
        };
        qt.queue(move |mut obj| match result {
            Ok(()) => done(obj),
            Err(e) => {
                log::warn("settings", format_args!("timedated: {e}"));
                reset(obj.as_mut());
                obj.date_time_change_failed(&QString::from(&e.to_string()));
            }
        })
        .ok();
    });
}

/// The file's writes, in order, off the GUI thread.
fn writer() -> &'static Sender<String> {
    static WRITER: OnceLock<Sender<String>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (tx, rx) = async_channel::unbounded::<String>();
        io::spawn(async move {
            while let Ok(text) = rx.recv().await {
                if let Err(e) = blocking::unblock(move || write(&text)).await {
                    log::warn("settings", format_args!("cannot save: {e}"));
                }
            }
        });
        tx
    })
}

fn file() -> PathBuf {
    dirs::config().join("marathon-os/Marathon Shell.conf")
}

fn write(text: &str) -> std::io::Result<()> {
    marathon_rt::fs::write_private(&file(), text.as_bytes())
}

impl Drop for SettingsRust {
    fn drop(&mut self) {
        if self.dirty {
            write(&self.ini.render()).ok();
        }
    }
}

impl cxx_qt::Initialize for Settings {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().watch();
        self.as_mut()
            .on_nfc_enabled_changed(|obj| crate::nfc::enable(obj.nfc_enabled))
            .release();
        self.as_mut()
            .on_date_time_change_failed(|_, reason| {
                ipc::signal("Settings", "DateTimeChangeFailed", (reason.to_string(),));
            })
            .release();
        let qt = self.qt_thread();
        QT.set(qt.clone()).ok();
        ipc::export("Settings", Settings1 { qt: qt.clone() });
        io::each_system_bus(move |_| {
            let qt = qt.clone();
            async move {
                let Ok(proxy) = timedate().await else { return };
                let ntp = proxy
                    .receive_ntp_changed()
                    .await
                    .then(|c| async move { c.get().await.ok().map(Timedated::Ntp) });
                let zone = proxy
                    .receive_timezone_changed()
                    .await
                    .then(|c| async move { c.get().await.ok().map(Timedated::Zone) });
                let mut changes = std::pin::pin!(ntp.or(zone));
                if let Ok(on) = proxy.ntp().await {
                    qt.queue(move |obj| obj.timedated(Timedated::Ntp(on))).ok();
                }
                while let Some(change) = changes.next().await {
                    if let Some(change) = change {
                        qt.queue(move |obj| obj.timedated(change)).ok();
                    }
                }
            }
        });
    }
}

macro_rules! volume_setters {
    ($($setter:ident: $field:ident, $changed:ident;)*) => {
        $(pub(crate) fn $setter(mut self: Pin<&mut Self>, value: f64) {
            let value = value.clamp(0.0, 1.0);
            if (self.$field - value).abs() > f64::EPSILON {
                self.as_mut().rust_mut().$field = value;
                self.as_mut().$changed();
            }
        })*
    };
}

impl Settings {
    volume_setters! {
        set_media_volume: media_volume, media_volume_changed;
        set_ringtone_volume: ringtone_volume, ringtone_volume_changed;
        set_alarm_volume: alarm_volume, alarm_volume_changed;
        set_notification_volume: notification_volume, notification_volume_changed;
        set_system_volume: system_volume, system_volume_changed;
    }

    /// Within every scale the first run and Settings offer, and some.
    fn set_user_scale_factor(mut self: Pin<&mut Self>, value: f64) {
        let value = value.clamp(0.5, 2.0);
        if (self.user_scale_factor - value).abs() > f64::EPSILON {
            self.as_mut().rust_mut().user_scale_factor = value;
            self.as_mut().user_scale_factor_changed();
        }
    }

    /// The device profile's, set at load: Settings1 cannot change it.
    #[allow(clippy::unused_self, reason = "the property setter takes the object")]
    fn set_default_user_scale_factor(self: Pin<&mut Self>, _value: f64) {}

    fn set_status_bar_clock_position(mut self: Pin<&mut Self>, value: &QString) {
        if ["left", "center", "right"].contains(&value.to_string().as_str()) {
            set!(
                self,
                status_bar_clock_position,
                status_bar_clock_position_changed,
                value.clone()
            );
        }
    }

    /// Also Bluetooth's and the network's name for the device.
    fn set_device_name(mut self: Pin<&mut Self>, value: &QString) {
        if self.device_name == *value {
            return;
        }
        self.as_mut().rust_mut().device_name = value.clone();
        self.as_mut().device_name_changed();
        let name = value.to_string();
        io::spawn(async move {
            let set = async {
                HostnameProxy::new(&io::system_bus().await?)
                    .await?
                    .set_pretty_hostname(&name, false)
                    .await
            };
            if let Err(e) = set.await {
                log::warn("settings", format_args!("SetPrettyHostname: {e}"));
            }
        });
    }

    fn set_time_zone(self: Pin<&mut Self>, value: &QString) {
        let zone = value.to_string();
        let known = Path::new("/usr/share/zoneinfo").join(&zone).is_file();
        if zone.is_empty() || !known || self.time_zone == *value {
            return;
        }
        let asked = zone.clone();
        ask_timedate(
            self.qt_thread(),
            move |p| async move { p.set_timezone(&asked, false).await },
            Settings::time_zone_changed,
            move |mut obj| {
                follow_zone(&zone);
                set!(obj, time_zone, time_zone_changed, QString::from(&zone));
            },
        );
    }

    fn set_automatic_time(self: Pin<&mut Self>, value: bool) {
        ask_timedate(
            self.qt_thread(),
            move |p| async move { p.set_ntp(value, false).await },
            Settings::automatic_time_changed,
            move |mut obj| {
                set!(obj, automatic_time, automatic_time_changed, value);
            },
        );
    }

    fn set_system_time(&self, msecs: i64) {
        ask_timedate(
            self.qt_thread(),
            move |p| async move { p.set_time(msecs * 1000, false, false).await },
            |_| {},
            |_| {},
        );
    }

    fn timedated(mut self: Pin<&mut Self>, change: Timedated) {
        match change {
            Timedated::Ntp(on) => set!(self, automatic_time, automatic_time_changed, on),
            Timedated::Zone(zone) => set!(self, time_zone, time_zone_changed, QString::from(&zone)),
        }
    }

    fn allow_light(&self) {
        let on = self.notification_light && !self.dnd_enabled;
        crate::status_led::allow(on, strings(&self.unlit_apps));
    }

    fn load(mut self: Pin<&mut Self>, screen_timeout: i32, user_scale: f64) {
        let mut ini = fs::read_to_string(file()).map_or_default(|t| Ini::parse(&t));
        let migrated = migrate(&mut ini);
        let mut rust = self.as_mut().rust_mut();
        rust.ini = ini;
        rust.screen_timeout = screen_timeout;
        rust.user_scale_factor = user_scale;
        rust.default_user_scale_factor = user_scale;
        rust.dirty = migrated;
        self.as_mut().read_properties();
        self.as_mut().resolve_units();
        crate::nfc::enable(self.nfc_enabled);
        crate::portal::set_theming(self.gtk_theming, self.kde_theming);
        set_unthemed(&self.unthemed_apps);
        self.allow_light();
        crate::cover::watch();
        // Every "open in default..." resolves to one of Marathon's own apps
        // until the user picks another; an empty saved choice is none.
        let mut apps = Map::default();
        for (role, key, default) in DEFAULT_APPS {
            let saved = self
                .ini
                .0
                .get(key)
                .and_then(Value::as_text)
                .filter(|s| !s.is_empty() || default.is_empty());
            apps.insert(
                QString::from(role),
                QVariant::from(&QString::from(&saved.unwrap_or_else(|| default.to_owned()))),
            );
        }
        self.as_mut().rust_mut().default_apps = apps;
        self.as_mut().write_properties();
        if migrated {
            self.save_soon();
        }
    }

    /// A property changed: the file follows, and so do the clients.
    fn changed(mut self: Pin<&mut Self>, name: &'static str) {
        self.as_mut().write_properties();
        if name == "defaultApps" {
            let mut rust = self.as_mut().rust_mut();
            for (role, key, _) in DEFAULT_APPS {
                let app = rust
                    .default_apps
                    .get(&QString::from(role))
                    .and_then(|v| v.value::<QString>())
                    .unwrap_or_default();
                rust.ini
                    .0
                    .insert(key.to_owned(), Value::Text(app.to_string()));
            }
        }
        if let Some(value) = state(&self).remove(name) {
            ipc::signal("Settings", "PropertyChanged", (name.to_owned(), value));
        }
        if matches!(name, "dndEnabled" | "audioProfile") {
            crate::audio::push_state();
        }
        if name == "audioProfile" {
            crate::audio::profile_changed(self.audio_profile().to_string());
        }
        if matches!(name, "units" | "timeZone") {
            self.as_mut().resolve_units();
        }
        if name == "language" {
            crate::i18n::select(&self.language().to_string());
        }
        if matches!(name, "gtkTheming" | "kdeTheming") {
            crate::portal::set_theming(self.gtk_theming, self.kde_theming);
        }
        if name == "unthemedApps" {
            set_unthemed(&self.unthemed_apps);
        }
        if matches!(name, "dndEnabled" | "notificationLight" | "unlitApps") {
            self.allow_light();
        }
        if name == "followCover" {
            crate::cover::settle(self.as_mut());
        }
        self.save_soon();
    }

    fn resolve_units(mut self: Pin<&mut Self>) {
        let units = Units::resolve(&self.units.to_string(), &self.time_zone.to_string());
        set!(self, fahrenheit, fahrenheit_changed, units.fahrenheit);
        set!(
            self,
            miles_per_hour,
            miles_per_hour_changed,
            units.miles_per_hour
        );
    }

    /// The file is rewritten once a burst of changes (a volume drag) settles.
    fn save_soon(mut self: Pin<&mut Self>) {
        let generation = {
            let mut rust = self.as_mut().rust_mut();
            rust.dirty = true;
            rust.saves += 1;
            rust.saves
        };
        let qt = self.qt_thread();
        io::spawn(async move {
            Timer::after(Duration::from_millis(500)).await;
            qt.queue(move |mut obj| {
                if obj.saves == generation {
                    obj.as_mut().rust_mut().dirty = false;
                    writer().try_send(obj.ini.render()).ok();
                }
            })
            .ok();
        });
    }

    pub(crate) fn get(&self, key: &QString, default_value: &QVariant) -> QVariant {
        match self.ini.0.get(&key.to_string()) {
            Some(Value::Invalid) | None => default_value.clone(),
            Some(value) => qvariant::to_qt(&value.to_dbus()),
        }
    }

    pub(crate) fn set(mut self: Pin<&mut Self>, key: &QString, value: &QVariant) {
        let Some(value) = qvariant::from_qt(value).filter(|_| storable(value)) else {
            return log::warn(
                "settings",
                format_args!("cannot store {key}: not a settings type"),
            );
        };
        self.as_mut()
            .rust_mut()
            .ini
            .0
            .insert(key.to_string(), Value::from_dbus(&value));
        self.save_soon();
    }

    pub(crate) fn sync(&self) {
        if let Err(e) = write(&self.ini.render()) {
            log::warn("settings", format_args!("cannot save: {e}"));
        }
    }

    pub(crate) fn is_notifications_enabled_for_app(&self, app_id: &QString) -> bool {
        app_id.is_empty()
            || self
                .app_notification_settings
                .get(app_id)
                .and_then(|v| v.value::<bool>())
                .unwrap_or(true)
    }

    pub(crate) fn remove_app_keys(mut self: Pin<&mut Self>, app_id: &QString) {
        if !app_id.is_empty() {
            self.as_mut()
                .rust_mut()
                .ini
                .remove_tree(&app_id.to_string());
            self.save_soon();
        }
    }
}

/// Whether every part of `value` is a type the file keeps.
fn storable(value: &QVariant) -> bool {
    use cxx_qt_lib::QMetaTypeType as T;
    match value.type_id() {
        T::QVariantList => value
            .value::<QList<QVariant>>()
            .is_some_and(|l| l.iter().all(storable)),
        T::QVariantMap => value
            .value::<Map>()
            .is_some_and(|m| m.iter().all(|(_, v)| storable(v))),
        T::UnknownType
        | T::Bool
        | T::Int
        | T::UInt
        | T::LongLong
        | T::ULongLong
        | T::Double
        | T::QString
        | T::QStringList => true,
        _ => false,
    }
}

/// The file's older shapes, brought up to date; true if any was.
/// Once only: the Silent tile was Do Not Disturb. What was turned on there
/// becomes Silent, which mutes sounds and keeps banners and vibration.
fn split_silent(ini: &mut Ini) -> bool {
    if ini.0.get("audio/silentSplit").and_then(Value::as_bool) == Some(true) {
        return false;
    }
    if ini.0.get("audio/dndEnabled").and_then(Value::as_bool) == Some(true) {
        ini.0
            .insert("audio/audioProfile".into(), Value::Text("silent".into()));
        ini.0.insert("audio/dndEnabled".into(), Value::Bool(false));
    }
    for key in ["quicksettings/tiles", "quicksettings/tileOrder"] {
        if let Some(tiles) = ini.0.get(key).map(Value::as_list) {
            let tiles = tiles
                .into_iter()
                .map(|t| if t == "dnd" { "silent".to_owned() } else { t })
                .collect();
            ini.0.insert(key.into(), Value::List(tiles));
        }
    }
    ini.0.insert("audio/silentSplit".into(), Value::Bool(true));
    true
}

/// The built-in browser is gone: a saved choice of it falls back to Pacific.
fn forget_built_in_browser(ini: &mut Ini) -> bool {
    let saved = ini.0.get("apps/defaultBrowser").and_then(Value::as_text);
    saved.as_deref() == Some("browser") && ini.0.remove("apps/defaultBrowser").is_some()
}

/// Once only: the default was 5 minutes, saved like a choice. Dropping it
/// gives the device's default; a 5 minutes picked again stays.
fn drop_old_screen_timeout(ini: &mut Ini) -> bool {
    let done = "display/screenTimeoutDefault30s";
    if ini.0.get(done).and_then(Value::as_bool).unwrap_or(false) {
        return false;
    }
    if ini.0.get("display/screenTimeout").and_then(Value::as_i64) == Some(300_000) {
        ini.0.remove("display/screenTimeout");
    }
    ini.0.insert(done.into(), Value::Bool(true));
    true
}

fn migrate(ini: &mut Ini) -> bool {
    let mut changed = false;
    let flag = |ini: &Ini, key: &str| ini.0.get(key).and_then(Value::as_bool).unwrap_or(false);
    // Before the lock delay, autoLock off meant "don't lock on idle": those
    // users get the longest delay.
    if !flag(ini, "system/autoLockTimeoutMigrated") {
        let auto_lock = ini
            .0
            .get("system/autoLock")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        ini.0.insert(
            "system/autoLockTimeout".into(),
            Value::Int(if auto_lock { 0 } else { 300 }),
        );
        ini.0
            .insert("system/autoLockTimeoutMigrated".into(), Value::Bool(true));
        changed = true;
    }
    // Once only: older images saved "Marathon OS" as the name before it
    // defaulted to the model.
    if !flag(ini, "system/deviceNameModelDefault") {
        if ini
            .0
            .get("system/deviceName")
            .and_then(Value::as_text)
            .as_deref()
            == Some("Marathon OS")
        {
            ini.0.remove("system/deviceName");
        }
        ini.0
            .insert("system/deviceNameModelDefault".into(), Value::Bool(true));
        changed = true;
    }
    changed |= forget_built_in_browser(ini);
    // Once only: a tile added after the list was saved starts shown.
    if !flag(ini, "quicksettings/trackpadTileAdded") {
        if let Some(mut tiles) = ini.0.get("quicksettings/tiles").map(Value::as_list) {
            if !tiles.iter().any(|t| t == "trackpad") {
                let at = tiles
                    .iter()
                    .position(|t| t == "vibration")
                    .unwrap_or(tiles.len());
                tiles.insert(at, "trackpad".to_owned());
                ini.0
                    .insert("quicksettings/tiles".into(), Value::List(tiles));
            }
        }
        ini.0
            .insert("quicksettings/trackpadTileAdded".into(), Value::Bool(true));
        changed = true;
    }
    changed |= split_silent(ini);
    changed |= drop_old_screen_timeout(ini);
    // Once only: the bar started hidden on phones with navigation keys,
    // saved as if chosen; it starts shown again.
    if !flag(ini, "ui/navigationBarShownByDefault") {
        ini.0.remove("ui/showNavigationBar");
        ini.0
            .insert("ui/navigationBarShownByDefault".into(), Value::Bool(true));
        changed = true;
    }
    // Once only: speed keys shipped after the list was saved are added
    // where the person has none of their own.
    if !flag(ini, "keys/speedKeysAdded") {
        if let Some(Value::Map(keys)) = ini.0.get_mut("keys/speed") {
            for (letter, app) in SPEED_KEYS {
                if SPEED_KEYS_ADDED.contains(&letter) {
                    keys.entry(letter.to_owned())
                        .or_insert_with(|| Value::Text(app.to_owned()));
                }
            }
        }
        ini.0
            .insert("keys/speedKeysAdded".into(), Value::Bool(true));
        changed = true;
    }
    // Once only, so a developer who unhides the Test Suite keeps it.
    if !flag(ini, "apps/testHiddenByDefault") {
        let mut hidden = ini
            .0
            .get("apps/hiddenApps")
            .map_or_else(|| vec!["terminal".to_owned()], Value::as_list);
        if !hidden.iter().any(|a| a == "test") {
            hidden.push("test".to_owned());
        }
        ini.0.insert("apps/hiddenApps".into(), Value::List(hidden));
        ini.0
            .insert("apps/testHiddenByDefault".into(), Value::Bool(true));
        changed = true;
    }
    for key in [
        "ui/wallpaperPath",
        "audio/ringtone",
        "audio/notificationSound",
        "audio/alarmSound",
    ] {
        if let Some(file) = ini
            .0
            .get(key)
            .and_then(Value::as_text)
            .and_then(|p| installed(&p))
        {
            ini.0.insert(key.into(), Value::Text(file));
            changed = true;
        }
    }
    migrate_sounds(ini) || changed
}

fn migrate_sounds(ini: &mut Ini) -> bool {
    let mut changed = false;
    for key in [
        "audio/ringtone",
        "audio/notificationSound",
        "audio/alarmSound",
    ] {
        let saved = ini.0.get(key).and_then(Value::as_text);
        match saved.and_then(|sound| replaced_sound(key, &sound)) {
            Some(Replacement::Nearest(file)) => ini.0.insert(key.into(), Value::Text(file)),
            Some(Replacement::Default) => ini.0.remove(key),
            None => continue,
        };
        changed = true;
    }
    changed
}

/// Moves Android apps' ids from `from` to `to` in the hidden apps, the
/// default apps and the per-app notification settings.
///
/// # Errors
/// The file cannot be read or written.
pub fn rename_app_ids(from: &str, to: &str) -> std::io::Result<()> {
    let text = match fs::read_to_string(file()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        text => text?,
    };
    let mut ini = Ini::parse(&text);
    let rename = |id: &str| app_ids::renamed(id, from, to);
    let mut changed = false;
    let hidden = ini.0.get("apps/hiddenApps").map(Value::as_list);
    if let Some(hidden) = hidden.filter(|ids| ids.iter().any(|id| id.starts_with(from))) {
        let mut next = Vec::with_capacity(hidden.len());
        for id in hidden {
            next.push(rename(&id).unwrap_or(id));
        }
        ini.0.insert("apps/hiddenApps".into(), Value::List(next));
        changed = true;
    }
    for (_, key, _) in DEFAULT_APPS {
        if let Some(id) = ini
            .0
            .get(key)
            .and_then(Value::as_text)
            .and_then(|id| rename(&id))
        {
            ini.0.insert(key.into(), Value::Text(id));
            changed = true;
        }
    }
    if let Some(Value::Map(apps)) = ini.0.get_mut("notifications/appSettings") {
        let mut next = BTreeMap::new();
        for (id, value) in std::mem::take(apps) {
            let new = rename(&id);
            changed |= new.is_some();
            next.insert(new.unwrap_or(id), value);
        }
        *apps = next;
    }
    if changed {
        write(&ini.render())?;
    }
    Ok(())
}

/// Role, the file's key and Marathon's own app for it.
const DEFAULT_APPS: [(&str, &str, &str); 9] = [
    ("browser", "apps/defaultBrowser", "shipwright-pacific"),
    ("dialer", "apps/defaultDialer", "phone"),
    ("messaging", "apps/defaultMessaging", "messages"),
    ("email", "apps/defaultEmail", "email"),
    ("camera", "apps/defaultCamera", "camera"),
    ("gallery", "apps/defaultGallery", "gallery"),
    ("music", "apps/defaultMusic", "music"),
    ("video", "apps/defaultVideo", ""),
    ("files", "apps/defaultFiles", ""),
];

#[derive(Clone)]
struct Settings1 {
    qt: Qt,
}

async fn system(h: &Header<'_>) -> fdo::Result<()> {
    ipc::admit(h, "Settings", &["system"]).await.map(drop)
}

async fn storage(h: &Header<'_>) -> fdo::Result<()> {
    ipc::admit(h, "Settings.Storage", &["storage"])
        .await
        .map(drop)
}

fn owned(value: &zbus::Variant<'_>) -> fdo::Result<OwnedValue> {
    value
        .try_to_owned()
        .map_err(|e| fdo::Error::Failed(e.to_string()))
}

#[zbus::interface(name = "org.marathonos.Shell.Settings1")]
impl Settings1 {
    /// Every app reads it to size its UI, so it needs no permission.
    async fn get_state(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<State> {
        let sender = h.sender().map_or_default(ToString::to_string);
        if !gate::in_window(&sender, "Settings.GetState") {
            return Err(fdo::Error::LimitsExceeded("Rate limit exceeded".into()));
        }
        ipc::on_gui(&self.qt, |obj| state(&obj)).await
    }

    async fn set_property(
        &self,
        name: String,
        value: OwnedValue,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        system(&h).await?;
        let value = Value::from_dbus(&value);
        let known = ipc::on_gui(&self.qt, move |obj| {
            obj.set_named(&name.clone(), &value)
                .then_some(())
                .ok_or(name)
        })
        .await?;
        known.map_err(|name| fdo::Error::InvalidArgs(format!("Unknown settings property: {name}")))
    }

    async fn available_ringtones(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<Vec<String>> {
        system(&h).await?;
        Ok(QList::<QString>::from(&sounds(&["ringtones"]))
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn available_notification_sounds(
        &self,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        system(&h).await?;
        Ok(QList::<QString>::from(&sounds(&["notifications"]))
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn available_alarm_sounds(
        &self,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        system(&h).await?;
        Ok(QList::<QString>::from(&sounds(&["alarms"]))
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn available_timer_sounds(
        &self,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        system(&h).await?;
        Ok(QList::<QString>::from(&sounds(&["timers"]))
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn screen_timeout_options(
        &self,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        system(&h).await?;
        Ok(SCREEN_TIMEOUTS
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect())
    }

    async fn screen_timeout_value(
        &self,
        option: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<i32> {
        system(&h).await?;
        Ok(SCREEN_TIMEOUTS
            .iter()
            .find(|(name, _)| *name == option)
            .map_or(30_000, |(_, ms)| *ms))
    }

    async fn format_sound_name(
        &self,
        path: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<String> {
        system(&h).await?;
        Ok(sound_name(&path))
    }

    async fn asset_url(
        &self,
        relative_path: String,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<String> {
        system(&h).await?;
        Ok(asset_url(&relative_path))
    }

    /// The caller's own `<appId>/...` keys with "storage", the Calendar's
    /// events (read only) with "calendar", anything with "system".
    async fn get(
        &self,
        key: String,
        default_value: OwnedValue,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<OwnedValue> {
        let caller = ipc::caller(&h).await.unwrap_or_default();
        if !caller.is_empty() && key.starts_with(&format!("{caller}/")) {
            storage(&h).await?;
        } else if key.starts_with("calendar/")
            && (gate::service_or_test(&caller, "calendar") || permissions::has(&caller, "calendar"))
        {
            let sender = h.sender().map_or_default(ToString::to_string);
            if !gate::in_window(&sender, "Settings.Calendar") {
                return Err(fdo::Error::LimitsExceeded("Rate limit exceeded".into()));
            }
        } else {
            system(&h).await?;
        }
        let found = ipc::on_gui(&self.qt, move |obj| {
            obj.ini
                .0
                .get(&key)
                .filter(|v| **v != Value::Invalid)
                .map(Value::to_dbus)
        })
        .await?;
        found.map_or(Ok(default_value), |v| owned(&v))
    }

    async fn set(
        &self,
        key: String,
        value: OwnedValue,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        let caller = ipc::caller(&h).await.unwrap_or_default();
        if !caller.is_empty() && key.starts_with(&format!("{caller}/")) {
            storage(&h).await?;
        } else {
            system(&h).await?;
        }
        let value = Value::from_dbus(&value);
        ipc::on_gui(&self.qt, move |mut obj| {
            obj.as_mut().rust_mut().ini.0.insert(key, value);
            obj.save_soon();
        })
        .await
    }

    async fn sync(&self, #[zbus(header)] h: Header<'_>) -> fdo::Result<()> {
        if system(&h).await.is_err() {
            storage(&h).await?;
        }
        ipc::on_gui(&self.qt, |obj| obj.sync()).await
    }

    async fn set_system_time(
        &self,
        msecs_since_epoch: i64,
        #[zbus(header)] h: Header<'_>,
    ) -> fdo::Result<()> {
        system(&h).await?;
        ipc::on_gui(&self.qt, move |obj| obj.set_system_time(msecs_since_epoch)).await
    }
}

#[cfg(test)]
mod tests {
    use super::{
        migrate, nightshade_due, replaced_sound, sound_name, state, within, Field, Ini,
        Replacement, SettingsRust, Value, ALARM_SOUND, BB10_SOUNDS, NOTIFICATION_SOUND, RINGTONE,
        TIMER_SOUND,
    };
    use cxx_qt_lib::QString;

    #[test]
    fn nightshade_needs_the_switch_the_charger_and_no_call() {
        let hours = (22 * 60, 7 * 60);
        let night = 2 * 60;
        for enabled in [false, true] {
            for plugged_in in [false, true] {
                for in_call in [false, true] {
                    assert_eq!(
                        nightshade_due(enabled, plugged_in, in_call, hours, night),
                        enabled && plugged_in && !in_call,
                        "enabled {enabled}, plugged in {plugged_in}, in a call {in_call}"
                    );
                }
            }
        }
        assert!(!nightshade_due(true, true, false, hours, 12 * 60));
    }

    #[test]
    fn nightshade_hours_across_midnight_run_into_the_morning() {
        let (from, to) = (22 * 60, 7 * 60);
        assert!(within(from, to, 22 * 60));
        assert!(within(from, to, 23 * 60 + 59));
        assert!(within(from, to, 0));
        assert!(within(from, to, 6 * 60 + 59));
        assert!(!within(from, to, 7 * 60));
        assert!(!within(from, to, 12 * 60));
        assert!(!within(from, to, 21 * 60 + 59));
    }

    #[test]
    fn nightshade_hours_within_a_day_and_empty() {
        assert!(within(60, 5 * 60, 60));
        assert!(!within(60, 5 * 60, 5 * 60));
        assert!(!within(60, 5 * 60, 23 * 60));
        assert!(!within(8 * 60, 8 * 60, 8 * 60));
        assert!(within(-120, 25 * 60, 23 * 60), "out-of-range minutes wrap");
    }

    #[test]
    fn apps_read_the_device_default_size() {
        let mut rust = SettingsRust::default();
        rust.default_user_scale_factor = 1.25;
        let shown = state(&rust)
            .remove("defaultUserScaleFactor")
            .map(|v| Value::from_dbus(&v));
        assert_eq!(shown.as_ref().and_then(Value::as_f64), Some(1.25));
    }

    #[test]
    fn the_language_starts_unset_and_round_trips() {
        assert!(SettingsRust::default().language.is_empty());
        let stored = QString::from("de").value();
        assert_eq!(
            QString::read(&stored).map(|l| l.to_string()),
            Some("de".to_owned())
        );
        let ini = Ini::parse("[system]\nlanguage=fr\n");
        assert_eq!(
            ini.0
                .get("system/language")
                .and_then(QString::read)
                .map(|l| l.to_string()),
            Some("fr".to_owned())
        );
    }

    #[test]
    fn the_old_auto_lock_switch_becomes_the_lock_delay() {
        let delay = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            ini.0.get("system/autoLockTimeout").and_then(Value::as_i64)
        };
        assert_eq!(delay(""), Some(0));
        assert_eq!(
            delay("[system]\nautoLock=true\nautoLockTimeout=300\n"),
            Some(0)
        );
        assert_eq!(
            delay("[system]\nautoLock=false\nautoLockTimeout=300\n"),
            Some(300)
        );
        assert_eq!(
            delay("[system]\nautoLockTimeout=30\nautoLockTimeoutMigrated=true\n"),
            Some(30)
        );
    }

    #[test]
    fn the_old_default_name_gives_way_to_the_model_once() {
        let name = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            ini.0.get("system/deviceName").and_then(Value::as_text)
        };
        assert_eq!(name("[system]\ndeviceName=Marathon OS\n"), None);
        assert_eq!(name("[system]\ndeviceName=Pat\n").as_deref(), Some("Pat"));
        assert_eq!(
            name("[system]\ndeviceName=Marathon OS\ndeviceNameModelDefault=true\n").as_deref(),
            Some("Marathon OS")
        );
    }

    #[test]
    fn the_old_silent_tile_becomes_silent_not_do_not_disturb_once() {
        let migrated = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            (
                ini.0.get("audio/audioProfile").and_then(Value::as_text),
                ini.0.get("audio/dndEnabled").and_then(Value::as_bool),
                ini.0.get("quicksettings/tiles").map(|t| {
                    t.as_list().contains(&"silent".to_owned())
                        && !t.as_list().contains(&"dnd".to_owned())
                }),
            )
        };
        assert_eq!(
            migrated("[audio]\ndndEnabled=true\n[quicksettings]\ntiles=wifi, dnd\n"),
            (Some("silent".to_owned()), Some(false), Some(true))
        );
        assert_eq!(
            migrated("[audio]\ndndEnabled=false\n"),
            (None, Some(false), None)
        );
        assert_eq!(
            migrated("[audio]\ndndEnabled=true\nsilentSplit=true\n"),
            (None, Some(true), None)
        );
    }

    #[test]
    fn the_built_in_browser_choice_falls_back_to_pacific() {
        let browser = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            ini.0.get("apps/defaultBrowser").and_then(Value::as_text)
        };
        assert_eq!(browser("[apps]\ndefaultBrowser=browser\n"), None);
        assert_eq!(
            browser("[apps]\ndefaultBrowser=firefox\n").as_deref(),
            Some("firefox")
        );
    }

    #[test]
    fn the_navigation_bar_is_shown_again_once() {
        let shown = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            ini.0.get("ui/showNavigationBar").and_then(Value::as_bool)
        };
        assert_eq!(shown("[ui]\nshowNavigationBar=false\n"), None);
        assert_eq!(
            shown("[ui]\nshowNavigationBar=false\nnavigationBarShownByDefault=true\n"),
            Some(false)
        );
    }

    #[test]
    fn the_test_suite_is_hidden_once() {
        let hidden = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            ini.0.get("apps/hiddenApps").map(Value::as_list)
        };
        assert_eq!(hidden("").unwrap_or_default(), ["terminal", "test"]);
        assert_eq!(
            hidden("[apps]\nhiddenApps=notes\n").unwrap_or_default(),
            ["notes", "test"]
        );
        assert_eq!(
            hidden("[apps]\nhiddenApps=@Invalid()\ntestHiddenByDefault=true\n").unwrap_or_default(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn new_speed_keys_join_a_saved_list_once() {
        let mut ini = Ini::parse("");
        ini.0.insert(
            "keys/speed".into(),
            Value::Map(
                [("a", "terminal"), ("c", "camera")]
                    .into_iter()
                    .map(|(k, v)| (k.to_owned(), Value::Text(v.to_owned())))
                    .collect(),
            ),
        );
        migrate(&mut ini);
        let keys = match ini.0.get("keys/speed") {
            Some(Value::Map(keys)) => keys.clone(),
            _ => std::collections::BTreeMap::new(),
        };
        let app = |letter: &str| keys.get(letter).and_then(Value::as_text);
        assert_eq!(app("a").as_deref(), Some("terminal"));
        assert_eq!(app("f").as_deref(), Some("files"));
        assert_eq!(app("p"), None);
        ini.0.remove("keys/speed");
        ini.0.insert(
            "keys/speed".into(),
            Value::Map(std::collections::BTreeMap::new()),
        );
        migrate(&mut ini);
        assert!(matches!(ini.0.get("keys/speed"), Some(Value::Map(k)) if k.is_empty()));
    }

    #[test]
    fn the_old_five_minute_default_goes_once() {
        let timeout = |file: &str| {
            let mut ini = Ini::parse(file);
            migrate(&mut ini);
            ini.0.get("display/screenTimeout").and_then(Value::as_i64)
        };
        assert_eq!(timeout("[display]\nscreenTimeout=300000\n"), None);
        assert_eq!(timeout("[display]\nscreenTimeout=60000\n"), Some(60_000));
        assert_eq!(timeout("[display]\nscreenTimeout=0\n"), Some(0));
        assert_eq!(
            timeout("[display]\nscreenTimeout=300000\nscreenTimeoutDefault30s=true\n"),
            Some(300_000)
        );
    }

    fn migrated_sounds(file: &str) -> [Option<String>; 3] {
        let mut ini = Ini::parse(file);
        migrate(&mut ini);
        [
            "audio/ringtone",
            "audio/notificationSound",
            "audio/alarmSound",
        ]
        .map(|key| ini.0.get(key).and_then(Value::as_text))
    }

    #[test]
    fn blackberry_sounds_become_the_nearest_marathon_sound() {
        let [ring, notification, alarm] = migrated_sounds(concat!(
            "[audio]\n",
            "ringtone=file:///old/image/marathon-shell/sounds/phone/bbpro1.wav\n",
            "notificationSound=file:///old/image/marathon-shell/sounds/text/bikebell.wav\n",
            "alarmSound=sounds/alarms/alarm_highalert.wav\n",
        ));
        assert!(ring.is_some_and(|s| s.ends_with("sounds/ringtones/switchboard.ogg")));
        assert!(notification.is_some_and(|s| s.ends_with("sounds/notifications/glint.ogg")));
        assert!(alarm.is_some_and(|s| s.ends_with("sounds/alarms/reveille.ogg")));
        let built_in = "qrc:/sounds/resources/sounds/text/crystal.wav";
        assert!(
            matches!(replaced_sound("audio/notificationSound", built_in),
            Some(Replacement::Nearest(s)) if s.ends_with("sounds/notifications/glint.ogg"))
        );
    }

    #[test]
    fn other_blackberry_sounds_become_the_default() {
        // bbm_ping's nearest is a notification, not a ringtone. The paths
        // are an older image's, so no host's installed copy keeps them.
        let saved = migrated_sounds(concat!(
            "[audio]\n",
            "ringtone=file:///old/image/marathon-shell/sounds/bbm/bbm_ping.wav\n",
            "notificationSound=file:///old/image/marathon-shell/sounds/text/chime.wav\n",
            "alarmSound=file:///old/image/marathon-shell/sounds/alarms/alarm_sunrise.wav\n",
        ));
        assert_eq!(saved, [None, None, None]);
    }

    #[test]
    fn a_sound_of_ones_own_stays() {
        let mine = "file:///home/user/Music/Ringtones/My%20Song.ogg";
        let [ring, ..] = migrated_sounds(&format!("[audio]\nringtone={mine}\n"));
        assert_eq!(ring.as_deref(), Some(mine));
    }

    #[test]
    fn every_default_and_replacement_sound_ships() {
        let shipped = |file: &str| {
            std::path::Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../shell/resources"
            ))
            .join(file)
            .is_file()
        };
        for file in [RINGTONE, NOTIFICATION_SOUND, ALARM_SOUND, TIMER_SOUND] {
            assert!(shipped(file), "{file}");
        }
        for (old, new) in BB10_SOUNDS {
            assert!(shipped(&format!("sounds/{new}.ogg")), "{old} -> {new}");
        }
    }

    #[test]
    fn sound_files_read_as_names() {
        assert_eq!(
            sound_name("file:///usr/share/marathon-shell/sounds/alarms/alarm_early-riser.wav"),
            "Early Riser"
        );
        assert_eq!(sound_name("/x/ring_old_phone.ogg"), "Old Phone");
    }
}
