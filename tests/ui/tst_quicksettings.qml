import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica
import "../../shell/qml/components"
import "../../shell/qml/core/Clock.js" as Clock

TestCase {
    name: "QuickSettings"
    when: windowShown

    Window {
        width: 720
        height: Math.max(720, Math.min(fit.height, 1400))
        visible: true

        MarathonQuickSettings {
            id: qs
            width: 720
            height: drawnHeight
            maxHeight: fit.height
        }

        QtObject {
            id: fit
            property real height: 400
        }
        QtObject {
            id: shellStub
            property real maxQuickSettingsHeight: fit.height
        }
    }

    function initTestCase() {
        UIStore.shellRef = shellStub;
    }

    function cleanupTestCase() {
        UIStore.shellRef = null;
    }

    function init() {
        fit.height = 400;
        UIStore.quickSettingsHeight = qs.maxHeight;
        UIStore.quickSettingsDragging = false;
        UIStore.quickSettingsOpen = true;
        UIStore.quickSettingsHeight = qs.maxHeight;
        scroll().cancelFlick();
        scroll().contentY = 0;
        wait(0);
    }

    function scroll() {
        return findChild(qs, "shadeScroll");
    }

    function touchDrag(y0, dy, x, steps) {
        x = x === undefined ? 4 : x;
        steps = steps === undefined ? 10 : steps;
        const seq = touchEvent(qs);
        seq.press(0, qs, x, y0).commit();
        for (let i = 1; i <= steps; ++i) {
            wait(16);
            seq.move(0, qs, x, y0 + dy * i / steps).commit();
        }
        seq.release(0, qs, x, y0 + dy).commit();
        wait(50);
    }

    function mouseDrag(y0, dy, x) {
        x = x === undefined ? 4 : x;
        const steps = 10;
        mousePress(qs, x, y0);
        for (let i = 1; i <= steps; ++i)
            mouseMove(qs, x, y0 + dy * i / steps, 16);
        mouseRelease(qs, x, y0 + dy);
        wait(50);
    }

    function test_contentOverflows() {
        verify(scroll().contentHeight > qs.maxHeight, "content " + scroll().contentHeight + " vs " + qs.maxHeight);
        verify(scroll().interactive);
    }

    function test_swipeUpScrollsOverflowingContent_data() {
        return [
            {
                tag: "touch margin",
                touch: true,
                x: 4
            },
            {
                tag: "mouse margin",
                touch: false,
                x: 4
            },
            {
                tag: "touch tiles",
                touch: true,
                x: 90
            },
            {
                tag: "mouse tiles",
                touch: false,
                x: 90
            },
            {
                tag: "touch centre",
                touch: true,
                x: 360
            },
            {
                tag: "mouse centre",
                touch: false,
                x: 360
            }
        ];
    }

    function test_swipeUpScrollsOverflowingContent(data) {
        data.touch ? touchDrag(300, -150, data.x) : mouseDrag(300, -150, data.x);
        verify(UIStore.quickSettingsOpen, "shade stays open");
        compare(UIStore.quickSettingsHeight, qs.maxHeight);
        verify(scroll().contentY > 0, "content scrolled");
    }

    function test_swipeUpAtTheEndCloses_data() {
        return test_swipeUpScrollsOverflowingContent_data();
    }

    function test_swipeUpAtTheEndCloses(data) {
        const f = scroll();
        f.contentY = f.contentHeight - f.height;
        verify(f.atYEnd);
        data.touch ? touchDrag(300, -200, data.x) : mouseDrag(300, -200, data.x);
        verify(!UIStore.quickSettingsOpen);
    }

    SignalSpy {
        id: heightSpy

        target: UIStore
        signalName: "quickSettingsHeightChanged"
    }

    // E-paper: the shade never follows the finger. A short swipe up at its
    // end leaves it as drawn; past a tenth of it, it closes in one cut.
    function test_epaperShadeClosesInOneCut_data() {
        return [
            {
                tag: "short",
                dy: -25,
                closes: false
            },
            {
                tag: "past a tenth",
                dy: -120,
                closes: true
            },
            {
                tag: "past a tenth in one update",
                dy: -120,
                closes: true,
                oneUpdate: true
            }
        ];
    }

    function test_epaperShadeClosesInOneCut(data) {
        MMotion.instant = true;
        const f = scroll();
        f.contentY = f.contentHeight - f.height;
        heightSpy.clear();
        if (data.oneUpdate) {
            // Nothing redraws during the swipe: one update at release.
            const touch = touchEvent(qs);
            touch.press(0, qs, 360, 300).commit();
            wait(400);
            touch.move(0, qs, 360, 300 + data.dy).commit();
            touch.release(0, qs, 360, 300 + data.dy).commit();
        } else {
            touchDrag(300, data.dy, 360);
        }
        compare(heightSpy.count, data.closes ? 1 : 0);
        compare(UIStore.quickSettingsOpen, !data.closes);
        MMotion.instant = false;
    }

    function test_swipeDownAtTheEndScrollsBack_data() {
        return test_swipeUpScrollsOverflowingContent_data();
    }

    function test_swipeDownAtTheEndScrollsBack(data) {
        const f = scroll();
        const end = f.contentHeight - f.height;
        f.contentY = end;
        data.touch ? touchDrag(100, 150, data.x) : mouseDrag(100, 150, data.x);
        verify(UIStore.quickSettingsOpen);
        compare(UIStore.quickSettingsHeight, qs.maxHeight);
        tryVerify(() => f.contentY < end, 1000, "content scrolled back");
    }

    function test_swipeUpClosesWhenContentFits_data() {
        return test_swipeUpScrollsOverflowingContent_data();
    }

    function test_swipeUpClosesWhenContentFits(data) {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        verify(!scroll().interactive);
        // Only a fling closes a shade this tall; touch speed follows the
        // clock, so long steps keep it a fling on a slow runner.
        data.touch ? touchDrag(500, -400, data.x, 3) : mouseDrag(500, -400, data.x);
        verify(!UIStore.quickSettingsOpen);
    }

    // The shade opens to the space it is given, not to its content.
    function test_shortContentFillsShade() {
        fit.height = scroll().contentHeight + 200;
        UIStore.quickSettingsHeight = qs.maxHeight;
        compare(qs.height, fit.height);
        verify(!scroll().interactive);
        const img = grabImage(qs);
        compare(img.pixel(360, qs.height - 10).a, 1, "opaque below the content");
        // Past a third of the shade: closes on distance, whatever the speed.
        touchDrag(qs.height - 20, -qs.height / 2, 360);
        verify(!UIStore.quickSettingsOpen);
    }

    function brightnessSlider() {
        return findChild(qs, "brightnessSlider");
    }

    // Horizontal drag along the slider track, with optional vertical wobble.
    // Returns the values seen after each move.
    function sliderDrag(touch, wobble, steps) {
        const s = brightnessSlider();
        const track = findChild(s, "sliderTrack");
        const p0 = track.mapToItem(qs, track.leftMargin + track._grooveWidth * 0.2, track.height / 2);
        const dx = track._grooveWidth * 0.6;
        steps = steps || 20;
        const seen = [];
        const seq = touch ? touchEvent(qs) : null;
        touch ? seq.press(0, qs, p0.x, p0.y).commit() : mousePress(qs, p0.x, p0.y);
        // A finger's first move comes a frame after it lands.
        wait(20);
        for (let i = 1; i <= steps; ++i) {
            const x = p0.x + dx * i / steps;
            const y = p0.y + (i % 2 ? wobble : -wobble) * Math.min(1, i / 4);
            if (touch)
                seq.move(0, qs, x, y).commit();
            else
                mouseMove(qs, x, y);
            // Touch moves are delivered on the next frame.
            wait(20);
            seen.push(SystemControlStore.brightness);
        }
        touch ? seq.release(0, qs, p0.x + dx, p0.y).commit() : mouseRelease(qs, p0.x + dx, p0.y);
        wait(50);
        return seen;
    }

    // At the overflowing height the sliders start below the fold: bring them
    // to the middle of the view, leaving room to scroll either way, or scroll
    // to the end.
    function revealSliders(toEnd) {
        const f = scroll();
        if (!f.interactive)
            return;
        const end = f.contentHeight - f.height;
        const y = brightnessSlider().mapToItem(f.contentItem, 0, 0).y;
        f.contentY = toEnd ? end : Math.round(Math.max(0, Math.min(end - 1, y - f.height / 2)));
    }

    function test_sliderDrags_data() {
        const rows = [];
        for (const touch of [true, false])
            for (const wobble of [0, 12, 30])
                for (const fits of ["overflows", "end", "fits"])
                    for (const steps of [20, 4])
                        rows.push({
                            tag: (touch ? "touch" : "mouse") + " wobble " + wobble + " " + fits + " steps " + steps,
                            touch: touch,
                            wobble: wobble,
                            fits: fits,
                            steps: steps
                        });
        return rows;
    }

    function test_sliderDrags(data) {
        if (data.fits === "fits") {
            // An upright phone's shade: tall enough for the two-across
            // layout, which fills the shade, and inside the window.
            fit.height = 1300;
            UIStore.quickSettingsHeight = qs.maxHeight;
            // The taller shade lays its tiles out larger on the next frame,
            // moving the sliders down: aim at where they end up.
            waitForRendering(qs);
        }
        revealSliders(data.fits === "end");
        const y = scroll().contentY;
        SystemControlStore.brightness = 0;
        const seen = sliderDrag(data.touch, data.wobble, data.steps);
        verify(UIStore.quickSettingsOpen, "shade stays open");
        compare(UIStore.quickSettingsHeight, qs.maxHeight);
        compare(scroll().contentY, y);
        verify(seen[seen.length - 1] > 70, "value followed the drag: " + seen);
        for (let i = 1; i < seen.length; ++i)
            verify(seen[i] >= seen[i - 1], "monotonic: " + seen);
        verify(seen[seen.length / 2] > 30 && seen[seen.length / 2] < 70, "continuous: " + seen);
    }

    // A slider the user has moved still follows a change made elsewhere: a
    // hardware key, Settings, automatic brightness.
    function test_sliderFollowsTheStoreAfterUse_data() {
        return [
            {
                tag: "drag",
                use: "drag"
            },
            {
                tag: "tap",
                use: "tap"
            },
            {
                tag: "key",
                use: "key"
            }
        ];
    }

    function test_sliderFollowsTheStoreAfterUse(data) {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        waitForRendering(qs);
        const slider = findChild(qs, "volumeSlider");
        const track = findChild(slider, "sliderTrack");
        SystemControlStore.volume = 20;
        const p = track.mapToItem(qs, grooveX(track, 0.2), track.height / 2);
        const q = track.mapToItem(qs, grooveX(track, 0.7), track.height / 2);
        if (data.use === "drag") {
            mousePress(qs, p.x, p.y);
            wait(20);
            for (let i = 1; i <= 10; ++i) {
                mouseMove(qs, p.x + (q.x - p.x) * i / 10, p.y);
                wait(20);
            }
            mouseRelease(qs, q.x, q.y);
        } else if (data.use === "tap") {
            mouseClick(qs, q.x, q.y);
        } else {
            qs.Window.window.requestActivate();
            tryVerify(() => qs.Window.window.active);
            track.forceActiveFocus();
            for (let i = 0; i < 10; ++i)
                keyClick(Qt.Key_Right);
        }
        wait(50);
        verify(SystemControlStore.volume > 25, "set by the " + data.use + ": " + SystemControlStore.volume);
        compare(track.value, SystemControlStore.volume);
        SystemControlStore.volume = 10;
        compare(slider.value, 10);
        compare(track.value, 10);
        compare(findChild(slider, "sliderValue").text, "10");
        SystemControlStore.volume = 90;
        compare(track.value, 90);
    }

    // Live statuses rebuild the tiles every few seconds; the page stays put.
    function test_tilePageSurvivesStatusUpdates() {
        const pager = findChild(qs, "tilePager");
        verify(pager.count > 1, "more than one page");
        pager.currentIndex = 1;
        SystemControlStore.brightness = 10;
        SystemControlStore.brightness = 60;
        compare(pager.currentIndex, 1);
    }

    // The value shown, the value set and the OSD's percentage agree.
    function test_sliderSetsWholeValues() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const slider = findChild(qs, "volumeSlider");
        const track = findChild(slider, "sliderTrack");
        SystemControlStore.volume = 50;
        mouseClick(track, track.width * 0.137, track.height / 2);
        verify(Number.isInteger(SystemControlStore.volume), "volume " + SystemControlStore.volume);
        compare(slider.value, SystemControlStore.volume);
    }

    // Where along the groove a value sits: Silica's handle centre.
    function grooveX(track, fraction) {
        return track.leftMargin + track._highlightPadding + fraction * (track._grooveWidth - 2 * track._highlightPadding);
    }

    // Silica's handle covers the end of the lit line at every value: no
    // line past it, none short of it.
    function test_sliderHandleCoversTheFillEnd_data() {
        return [0, 1, 50, 99, 100].map(v => ({
                    tag: "volume " + v,
                    volume: v
                }));
    }
    function test_sliderHandleCoversTheFillEnd(data) {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const track = findChild(findChild(qs, "volumeSlider"), "sliderTrack");
        SystemControlStore.volume = data.volume;
        tryCompare(track, "sliderValue", data.volume);
        const handle = track._highlightItem, line = track._progressBarItem;
        // Both glide to a new value.
        tryVerify(() => Math.abs(handle.x + handle.width / 2 - grooveX(track, data.volume / 100)) < 0.5, 2000, "handle at the value");
        tryVerify(() => Math.abs(line.width - (data.volume / 100 * (track._backgroundItem.width - line.height) + line.height)) < 0.5, 2000);
        const centre = handle.x + handle.width / 2;
        // The line's lit end is its cap's centre.
        const end = line.x + line.width - line.height / 2;
        // The handle is turned upright: its height lies along the groove.
        verify(Math.abs(end - centre) < handle.height / 2, "line ends under the handle: " + end + " vs " + centre);
    }

    // A soft tick at either end of a drag, and none between.
    function test_sliderTicksAtTheEnds() {
        fit.height = 1300;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const ticks = [];
        const was = MHaptics.backend;
        MHaptics.backend = {
            enabled: true,
            tick: () => ticks.push("tick"),
            light: () => {}
        };
        waitForRendering(qs);
        revealSliders();
        const track = findChild(brightnessSlider(), "sliderTrack");
        SystemControlStore.brightness = 0;
        const at = f => track.mapToItem(qs, track.leftMargin + f * track._grooveWidth, track.height / 2);
        mousePress(qs, at(0.5).x, at(0.5).y);
        // A finger's first move comes a frame after it lands.
        wait(20);
        const path = [];
        for (let i = 1; i <= 12; ++i)
            path.push(0.5 + 0.6 * i / 12);
        for (let i = 1; i <= 24; ++i)
            path.push(1.1 - 1.2 * i / 24);
        for (const f of path) {
            mouseMove(qs, at(f).x, at(f).y);
            wait(20);
        }
        mouseRelease(qs, at(0).x, at(0).y);
        MHaptics.backend = was;
        compare(ticks.length, 2, "one at 100, one at 0");
    }

    // The night light warms a front light by the warmth under brightness,
    // shown only on a device with one and while the night light is on.
    function test_warmthSliderWithAWarmLightAtNight() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const slider = findChild(qs, "warmthSlider");
        verify(!slider.visible);
        SystemControlStore.isNightLightOn = true;
        verify(!slider.visible, "no warm light");
        SystemControlStore.hasWarmLight = true;
        verify(slider.visible);
        compare(slider.value, 61);
        // The column places it on the next polish.
        wait(50);
        const track = findChild(slider, "sliderTrack");
        // Silica reads a press along the groove from its margin.
        mouseClick(track, track.leftMargin + 0.25 * track._grooveWidth, track.height / 2);
        compare(SystemControlStore.nightLightWarmth, 25);
        compare(slider.value, 25);
        SystemControlStore.isNightLightOn = false;
        verify(!slider.visible);
        SystemControlStore.hasWarmLight = false;
        SystemControlStore.nightLightWarmth = 61;
    }

    function test_verticalSwipeOnSliderScrolls_data() {
        return [
            {
                tag: "touch",
                touch: true
            },
            {
                tag: "mouse",
                touch: false
            }
        ];
    }

    function test_verticalSwipeOnSliderScrolls(data) {
        revealSliders();
        const y = scroll().contentY;
        const track = findChild(brightnessSlider(), "sliderTrack");
        const p = track.mapToItem(qs, track.width / 2, track.height / 2);
        const before = SystemControlStore.brightness = 40;
        data.touch ? touchDrag(p.y, -150, p.x) : mouseDrag(p.y, -150, p.x);
        verify(UIStore.quickSettingsOpen);
        verify(scroll().contentY > y, "content scrolled");
        verify(Math.abs(SystemControlStore.brightness - before) < 10, "barely moved: " + SystemControlStore.brightness);
    }

    SignalSpy {
        id: launchSpy
        target: qs
        signalName: "launchApp"
    }

    function nowPlaying() {
        return findChild(qs, "nowPlaying");
    }

    function resetPlayer(active) {
        MPRIS2Controller.hasActivePlayer = active;
        MPRIS2Controller.isPlaying = active;
        MPRIS2Controller.playerName = active ? "Shortwave" : "";
        MPRIS2Controller.desktopEntry = active ? "de.haeckerfelix.Shortwave" : "";
        MPRIS2Controller.trackTitle = "";
        MPRIS2Controller.trackArtist = active ? "CJME News/Talk 980" : "";
        MPRIS2Controller.canGoPrevious = false;
        MPRIS2Controller.canGoNext = false;
        MPRIS2Controller.calls = [];
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        wait(0);
    }

    function cleanup() {
        MPRIS2Controller.hasActivePlayer = false;
        MPRIS2Controller.isPlaying = false;
    }

    // Hidden until something plays; a paused player keeps its card until
    // its app quits or ten minutes pass.
    function test_mediaCardFollowsThePlayer() {
        resetPlayer(false);
        verify(!nowPlaying().visible, "never played");
        MPRIS2Controller.hasActivePlayer = true;
        verify(!nowPlaying().visible, "a player that hasn't played");
        MPRIS2Controller.isPlaying = true;
        verify(nowPlaying().visible, "playing");
        MPRIS2Controller.isPlaying = false;
        verify(nowPlaying().visible, "paused");
        const expiry = findChild(qs, "mediaExpiry");
        verify(expiry.running);
        compare(expiry.interval, 10 * 60 * 1000);
        expiry.triggered();
        verify(!nowPlaying().visible, "paused too long");
        MPRIS2Controller.isPlaying = true;
        verify(nowPlaying().visible, "playing again");
        verify(!expiry.running);
        MPRIS2Controller.isPlaying = false;
        MPRIS2Controller.hasActivePlayer = false;
        verify(!nowPlaying().visible, "its app quit");
        MPRIS2Controller.hasActivePlayer = true;
        verify(!nowPlaying().visible, "back, but not played since");
    }

    // A short shade shows the alarm, event and battery in the music's place.
    function test_infoRowTakesTheMusicPlaceOnAShortShade() {
        const info = findChild(qs, "infoRow");
        verify(!qs.roomy);
        verify(info.visible);
        MPRIS2Controller.hasActivePlayer = true;
        MPRIS2Controller.isPlaying = true;
        verify(nowPlaying().visible);
        verify(!info.visible);
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        verify(qs.roomy);
        verify(info.visible && nowPlaying().visible, "a tall shade shows both");
    }

    // A radio station: no title, the station is the artist.
    function test_playerShowsTrackAndControls() {
        resetPlayer(true);
        const bar = nowPlaying();
        compare(bar.label, "CJME News/Talk 980");
        compare(bar.sublabel, "Shortwave");
        const play = findChild(bar, "playPauseButton");
        verify(play.visible);
        compare(play.glyph, "pause");
        compare(play.variant, "primary", "lit while it plays");
        verify(!findChild(bar, "previousButton").visible);
        verify(!findChild(bar, "nextButton").visible);

        mouseClick(play);
        compare(MPRIS2Controller.calls, ["playPause"]);
        compare(play.glyph, "play");
        compare(play.variant, "secondary", "flat while paused");
        verify(play.visible, "controls stay while paused");
        compare(bar.label, "CJME News/Talk 980");

        MPRIS2Controller.trackTitle = "Headlines";
        compare(bar.label, "Headlines");
        compare(bar.sublabel, "CJME News/Talk 980");
    }

    SignalSpy {
        id: tilesSpy
        signalName: "tilesChanged"
    }
    SignalSpy {
        id: batterySpy
        signalName: "batteryTextChanged"
    }
    SignalSpy {
        id: trackSpy
        signalName: "labelChanged"
    }
    SignalSpy {
        id: positionSpy
        signalName: "positionChanged"
    }

    // Shut, the shade follows nothing; it shows the state as it is the
    // moment it opens.
    function test_closedShadeHoldsStill() {
        resetPlayer(true);
        SystemControlStore.isBluetoothOn = true;
        UIStore.closeQuickSettings();
        tryCompare(qs, "drawnHeight", 0);
        tilesSpy.target = qs;
        batterySpy.target = qs;
        trackSpy.target = nowPlaying();
        positionSpy.target = nowPlaying();
        [tilesSpy, batterySpy, trackSpy, positionSpy].forEach(spy => spy.clear());
        for (let i = 1; i <= 10; i++) {
            BluetoothManagerCpp.pairedDevices = [
                {
                    name: "Buds " + i,
                    connected: true
                }
            ];
            SystemControlStore.isLocationOn = i % 2 === 1;
            Power.estimatedBatteryTime = 60 * i;
            MPRIS2Controller.trackTitle = "Track " + i;
            MPRIS2Controller.position = i * 1e6;
        }
        compare(tilesSpy.count, 0, "tiles rebuilt while shut");
        compare(batterySpy.count, 0, "battery re-read while shut");
        compare(trackSpy.count, 0, "track re-read while shut");
        compare(positionSpy.count, 0, "position re-read while shut");

        UIStore.openQuickSettings();
        tryVerify(() => qs.drawnHeight > 0);
        compare(tilesSpy.count, 1);
        compare(findChild(qs, "card_bluetooth").label, "Buds 10");
        compare(qs.tileById("location").on, false);
        compare(findChild(qs, "batteryCard").label, "82% · 10 h left");
        compare(nowPlaying().label, "Track 10");
        compare(nowPlaying().position, 10);

        BluetoothManagerCpp.pairedDevices = [];
        SystemControlStore.isBluetoothOn = false;
        Power.estimatedBatteryTime = -1;
        MPRIS2Controller.position = 0;
        [tilesSpy, batterySpy, trackSpy, positionSpy].forEach(spy => spy.target = null);
    }

    // Whoever dragged the shade and let go without deciding, it rests shut
    // or fully open, never part-way.
    function test_unfinishedDragComesToRest_data() {
        return [
            {
                tag: "closing",
                open: false
            },
            {
                tag: "open",
                open: true
            }
        ];
    }
    function test_unfinishedDragComesToRest(data) {
        UIStore.quickSettingsOpen = data.open;
        UIStore.quickSettingsDragging = true;
        UIStore.quickSettingsHeight = 60;
        compare(qs.drawnHeight, 60);
        UIStore.quickSettingsDragging = false;
        tryCompare(UIStore, "quickSettingsHeight", data.open ? qs.maxHeight : 0);
        compare(UIStore.quickSettingsOpen, data.open);
        tryCompare(qs, "drawnHeight", UIStore.quickSettingsHeight);
        verify(!qs.tracker.active);
    }

    function test_closeDuringDragComesToRest() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const seq = touchEvent(qs);
        seq.press(0, qs, 4, 300).commit();
        for (let i = 1; i <= 5; ++i) {
            wait(16);
            seq.move(0, qs, 4, 300 - 20 * i).commit();
        }
        verify(UIStore.quickSettingsDragging);
        UIStore.closeQuickSettings();
        seq.release(0, qs, 4, 200).commit();
        wait(50);
        verify(!UIStore.quickSettingsDragging);
        compare(UIStore.quickSettingsHeight, UIStore.quickSettingsOpen ? qs.maxHeight : 0);
        tryCompare(qs, "drawnHeight", UIStore.quickSettingsHeight);
    }

    SignalSpy {
        id: closedSpy
        target: qs
        signalName: "closed"
    }

    function test_tapOffTheControlsCloses_data() {
        return [
            {
                tag: "mouse",
                touch: false
            },
            {
                tag: "touch",
                touch: true
            }
        ];
    }
    function test_tapOffTheControlsCloses(data) {
        closedSpy.clear();
        if (data.touch) {
            touchEvent(qs).press(0, qs, 4, 200).commit();
            touchEvent(qs).release(0, qs, 4, 200).commit();
        } else {
            mouseClick(qs, 4, 200);
        }
        compare(closedSpy.count, 1);
    }

    // A media control is not a tap on the shade.
    function test_transportTapLeavesShadeOpen_data() {
        return [
            {
                tag: "mouse",
                touch: false
            },
            {
                tag: "touch",
                touch: true,
                jitter: 0
            },
            {
                tag: "touch jitter",
                touch: true,
                jitter: 4
            },
            {
                tag: "touch slide",
                touch: true,
                jitter: 14
            }
        ];
    }
    function test_transportTapLeavesShadeOpen(data) {
        resetPlayer(true);
        const play = findChild(nowPlaying(), "playPauseButton");
        waitForItemPolished(play.parent);
        const h = UIStore.quickSettingsHeight;
        closedSpy.clear();
        if (data.touch) {
            const p = play.mapToItem(qs, play.width / 2, play.height / 2);
            const seq = touchEvent(qs);
            seq.press(0, qs, p.x, p.y).commit();
            for (let i = 1; i <= 4; ++i) {
                wait(16);
                seq.move(0, qs, p.x + (i % 2) * data.jitter / 2, p.y - data.jitter * i / 4).commit();
            }
            seq.release(0, qs, p.x, p.y - data.jitter).commit();
        } else {
            mouseClick(play);
        }
        wait(50);
        compare(MPRIS2Controller.calls, ["playPause"]);
        compare(closedSpy.count, 0);
        verify(!UIStore.quickSettingsDragging);
        verify(UIStore.quickSettingsOpen);
        compare(UIStore.quickSettingsHeight, h);
    }

    function test_previousAndNextFollowCapabilities() {
        resetPlayer(true);
        MPRIS2Controller.canGoPrevious = true;
        MPRIS2Controller.canGoNext = true;
        const prev = findChild(nowPlaying(), "previousButton");
        const next = findChild(nowPlaying(), "nextButton");
        verify(prev.visible && next.visible);
        // Laid out on the next polish.
        waitForItemPolished(prev.parent);
        mouseClick(prev);
        mouseClick(next);
        compare(MPRIS2Controller.calls, ["previous", "next"]);
    }

    function test_tapOpensThePlayingApp() {
        resetPlayer(true);
        launchSpy.clear();
        mouseClick(findChild(nowPlaying(), "nowBarArea"), 10, 10);
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0].id, "de.haeckerfelix.Shortwave");
        compare(MPRIS2Controller.calls, [], "the text is not a control");
    }

    // Tasks launches an app by its "id" key.
    // Without a SIM there is no data to switch on: the tile fades.
    function test_mobileTileUnavailableWithoutSim() {
        Modem.modemEnabled = true;
        Modem.simPresent = false;
        compare(qs.tileById("cellular").available, false);
        Modem.simPresent = true;
        compare(qs.tileById("cellular").available, true);
        Modem.modemEnabled = false;
    }

    function test_settingsButtonLaunchesSettings() {
        launchSpy.clear();
        mouseClick(findChild(qs, "settingsButton"));
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0].id, "settings");
    }

    // As many switches across as fit two touch targets or the widest name, at
    // least three and at most five.
    function test_columnsFollowTheWidth() {
        const seen = [];
        for (let w = 360; w <= 2400; w += 20) {
            qs.width = w;
            const s = Math.max(2 * Constants.touchTargetMinimum, qs.tileChrome + (qs.roomy ? qs.discFloor : qs.compactDisc) + qs.widestExtraSmall);
            compare(qs.tileMinWidth, s);
            compare(qs.tileColumns, Math.max(3, Math.min(5, Math.floor((qs.contentWidth + qs.gridGap) / (s + qs.gridGap)))), "at " + w);
            if (qs.tileColumns > 3)
                verify(qs.tileWidth >= s, "a switch is at least " + s);
            if (seen.indexOf(qs.tileColumns) < 0)
                seen.push(qs.tileColumns);
        }
        compare(seen, [3, 4, 5]);
        qs.width = 720;
        compare(qs.tileColumns, 3);
        // A tall phone (the Jolla: 1032 px, 7 mm = 108 px): a tall shade
        // measures its names beside the smallest disc it draws, and gets four
        // columns of at least two touch targets each where they fit.
        const was = Constants.touchTargetMinimum;
        Constants.touchTargetMinimum = 108;
        qs.width = 1032;
        fit.height = 5000;
        verify(qs.roomy);
        const tall = Math.max(2 * 108, qs.tileChrome + qs.discFloor + qs.widestExtraSmall);
        compare(qs.tileMinWidth, tall);
        compare(qs.tileColumns, Math.max(3, Math.min(5, Math.floor((qs.contentWidth + qs.gridGap) / (tall + qs.gridGap)))));
        verify(qs.tileWidth >= 2 * 108 || qs.tileColumns === 3, "a switch is two touch targets wide");
        // The cards and the shortcuts stay three across on the cards' columns.
        fuzzyCompare(card("wifi").width, qs.cardWidth, 0.5);
        compare(findChild(qs, "shortcutsRow").columns, 3);
        Constants.touchTargetMinimum = was;
        qs.width = 720;
    }

    // Every switch and card shares one disc and one type scale; a card
    // keeps its name's room beside the disc and its chevron's column, and a
    // switch its widest name.
    function test_oneDiscAndOneTypeScale() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        verify(qs.roomy);
        verify(qs.widestSmall > 0 && qs.widestExtraSmall > 0);
        const floor = Silica.Theme.iconSizeSmall + Silica.Theme.paddingSmall;
        const widest = qs.largeText ? qs.widestSmall : qs.widestExtraSmall;
        verify(qs.discSize === floor || qs.tileChrome + qs.discSize + widest <= qs.tileWidth + 1, "the widest name fits beside the disc");
        const wifi = card("wifi");
        verify(qs.discSize === floor || wifi.textRoom >= qs.cardNameEms * qs.labelSize - 1, "a card keeps its name's room");
        const discs = [findChild(wifi, "cardDisc"), findChild(findChild(qs, "batteryCard"), "cardDisc"), findChild(qs, "ring")];
        for (const d of discs)
            compare(d.width, qs.discSize);
        compare(wifi.labelSize, qs.labelSize);
        compare(wifi.statusSize, qs.statusSize);
        compare(findChild(qs, "batteryCard").labelSize, qs.labelSize);
        compare(nowPlaying().labelSize, qs.labelSize);
        compare(nowPlaying().sublabelSize, qs.statusSize);
        compare(wifi.height, qs.rowHeight);
        compare(brightnessSlider().height, qs.rowHeight);
        verify(nowPlaying().rich, "a tall shade's now playing is rich");
        fit.height = 400;
        UIStore.quickSettingsHeight = qs.maxHeight;
        verify(!nowPlaying().rich);
        compare(nowPlaying().height, qs.rowHeight);
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        qs.width = 1600;
        verify(qs.largeText, "room for the larger text");
        compare(qs.labelSize, Silica.Theme.fontSizeSmall);
        verify(qs.tileChrome + qs.discSize + qs.widestSmall <= qs.tileWidth);
        qs.width = 720;
    }

    // Now playing sits on a card, as the rows above and below it.
    function test_nowPlayingSitsOnACard() {
        MPRIS2Controller.hasActivePlayer = true;
        MPRIS2Controller.isPlaying = true;
        const surface = findChild(nowPlaying(), "nowPlayingCard");
        verify(surface.visible);
        compare(surface.width, nowPlaying().width);
        compare(surface.radius, Silica.Theme.paddingMedium);
    }

    function tiles(item, out) {
        out = out || [];
        for (let i = 0; i < item.children.length; ++i) {
            const c = item.children[i];
            if (c.hasPage !== undefined && c.label !== undefined)
                out.push(c);
            tiles(c, out);
        }
        return out;
    }

    // Automatic brightness is the brightness slider's own switch: its disc,
    // lit when on, a ring when off; not a switch in the grid.
    function test_autoBrightnessIsTheSlidersSwitch() {
        verify(!tiles(qs).find(t => t.iconName === "sun"), "no grid switch");
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const slider = brightnessSlider(), disc = findChild(slider, "sliderDisc"), sw = findChild(slider, "sliderSwitch");
        verify(slider.checkable && disc.visible && sw.visible);
        compare(sw.Accessible.name, "Auto brightness");
        fuzzyCompare(disc.width, qs.discSize, 0.5);
        SystemControlStore.isAutoBrightnessOn = false;
        verify(Qt.colorEqual(disc.color, Silica.Theme.rgba(MColors.accentFill, 0)), "off: a ring");
        const level = SystemControlStore.brightness;
        mouseClick(sw);
        verify(SystemControlStore.isAutoBrightnessOn);
        compare(SystemControlStore.brightness, level, "a tap on the disc leaves the level");
        tryVerify(() => Qt.colorEqual(disc.color, MColors.accentFill), 1000, "on: lit");
        mouseClick(sw);
        verify(!SystemControlStore.isAutoBrightnessOn);
        launchSpy.clear();
        mousePress(sw);
        tryVerify(() => launchSpy.count === 1, 2000, "holding the disc opens its page");
        compare(launchSpy.signalArguments[0][0].route, "display");
        mouseRelease(sw);
        verify(!SystemControlStore.isAutoBrightnessOn, "a hold doesn't switch");
        Display.lightAvailable = false;
        verify(!disc.visible && !sw.visible, "no sensor, no switch");
        Display.lightAvailable = true;
        const was = SettingsManagerCpp.enabledQuickSettingsTiles;
        SettingsManagerCpp.enabledQuickSettingsTiles = was.filter(id => id !== "autobrightness");
        verify(!disc.visible, "switched off in Settings");
        SettingsManagerCpp.enabledQuickSettingsTiles = was;
        verify(!findChild(qs, "volumeSlider").checkable);
    }

    // The header's battery only while the battery card is hidden: a short
    // shade playing music.
    function test_headerBatteryOnlyWithoutTheCard() {
        const line = findChild(qs, "batteryLine");
        verify(!qs.roomy);
        verify(findChild(qs, "infoRow").visible);
        verify(!line.visible, "the card shows it");
        MPRIS2Controller.hasActivePlayer = true;
        MPRIS2Controller.isPlaying = true;
        verify(!findChild(qs, "infoRow").visible);
        verify(line.visible, "music took the card's place");
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        verify(!line.visible, "a tall shade shows the card");
    }

    // Alarm and event, which aren't switches, have a flat disc, as the
    // shortcuts; the battery card switches the saver, so its disc is a
    // switch's: lit when on, a ring when off.
    function test_infoDiscsFlatOrSwitched() {
        for (const name of ["alarmCard", "eventCard"]) {
            const disc = findChild(findChild(qs, name), "cardDisc");
            verify(Qt.colorEqual(disc.color, MColors.controlFill), name);
            compare(disc.border.width, 0);
        }
        const battery = findChild(findChild(qs, "batteryCard"), "cardDisc");
        SystemControlStore.isLowPowerMode = false;
        compare(battery.color.a, 0);
        verify(battery.border.width > 0);
        SystemControlStore.isLowPowerMode = true;
        verify(Qt.colorEqual(battery.color, MColors.accentFill));
        verify(Qt.colorEqual(battery.border.color, MColors.accentFill), "the ring fills in");
        SystemControlStore.isLowPowerMode = false;
    }

    // A switch's disc and status cross-fade as it switches.
    function test_switchCrossFades() {
        MMotion.durations = {
            tap: 400
        };
        const ring = findChild(qs, "ring");
        const tile = ring.parent;
        const was = tile.on;
        SystemControlStore.isAirplaneModeOn = false;
        wait(450);
        const off = Qt.rgba(ring.color.r, ring.color.g, ring.color.b, ring.color.a);
        SystemControlStore.isAirplaneModeOn = true;
        wait(150);
        verify(!Qt.colorEqual(ring.color, off) && !Qt.colorEqual(ring.color, MColors.accentFill), "between: " + ring.color);
        tryVerify(() => Qt.colorEqual(ring.color, MColors.accentFill), 1000);
        MMotion.durations = {};
        SystemControlStore.isAirplaneModeOn = false;
    }

    // Today, tomorrow, the weekday within the week, else the date.
    function test_daysReadRelative() {
        const alarm = findChild(qs, "alarmCard");
        const now = new Date();
        const day = n => new Date(now.getFullYear(), now.getMonth(), now.getDate() + n, 23, 59);
        AlarmManagerCpp.nextAlarm = day(0).getTime();
        compare(alarm.status, "Alarm · Today");
        AlarmManagerCpp.nextAlarm = day(1).getTime();
        compare(alarm.status, "Alarm · Tomorrow");
        AlarmManagerCpp.nextAlarm = day(2).getTime();
        compare(alarm.status, "Alarm · " + Qt.locale().dayName(day(2).getDay(), Locale.ShortFormat));
        AlarmManagerCpp.nextAlarm = day(6).getTime();
        compare(alarm.status, "Alarm · " + Qt.locale().dayName(day(6).getDay(), Locale.ShortFormat));
        AlarmManagerCpp.nextAlarm = day(7).getTime();
        compare(alarm.status, "Alarm · " + Qt.formatDate(day(7), "d MMM"));
        AlarmManagerCpp.nextAlarm = 0;
    }

    // Alarm and event times follow the 12/24-hour setting.
    function test_timesFollowTheClockSetting() {
        const alarm = findChild(qs, "alarmCard");
        const event = findChild(qs, "eventCard");
        const was = SettingsManagerCpp.timeFormat;
        const now = new Date();
        const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 7, 5);
        AlarmManagerCpp.nextAlarm = tomorrow.getTime();
        const pad = n => (n < 10 ? "0" : "") + n;
        CalendarEventsClient.events = [
            {
                title: "Stand-up",
                date: tomorrow.getFullYear() + "-" + pad(tomorrow.getMonth() + 1) + "-" + pad(tomorrow.getDate()),
                time: "14:30",
                allDay: false,
                recurring: "none"
            }
        ];
        SettingsManagerCpp.timeFormat = "24h";
        compare(alarm.label, "07:05");
        compare(event.status, "Tomorrow 14:30");
        SettingsManagerCpp.timeFormat = "12h";
        compare(alarm.label, Clock.format(tomorrow, "12h"));
        verify(/^7:05\s?AM$/.test(alarm.label), alarm.label);
        tomorrow.setHours(14, 30);
        compare(event.status, "Tomorrow " + Clock.format(tomorrow, "12h"));
        SettingsManagerCpp.timeFormat = was;
        AlarmManagerCpp.nextAlarm = 0;
        CalendarEventsClient.events = [];
    }

    // The shade frosts the whole space it is given, tall or short: no edge
    // part-way down the screen. The content's reach paces its reveal.
    function test_shadeFillsTheScreen() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        compare(qs.height, 5000);
        compare(qs.contentFit, Math.min(5000, scroll().contentHeight));
        verify(qs.contentFit < 5000);
        UIStore.quickSettingsDragging = true;
        UIStore.quickSettingsHeight = qs.contentFit;
        tryCompare(qs, "openProgress", 1);
        UIStore.quickSettingsDragging = false;
        UIStore.quickSettingsHeight = qs.maxHeight;
    }

    function card(id) {
        return findChild(qs, "card_" + id);
    }

    // A card's disc is its switch; the rest of it, with its chevron, opens
    // its settings page.
    function test_cardDiscSwitchesAndBodyOpens() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const wifi = card("wifi");
        verify(wifi);
        verify(!qs.tileIds.includes("wifi"), "Wi-Fi is a card, not a switch");
        verify(findChild(wifi, "cardChevron").visible);
        const toggle = findChild(wifi, "cardSwitch");
        const was = SystemControlStore.isWifiOn;
        SystemControlStore.calls = [];
        launchSpy.clear();
        mouseClick(toggle, toggle.width / 2, toggle.height / 2);
        compare(SystemControlStore.calls, ["wifi"]);
        compare(launchSpy.count, 0);
        mouseClick(wifi, wifi.width * 0.6, wifi.height / 2);
        compare(SystemControlStore.calls, ["wifi"], "the text doesn't switch");
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0].id, "settings");
        compare(launchSpy.signalArguments[0][0].route, "wifi");
        SystemControlStore.isWifiOn = was;
    }

    // The battery saver is on the Battery card: its disc switches it, the
    // rest opens Battery.
    function test_batteryCardSwitchesTheSaver() {
        verify(!qs.tileIds.includes("lowpower"));
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const battery = findChild(qs, "batteryCard");
        SystemControlStore.calls = [];
        SystemControlStore.isLowPowerMode = false;
        launchSpy.clear();
        const toggle = findChild(battery, "cardSwitch");
        mouseClick(toggle, toggle.width / 2, toggle.height / 2);
        compare(SystemControlStore.calls, ["lowpower"]);
        verify(battery.on);
        compare(battery.status, "Saver on");
        compare(launchSpy.count, 0);
        mouseClick(battery, battery.width * 0.7, battery.height / 2);
        compare(SystemControlStore.calls, ["lowpower"]);
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0].route, "battery");
        SystemControlStore.isLowPowerMode = false;
    }

    // Every control's hit area is at least the 7 mm minimum, at the Q25's
    // and the Jolla's density, however small it is drawn.
    // Sliders sit on cards as the cards above them: the glyph on the discs'
    // centre line, the line from where the names start, the value as far in
    // as the slider's value inset. The header keeps the cards' content inset.
    function test_slidersAndHeaderKeepTheCardsInsets() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        waitForRendering(qs);
        const wifi = card("wifi"), disc = findChild(wifi, "cardDisc"), label = findChild(wifi, "cardLabel");
        const slider = brightnessSlider(), back = findChild(slider, "sliderCard"), track = findChild(slider, "sliderTrack");
        const value = findChild(slider, "sliderValue");
        fuzzyCompare(back.mapToItem(qs, 0, 0).x, wifi.mapToItem(qs, 0, 0).x, 0.5);
        fuzzyCompare(slider.glyphCentre, disc.x + disc.width / 2, 0.5);
        fuzzyCompare(slider.trackStart, label.mapToItem(wifi, 0, 0).x, 0.5);
        fuzzyCompare(track._backgroundItem.x, slider.trackStart, 0.5);
        fuzzyCompare(slider.width - value.x - value.width, Silica.Theme.paddingLarge, 0.5);
        verify(value.x - (track._backgroundItem.x + track._backgroundItem.width) >= Silica.Theme.paddingSmall, "the line stops short of the value");
        const date = findChild(qs, "dateLabel"), power = findChild(qs, "powerButton");
        const cardLeft = wifi.mapToItem(qs, 0, 0).x;
        fuzzyCompare(date.mapToItem(qs, 0, 0).x, cardLeft + disc.x, 0.5);
        const lastCard = card("bluetooth");
        fuzzyCompare(lastCard.mapToItem(qs, lastCard.width, 0).x - power.mapToItem(qs, power.width, 0).x, disc.x, 0.5);
    }

    function test_touchTargets_data() {
        return [
            {
                tag: "Q25 295 dpi",
                minimum: Math.round(7 * 295 / 25.4),
                tall: false
            },
            {
                tag: "Jolla 392 dpi",
                minimum: Math.round(7 * 392 / 25.4),
                tall: true
            }
        ];
    }
    function test_touchTargets(data) {
        resetPlayer(true);
        MPRIS2Controller.canGoPrevious = true;
        MPRIS2Controller.canGoNext = true;
        fit.height = data.tall ? 5000 : 400;
        const was = Constants.touchTargetMinimum;
        Constants.touchTargetMinimum = data.minimum;
        wait(0);
        const hit = item => {
            const m = item.objectName === "cardSwitch" || item.objectName === "sliderTrack" ? item : item.children.find(c => c.hasOwnProperty("pressAndHoldInterval") && c.anchors.margins !== undefined);
            return m ? Qt.size(m.width, m.height) : Qt.size(0, 0);
        };
        const targets = [findChild(card("wifi"), "cardSwitch"), findChild(findChild(qs, "batteryCard"), "cardSwitch"), findChild(qs, "settingsButton"), findChild(qs, "powerButton"), findChild(nowPlaying(), "previousButton"), findChild(nowPlaying(), "playPauseButton"), findChild(nowPlaying(), "nextButton"), findChild(brightnessSlider(), "sliderTrack"), findChild(brightnessSlider(), "sliderSwitch")];
        for (const t of targets) {
            if (!t.visible)
                continue;
            const area = t.objectName === "cardSwitch" || t.objectName === "sliderTrack" || t.objectName === "sliderSwitch" ? Qt.size(t.width, t.height) : Qt.size(t.width + 2 * t.hitMargin, t.height + 2 * t.hitMargin);
            verify(area.width >= data.minimum && area.height >= data.minimum, t.objectName + " " + area.width + "x" + area.height);
        }
        // The transport's hit areas meet but don't overlap.
        const prev = findChild(nowPlaying(), "previousButton"), play = findChild(nowPlaying(), "playPauseButton");
        waitForItemPolished(play.parent);
        const gap = play.mapToItem(qs, 0, 0).x - play.hitMargin - (prev.mapToItem(qs, 0, 0).x + prev.width + prev.hitMargin);
        verify(gap >= -0.5, "previous and play overlap by " + -gap);
        Constants.touchTargetMinimum = was;
    }

    // Long names fade inside their room: a disc's gap clear of the chevron
    // or the card's edge, of the next column, and of the transport.
    function test_longNamesFadeInTheirRoom_data() {
        return [
            {
                tag: "short shade",
                tall: false
            },
            {
                tag: "tall shade",
                tall: true
            }
        ];
    }
    function test_longNamesFadeInTheirRoom(data) {
        resetPlayer(true);
        MPRIS2Controller.trackTitle = "Unfinished Sympathy (Paul Oakenfold Mix, 2012 Remaster) — Extended";
        MPRIS2Controller.trackArtist = "Massive Attack featuring Shara Nelson and the Orchestra";
        fit.height = data.tall ? 5000 : 400;
        SystemControlStore.isWifiOn = true;
        SystemStatusStore.wifiConnected = true;
        SystemStatusStore.wifiNetwork = "Quinn Home Extended Mesh Network 5 GHz";
        SystemControlStore.isBluetoothOn = true;
        BluetoothManagerCpp.pairedDevices = [
            {
                name: "Patrick's WH-1000XM5 Wireless Headphones",
                alias: "Patrick's WH-1000XM5 Wireless Headphones",
                connected: true
            }
        ];
        const now = new Date();
        const pad = n => (n < 10 ? "0" : "") + n;
        CalendarEventsClient.events = [
            {
                title: "Quarterly planning review with the whole design team",
                date: now.getFullYear() + "-" + pad(now.getMonth() + 1) + "-" + pad(now.getDate() + (now.getHours() >= 23 ? 0 : 0)),
                time: "23:59",
                allDay: false,
                recurring: "none"
            }
        ];
        qs.refreshAgenda();
        wait(0);
        const gap = Silica.Theme.paddingMedium;
        for (const id of ["wifi", "bluetooth"]) {
            const c = card(id), label = findChild(c, "cardLabel"), divider = findChild(c, "cardDivider"), chevron = findChild(c, "cardChevron");
            verify(label.implicitWidth > label.width, id + " fades");
            const end = label.mapToItem(c, label.width, 0).x;
            verify(end <= divider.x - Silica.Theme.paddingSmall + 0.5, id + " ends " + (divider.x - end) + " from the hairline");
            // The chevron centred in its column, clear of the card's edge.
            fuzzyCompare(chevron.x + chevron.width / 2, (divider.x + c.width) / 2, 0.5);
            verify(c.width - chevron.x - chevron.width >= Silica.Theme.paddingSmall / 2 - 0.5);
        }
        const event = findChild(qs, "eventCard"), eventLabel = findChild(event, "cardLabel");
        verify(eventLabel.implicitWidth > eventLabel.width, "the event fades");
        verify(eventLabel.mapToItem(event, eventLabel.width, 0).x <= event.width - gap + 0.5);
        const bar = nowPlaying(), title = findChild(bar, "nowPlayingTitle"), artist = findChild(bar, "nowPlayingArtist");
        verify(title.implicitWidth > title.width && artist.implicitWidth > artist.width, "track and artist fade");
        const titleEnd = title.mapToItem(bar, title.width, 0).x;
        if (data.tall) {
            verify(titleEnd <= bar.width - gap + 0.5);
        } else {
            const prev = findChild(bar, "previousButton");
            verify(titleEnd <= prev.mapToItem(bar, 0, 0).x - prev.hitMargin + 0.5, "clear of previous's hit area");
        }
        // A switch's name stops short of the next column by a small padding.
        const tile = tiles(qs)[0];
        const tileLabel = findChild(tile, "tileLabel");
        verify(tile.width - tileLabel.mapToItem(tile, tileLabel.width, 0).x >= Silica.Theme.paddingSmall - 0.5);
        CalendarEventsClient.events = [];
        BluetoothManagerCpp.pairedDevices = [];
    }

    // Rich, on a tall shade: the app, the position, the transport in a row of
    // its own. Compact: one row and a line for the position. Paused reads
    // paused.
    function test_nowPlayingRichAndCompact() {
        resetPlayer(true);
        MPRIS2Controller.trackTitle = "Teardrop";
        MPRIS2Controller.trackArtist = "Massive Attack";
        MPRIS2Controller.playerName = "Music";
        MPRIS2Controller.trackLength = 331e6;
        MPRIS2Controller.position = 102e6;
        MPRIS2Controller.canSeek = true;
        const bar = nowPlaying();
        verify(bar.rich);
        verify(findChild(bar, "positionSlider").visible);
        compare(findChild(bar, "nowPlayingSource").text, "Music");
        compare(findChild(bar, "positionSlider").value, 102);
        MPRIS2Controller.isPlaying = false;
        compare(findChild(bar, "nowPlayingSource").text, "Music · Paused");
        fit.height = 400;
        UIStore.quickSettingsHeight = qs.maxHeight;
        verify(!bar.rich);
        verify(!findChild(bar, "positionSlider").visible);
        verify(findChild(bar, "progressLine").visible);
        MPRIS2Controller.trackLength = 0;
        verify(!findChild(bar, "progressLine").visible, "a stream has no position");
        MPRIS2Controller.position = 0;
        MPRIS2Controller.canSeek = false;
    }

    function test_batteryShowsTimeLeftOrToFull() {
        const battery = findChild(qs, "batteryCard");
        Power.batteryLevel = 64;
        Power.isCharging = false;
        Power.estimatedBatteryTime = 9 * 60 + 20;
        compare(battery.label, "64% · 9 h left");
        Power.estimatedBatteryTime = 40;
        compare(battery.label, "64% · 40 min left");
        Power.isCharging = true;
        Power.estimatedBatteryTime = 75;
        compare(battery.label, "64% · full in 1 h");
        Power.estimatedBatteryTime = -1;
        compare(battery.label, "64% · charging");
        Power.isCharging = false;
        compare(battery.label, "64%");
        Power.batteryLevel = 82;
    }

    function test_nextAlarmAndEvent() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const alarm = findChild(qs, "alarmCard");
        const event = findChild(qs, "eventCard");
        AlarmManagerCpp.nextAlarm = 0;
        compare(alarm.status, "None set");
        const now = new Date();
        const later = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 3, 7, 0);
        AlarmManagerCpp.nextAlarm = later.getTime();
        compare(alarm.label, Clock.format(later, SettingsManagerCpp.timeFormat));
        compare(alarm.status, "Alarm · " + Qt.locale().dayName(later.getDay(), Locale.ShortFormat));
        AlarmManagerCpp.nextAlarm = 0;

        const pad = n => (n < 10 ? "0" : "") + n;
        CalendarEventsClient.events = [
            {
                title: "Team stand-up",
                date: later.getFullYear() + "-" + pad(later.getMonth() + 1) + "-" + pad(later.getDate()),
                time: "10:30",
                allDay: false,
                recurring: "none"
            }
        ];
        compare(event.label, "Team stand-up");
        later.setHours(10, 30);
        compare(event.status, Qt.locale().dayName(later.getDay(), Locale.ShortFormat) + " " + Clock.format(later, SettingsManagerCpp.timeFormat));
        launchSpy.clear();
        mouseClick(event);
        compare(launchSpy.signalArguments[0][0].id, "calendar");
        CalendarEventsClient.events = [];
        compare(event.status, "Nothing this week");
    }
}
