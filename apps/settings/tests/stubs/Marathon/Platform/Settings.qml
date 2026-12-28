pragma Singleton
import QtQml

QtObject {
    property string timeZone: "Europe/London"
    property string wallpaperPath: "file:///wallpapers/slate-aurora.svg"
    property string timeFormat: "24h"
    property string units: "auto"
    property string assistKeyPress: "camera"
    property var speedKeys: ({
            "c": "camera",
            "s": "settings"
        })
    property var keyRemaps: ({})
    property bool keyCapture: false
    property string assistKeyHold: "pilot-voice"
    property bool pilotEnabled: true
    property string privacySwitch: "microphone,camera,location"
    property bool nfcEnabled: true
    property string trackpadMode: "gesture"
    property bool trackpadNaturalScroll: true
    property int trackpadSpeed: 3
    property bool trackpadAndroidArrows: false
    property bool showNavigationBar: true
    property var hiddenApps: []
    property int appGridColumns: 0
    property bool dndEnabled: false
    property bool reduceMotion: false
    property real userScaleFactor: 1
    property real defaultUserScaleFactor: 1
    property int screenTimeout: 60000
    property bool nightshadeEnabled: false
    property int nightshadeFrom: 1320
    property int nightshadeTo: 420
    property var nightshadeItems: ["clock", "battery", "weather", "notifications"]
    property string nightshadeTint: "red"
    property string ringtone: "/sounds/ring_classic.wav"
    property string notificationSound: "/sounds/chime.wav"
    property string alarmSound: "/sounds/alarm_dawn.wav"
    property string timerSound: "/sounds/timer_hourglass.ogg"
    property real ringtoneVolume: 0.8
    property real notificationVolume: 0.7
    property real alarmVolume: 0.9
    property bool showNotificationsOnLockScreen: true
    property bool filterMobileFriendlyApps: true
    property bool searchNativeApps: false
    property bool showNotificationBadges: true
    property var enabledQuickSettingsTiles: ["wifi", "bluetooth"]
    property string deviceName: "Librem 5"
    property string language: ""
    property var availableLanguages: [
        { code: "en", nativeName: "English", englishName: "English", status: "complete" },
        { code: "de", nativeName: "Deutsch", englishName: "German", status: "preview" },
        { code: "fr", nativeName: "Français", englishName: "French", status: "preview" },
        { code: "es", nativeName: "Español", englishName: "Spanish", status: "preview" },
        { code: "ga", nativeName: "Gaeilge", englishName: "Irish", status: "preview" },
        { code: "zh", nativeName: "中文", englishName: "Chinese", status: "preview" }
    ]
    property int autoLockTimeout: 0
    property bool automaticTime: true
    property bool automaticTimeZone: true
    property var systemTimes: []
    property bool vibrationEnabled: true
    property bool gtkTheming: true
    property bool kdeTheming: true
    property bool androidTheming: true
    property var unthemedApps: []

    signal dateTimeChangeFailed(string reason)
    signal keyCaptured(int code)

    function setSystemTime(ms) {
        systemTimes = systemTimes.concat([ms]);
    }

    function reset() {
        showNavigationBar = true;
        pilotEnabled = true;
        timeZone = "Europe/London";
        wallpaperPath = "file:///wallpapers/slate-aurora.svg";
        timeFormat = "24h";
        units = "auto";
        hiddenApps = [];
        appGridColumns = 0;
        dndEnabled = false;
        reduceMotion = false;
        userScaleFactor = 1;
        defaultUserScaleFactor = 1;
        screenTimeout = 60000;
        nightshadeEnabled = false;
        nightshadeFrom = 1320;
        nightshadeTo = 420;
        nightshadeItems = ["clock", "battery", "weather", "notifications"];
        nightshadeTint = "red";
        ringtone = "/sounds/ring_classic.wav";
        notificationSound = "/sounds/chime.wav";
        alarmSound = "/sounds/alarm_dawn.wav";
        timerSound = "/sounds/timer_hourglass.ogg";
        ringtoneVolume = 0.8;
        notificationVolume = 0.7;
        alarmVolume = 0.9;
        showNotificationsOnLockScreen = true;
        filterMobileFriendlyApps = true;
        searchNativeApps = false;
        showNotificationBadges = true;
        enabledQuickSettingsTiles = ["wifi", "bluetooth"];
        deviceName = "Librem 5";
        language = "";
        autoLockTimeout = 0;
        automaticTime = true;
        automaticTimeZone = true;
        systemTimes = [];
        vibrationEnabled = true;
        gtkTheming = true;
        kdeTheming = true;
        androidTheming = true;
        unthemedApps = [];
    }
    function availableRingtones() {
        return ["/sounds/ring_classic.wav", "/sounds/ring_bright.wav"];
    }
    function availableNotificationSounds() {
        return ["/sounds/chime.wav", "/sounds/pop.wav"];
    }
    function availableAlarmSounds() {
        return ["/sounds/alarm_dawn.wav", "/sounds/alarm_bell.wav"];
    }
    function availableTimerSounds() {
        return ["/sounds/timer_hourglass.ogg", "/sounds/timer_finish.ogg"];
    }
    function formatSoundName(path) {
        const base = String(path).split("/").pop().replace(/\.[a-z0-9]+$/, "").replace("alarm_", "").replace("ring_", "").replace("timer_", "");
        return base.charAt(0).toUpperCase() + base.slice(1);
    }
}
