pragma Singleton
import QtQuick
import MarathonOS.Shell

QtObject {
    id: constants

    // This file is shared with marathon-app-runner via runtime qmldir copy.
    // ScreenMetricsCpp / MARATHON_DEBUG_ENABLED / SettingsManagerCpp are not
    // registered in the runner; the typeof guards must stay so this file
    // evaluates cleanly there.
    // screenWidth/screenHeight source order mirrors dpi/userScaleFactor:
    // shell's ScreenMetricsCpp (full device probe) → marathon-app-runner's
    // MARATHON_SCREEN_WIDTH/HEIGHT context property (forwarded from the shell
    // at launch) → 0. Without the runner fallback these were 0 inside every
    // sandboxed app, zeroing heightScaleFactor and forcing isTallScreen false.
    property real screenWidth: (typeof ScreenMetricsCpp !== "undefined" && ScreenMetricsCpp && ScreenMetricsCpp.width > 0) ? ScreenMetricsCpp.width : (typeof MARATHON_SCREEN_WIDTH !== "undefined" && MARATHON_SCREEN_WIDTH > 0) ? MARATHON_SCREEN_WIDTH : 0
    property real screenHeight: (typeof ScreenMetricsCpp !== "undefined" && ScreenMetricsCpp && ScreenMetricsCpp.height > 0) ? ScreenMetricsCpp.height : (typeof MARATHON_SCREEN_HEIGHT !== "undefined" && MARATHON_SCREEN_HEIGHT > 0) ? MARATHON_SCREEN_HEIGHT : 0
    // DPI source order: shell's ScreenMetricsCpp (full device probe) →
    // marathon-app-runner's MARATHON_DPI context property (forwarded from
    // the shell at launch) → baseDPI. Without the app-runner fallback the
    // sandbox always rendered at 1× while the shell rendered at DPI/baseDPI.
    property real dpi: (typeof ScreenMetricsCpp !== "undefined" && ScreenMetricsCpp && ScreenMetricsCpp.dpi > 0) ? ScreenMetricsCpp.dpi : (typeof MARATHON_DPI !== "undefined" && MARATHON_DPI > 0) ? MARATHON_DPI : baseDPI
    readonly property real baseDPI: 160
    // The app runner and the encrypted /home's PIN pad set MARATHON_USER_SCALE
    // and have no session: SettingsManagerCpp is declared in the PIN pad but
    // has no instance, and reading it there throws.
    readonly property bool outsideSession: typeof MARATHON_USER_SCALE !== "undefined"
    // userScaleFactor source order: MARATHON_USER_SCALE outside the session →
    // the shell's SettingsManagerCpp (live — re-evaluates on
    // userScaleFactorChanged) → 1.0 default.
    //
    // Direct binding (not a child Binding {} element) so QML's standard
    // binding-graph propagates the change. The prior `property Binding`
    // pattern relied on the wrapper Binding firing when its `when`
    // condition was met — in practice it didn't always re-fire on
    // SettingsManagerCpp.userScaleFactorChanged in Qt 6.10, so OOBE's
    // scale write never reached the live shell.
    property real userScaleFactor: outsideSession ? (MARATHON_USER_SCALE > 0 ? MARATHON_USER_SCALE : 1) : (typeof SettingsManagerCpp !== "undefined" && SettingsManagerCpp) ? SettingsManagerCpp.userScaleFactor : 1
    readonly property real scaleFactor: (dpi / baseDPI) * userScaleFactor

    // GPU capability gates exposed by C++ (shell/main.cpp + runner/main.cpp)
    // via context properties. Gating renderbuffer-heavy QML primitives on
    // these env-derived flags avoids per-frame qWarning spam on the
    // Librem 5's etnaviv GC7000Lite, which doesn't support either MSAA
    // renderbuffers or RGBA16F colour attachments. Defaults preserve the
    // original behaviour on capable GPUs (Mali on phones, virgl on QEMU,
    // v3d on Pi 5).
    readonly property int layerSamples: (typeof MARATHON_LAYER_SAMPLES !== "undefined") ? MARATHON_LAYER_SAMPLES : 4
    readonly property bool gpuHdr: (typeof MARATHON_GPU_HDR !== "undefined") ? MARATHON_GPU_HDR : false
    // Quick Settings and the Hub frost what is behind them live
    // (FrostedBackdrop); off, they lie on the ambience image.
    // qmllint disable missing-property
    readonly property bool liveBlur: typeof DeviceProfile === "undefined" || DeviceProfile.liveBlur !== false
    // qmllint enable missing-property
    readonly property real baseHeight: 800
    readonly property real heightScaleFactor: screenHeight / baseHeight
    readonly property real tallScreenRatio: 1.2
    readonly property real squareScreenTolerance: 100
    readonly property bool isTallScreen: (screenWidth > 0) ? (screenHeight / screenWidth > tallScreenRatio) : false
    readonly property bool isSquareScreen: Math.abs(screenWidth - screenHeight) < squareScreenTolerance
    readonly property int zIndexBackground: 0
    readonly property int zIndexMainContent: 90
    readonly property int zIndexBottomSection: 150
    readonly property int zIndexAppWindow: 600
    readonly property int zIndexKeelDialog: 620
    readonly property int zIndexPeekGesture: 650
    readonly property int zIndexPeek: 700
    readonly property int zIndexLockScreen: 1000
    readonly property int zIndexPinScreen: 1100
    readonly property int zIndexSearch: 1150
    readonly property int zIndexStatusBarApp: 1200
    readonly property int zIndexQuickSettings: 1200
    readonly property int zIndexQuickSettingsOverlay: 1300
    readonly property int zIndexNavBarApp: 1600
    readonly property int zIndexStatusBarDrag: 1700
    // Over the bars; under calls, alarms and alerts.
    readonly property int zIndexNightshade: 1900
    readonly property int zIndexModalOverlay: 2000
    readonly property int zIndexModal: zIndexModalOverlay
    readonly property int zIndexKeyboard: 3000
    readonly property int zIndexPilotGlow: 4000
    readonly property real gestureSwipeShort: Math.round(80 * scaleFactor)
    readonly property real gestureSwipeLong: Math.round(150 * scaleFactor)
    readonly property real quickSettingsDismissThreshold: 0.3
    // Animation durations delegate to MMotion roles so the whole shell
    // shares one tuning surface. Existing call sites keep working —
    // animationFast is now "hover" semantics, animationNormal is "nav",
    // animationSlow is "panel". Prefer MMotion.durationFor("role") in
    // new code.
    readonly property int animationFast: MMotion.durationFor("hover")
    readonly property int animationNormal: MMotion.durationFor("nav")
    readonly property int animationSlow: MMotion.durationFor("panel")
    property bool performanceMode: false
    readonly property bool enableAnimations: !performanceMode
    property bool debugMode: typeof MARATHON_DEBUG_ENABLED !== 'undefined' ? MARATHON_DEBUG_ENABLED : false
    // Marathon DS 2026: 28px status bar, 96px top bar, 70px tab bar,
    // 64px dock, 36px Now Bar. See docs/redesign/ANALYSIS.md §4.
    //
    // On short/square panels (HyperPixel 4.0 Square 720×720 on Hackberry
    // CM5) the DPI-driven scaleFactor lands around 1.6×; without a
    // compact override the 64+70 px dock chrome consumed ~30% of the
    // 720 px panel. compactLayout drops the base 64/70 to 48/56 so the
    // dock keeps a tappable height (still ≥ Apple HIG 44pt @1×) without
    // eating the rest of the screen.
    // qmllint disable missing-property
    readonly property rect displayCutout: typeof DeviceProfile !== "undefined" && DeviceProfile.cutout ? DeviceProfile.cutout : Qt.rect(0, 0, 0, 0)
    // qmllint enable missing-property
    readonly property real statusBarHeight: Math.max(Math.round(28 * scaleFactor), displayCutout.width > 0 ? displayCutout.y + displayCutout.height : 0)
    // At least 44 px, so OOBE on small screens stays tappable.
    readonly property real navBarHeight: Math.max(44, Math.round(30 * scaleFactor))
    // Same DPI math as navBarHeight — 56 design-px × 1.8 scale = 100 actual.
    // 44 lands ≈ 80 actual, restoring iOS-like dock proportions on the L5.
    readonly property real bottomBarHeight: Math.round((isSquareScreen || screenHeight < 800 ? 44 : 44) * scaleFactor)
    readonly property real safeAreaTop: statusBarHeight
    // Off at home and in apps where the phone's keys go back, home and to the
    // switcher and Settings hides it (DeviceProfile.navigationKeys).
    // qmllint disable missing-property
    readonly property bool navBarShown: typeof DeviceProfile === "undefined" || !DeviceProfile.navigationKeys || outsideSession || typeof SettingsManagerCpp === "undefined" || SettingsManagerCpp.showNavigationBar !== false
    // qmllint enable missing-property
    readonly property real safeAreaBottom: navBarShown ? navBarHeight : 0
    readonly property real safeAreaLeft: 0
    readonly property real safeAreaRight: 0
    readonly property real pageIndicatorSizeInactive: Math.round(16 * scaleFactor)
    readonly property real touchTargetLarge: Math.round(90 * scaleFactor)
    readonly property real touchTargetMedium: Math.round(70 * scaleFactor)
    readonly property real touchTargetSmall: Math.round(60 * scaleFactor)
    readonly property real touchTargetIndicator: Math.round(50 * scaleFactor)
    // Physical px per mm: the panel's true pitch where the profile knows it
    // (the shell), else the screen's (apps get it from wl_output), else dpi.
    // qmllint disable missing-property
    readonly property real pixelsPerMm: typeof DeviceProfile !== "undefined" && DeviceProfile.panelDpi > 0 ? DeviceProfile.panelDpi / 25.4 : (Qt.application.screens.length > 0 && Qt.application.screens[0].pixelDensity > 0 ? Qt.application.screens[0].pixelDensity : dpi / 25.4)
    // qmllint enable missing-property
    // 7 mm: Apple's 44 pt, Material's 48 dp. Hit areas reach it, visuals needn't.
    readonly property real touchTargetMinimum: Math.round(7 * pixelsPerMm)
    readonly property real inputHeight: Math.round(48 * scaleFactor)
    readonly property real hubHeaderHeight: Math.round(80 * scaleFactor)
    readonly property real appIconSize: Math.round(64 * scaleFactor)
    readonly property real cardBannerHeight: Math.round(60 * scaleFactor)
    readonly property real fontSizeSmall: Math.round(14 * scaleFactor)
    readonly property real fontSizeMedium: Math.round(16 * scaleFactor)
    readonly property real fontSizeLarge: Math.round(18 * scaleFactor)
    readonly property real fontSizeXLarge: Math.round(24 * scaleFactor)
    readonly property real fontSizeXXLarge: Math.round(32 * scaleFactor)
    readonly property real fontSizeHuge: Math.round(48 * scaleFactor)
    readonly property real spacingXSmall: Math.round(5 * scaleFactor)
    readonly property real spacingSmall: Math.round(10 * scaleFactor)
    readonly property real spacingMedium: Math.round(16 * scaleFactor)
    readonly property real spacingLarge: Math.round(20 * scaleFactor)
    readonly property real spacingXLarge: Math.round(32 * scaleFactor)
    readonly property real spacingXXLarge: Math.round(40 * scaleFactor)
    // DS radius scale (marathon-tokens.css):
    //   --r-sm  = 2  · inline tags
    //   --r-md  = 4  · DEFAULT — cards, buttons, rows, dialogs, chips
    //   --r-lg  = 6  · sheets, dialogs when softer needed
    //   --r-xl  = 8  · map / gallery thumbs (max non-pill / non-squircle)
    //   --r-full= 999· pills (sliders, filter chips, toggles)
    //   squircle=14  · APP ICONS ONLY
    //
    // The DS explicitly forbids 12, 14, 16, 18 ("they drift toward iOS
    // softness"). The legacy Constants ramp had Medium=8, Large=12,
    // XLarge=20 — every value above r-md was off-spec. New ramp:
    //   Small=4, Medium=4, Large=6, XLarge=8.
    // Callers using Medium/Large/XLarge migrate downward without code
    // changes; the DS-canonical MRadius store is preferred for new code.
    readonly property real borderRadiusSharp: 0
    readonly property real borderRadiusSmall: Math.round(4 * scaleFactor)
    readonly property real borderRadiusMedium: Math.round(4 * scaleFactor)
    readonly property real borderRadiusLarge: Math.round(6 * scaleFactor)
    readonly property real borderRadiusXLarge: Math.round(8 * scaleFactor)
    readonly property real borderWidthThin: Math.max(1, Math.round(1 * scaleFactor))
    readonly property real borderWidthMedium: Math.max(1, Math.round(2 * scaleFactor))
    readonly property bool enableAntialiasing: true
    readonly property real iconSizeSmall: Math.round(20 * scaleFactor)
    readonly property real iconSizeMedium: Math.round(32 * scaleFactor)
    readonly property real iconSizeLarge: Math.round(40 * scaleFactor)
    readonly property real iconSizeXLarge: Math.round(64 * scaleFactor)

    function updateScreenSize(width, height, deviceDpi) {
        // Before the first expose the shell is 0x0; keep the ScreenMetrics binding.
        if (width > 0 && height > 0) {
            screenWidth = width;
            screenHeight = height;
        }
        var dpiMin = 50;
        var dpiMax = 1000;
        var newDpi = baseDPI;
        var dpiSource = "fallback";
        if (deviceDpi && deviceDpi >= dpiMin && deviceDpi <= dpiMax) {
            newDpi = deviceDpi;
            dpiSource = "reported";
        } else {
            newDpi = baseDPI;
            dpiSource = "fallback";
            if (deviceDpi && (deviceDpi < dpiMin || deviceDpi > dpiMax))
                console.warn("[WARN] Constants:", "Invalid deviceDPI (" + deviceDpi + "), using baseDPI: " + newDpi);
        }
        if (Math.abs(dpi - newDpi) > 0.1) {
            dpi = newDpi;
            if (debugMode)
                console.log("[DEBUG] Constants:", "Screen: " + width.toFixed(0) + "×" + height.toFixed(0) + " @ " + dpi.toFixed(0) + " DPI (source: " + dpiSource + ", scaleFactor: " + scaleFactor.toFixed(2) + ")");
        }
    }
}
