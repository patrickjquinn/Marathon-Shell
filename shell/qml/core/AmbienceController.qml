import MarathonOS.Shell
import QtQuick
import Keel 1.0
import Nemo.Configuration 1.0
import "Clock.js" as Clock

// Turns the wallpaper seed into a Keel ambience with Keel's own palette rule,
// applies it to the shell's engine and publishes it for apps.
QtObject {
    id: root

    property var service
    property var settings

    property Connections _seed: Connections {
        function onSeedChanged() {
            root.apply();
        }

        function onPixelRatioChanged() {
            root.apply();
        }

        target: root.service
    }

    property Connections _motion: Connections {
        function onReduceMotionChanged() {
            root.apply();
        }

        target: MMotion
    }

    // Keel's pickers and time formats read Sailfish's 24-hour key from dconf.
    property ConfigurationValue _timeFormat24: ConfigurationValue {
        key: "/sailfish/i18n/lc_timeformat24h"
    }

    property Connections _timeFormat: Connections {
        function onTimeFormatChanged() {
            root.publishTimeFormat();
        }

        target: root.settings
    }

    function keelTimeFormat(format) {
        return Clock.twelveHour(format) ? "12" : "24";
    }

    function publishTimeFormat() {
        if (settings && settings.timeFormat !== undefined)
            _timeFormat24.value = keelTimeFormat(settings.timeFormat);
    }

    // E-paper: ink on paper whatever the wallpaper, on the panel's grey
    // levels; a press darkens a row by three of them.
    readonly property var einkMap: ({
            "/desktop/jolla/theme/color/highlight": "#000000",
            "/desktop/jolla/theme/color/primary": "#000000",
            "/desktop/jolla/theme/color/secondary": "#444444",
            "/desktop/jolla/theme/color/secondary_highlight": "#444444",
            "/desktop/jolla/theme/color/highlight_background": "#000000",
            "/desktop/jolla/theme/color/highlight_background_opacity": 0.2,
            "/desktop/jolla/theme/color/highlight_dimmer": "#ffffff",
            "/desktop/jolla/theme/color/overlay_background": "#ffffff",
            "/desktop/jolla/theme/color/error": "#000000",
            "/desktop/jolla/theme/color_scheme": "darkonlight",
            "/desktop/jolla/theme/wallpaper": "",
            // Keel's lists move a page a swipe instead of following the finger.
            "/desktop/sailfish/silica/paged_scrolling": true
        })

    function buildMap() {
        const scheme = service.light ? 1 : 0;
        const map = MColors.eink ? Object.assign({}, einkMap) : {
            "/desktop/jolla/theme/color/highlight": Ambience.highlightFromColor(service.baseColor, scheme),
            "/desktop/jolla/theme/color_scheme": service.light ? "darkonlight" : "lightondark",
            "/desktop/jolla/theme/wallpaper": service.wallpaperUrl
        };
        if (service.pixelRatio > 0)
            map["/desktop/sailfish/silica/theme_pixel_ratio"] = service.pixelRatio;
        // Keel's transitions are cuts in every app, as the shell's are.
        map["/desktop/sailfish/silica/reduce_motion"] = MMotion.reduceMotion;
        return map;
    }

    function apply() {
        // E-paper's palette needs no wallpaper seed.
        if (!service || (!MColors.eink && !service.baseColor.valid))
            return;
        const map = buildMap();
        Ambience.applyForwarded(Object.keys(map).map(k => k + "=" + map[k]).join("\n"));
        service.publish(map);
    }

    Component.onCompleted: {
        apply();
        publishTimeFormat();
    }
}
