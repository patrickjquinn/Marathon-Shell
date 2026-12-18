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
        const p0 = track.mapToItem(qs, track.width * 0.2, track.height / 2);
        const dx = track.width * 0.6;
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
        f.contentY = toEnd ? end : Math.max(0, Math.min(end - 1, y - f.height / 2));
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

    // The handle is a bar of light at the fill's edge, clear of the glyph.
    function test_sliderHandleFollowsTheValue() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const slider = findChild(qs, "volumeSlider");
        const handle = findChild(slider, "sliderHandle");
        const glyph = findChild(slider, "sliderTrack").children.find(c => c.name !== undefined);
        SystemControlStore.volume = 0;
        verify(handle.mapToItem(slider, 0, 0).x > glyph.x + glyph.width, "clear of the glyph at 0");
        const low = handle.mapToItem(slider, 0, 0).x;
        SystemControlStore.volume = 80;
        const high = handle.mapToItem(slider, 0, 0).x;
        verify(high > low, "moves with the value");
        const edge = slider.width * 0.8;
        verify(high + handle.width < edge && high + handle.width > edge - 40, "at the fill's edge");
    }

    // The fill's edge at the handle is flat; it rounds only when full, to meet the track's end.
    function test_sliderFillEdgeIsFlat() {
        fit.height = 5000;
        UIStore.quickSettingsHeight = qs.maxHeight;
        const slider = findChild(qs, "volumeSlider");
        const fill = findChild(slider, "sliderHandle").parent;
        SystemControlStore.volume = 50;
        compare(fill.topRightRadius, 0);
        compare(fill.bottomRightRadius, 0);
        verify(fill.topLeftRadius > 0, "rounded at the start");
        SystemControlStore.volume = 100;
        compare(fill.topRightRadius, fill.radius);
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
        mouseClick(track, track.width * 0.25, track.height / 2);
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
        compare(play.iconName, "pause");
        verify(!findChild(bar, "previousButton").visible);
        verify(!findChild(bar, "nextButton").visible);

        mouseClick(play);
        compare(MPRIS2Controller.calls, ["playPause"]);
        compare(play.iconName, "play");
        verify(play.visible, "controls stay while paused");
        compare(bar.label, "CJME News/Talk 980");

        MPRIS2Controller.trackTitle = "Headlines";
        compare(bar.label, "Headlines");
        compare(bar.sublabel, "CJME News/Talk 980");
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

    // As many switches across as fit at 17 mm or the widest name, at least
    // three and at most five: three on a phone, more on a tablet or a monitor.
    function test_columnsFollowTheWidth() {
        const seen = [];
        for (let w = 360; w <= 2400; w += 20) {
            qs.width = w;
            const s = Math.max(17 * Constants.pixelsPerMm, qs.tileChrome + qs.compactDisc + qs.widestExtraSmall);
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
    }

    // Every switch and card shares one disc and one type scale; a card
    // keeps its name's room beside the disc and its chevron's column, and a
    // switch its widest name.
    function test_oneDiscAndOneTypeScale() {
        fit.height = 5000;
        verify(qs.roomy);
        verify(qs.widestSmall > 0 && qs.widestExtraSmall > 0);
        const floor = Silica.Theme.iconSizeSmall + Silica.Theme.paddingSmall * 2;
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
        compare(nowPlaying().height, qs.rowHeight);
        compare(brightnessSlider().height, qs.rowHeight);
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

    // Auto brightness is a switch; the slider below shows the level.
    function test_autoBrightnessIsOnOrOff() {
        const tile = tiles(qs).find(t => t.iconName === "sun");
        verify(tile);
        compare(tile.label, "Auto brightness");
        SystemControlStore.isAutoBrightnessOn = true;
        compare(tile.status, "On");
        SystemControlStore.isAutoBrightnessOn = false;
        compare(tile.status, "Off");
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
        verify(!line.visible, "a tall shade shows the card");
    }

    // Alarm and event, which aren't switches, have a tinted disc; the
    // battery card switches the saver, so its disc is a switch's: lit when
    // on, a ring when off.
    function test_infoDiscsTintedOrSwitched() {
        const tinted = Silica.Theme.rgba(Silica.Theme.highlightColor, 0.16);
        for (const name of ["alarmCard", "eventCard"]) {
            const disc = findChild(findChild(qs, name), "cardDisc");
            verify(Qt.colorEqual(disc.color, tinted), name);
            compare(disc.border.width, 0);
        }
        const battery = findChild(findChild(qs, "batteryCard"), "cardDisc");
        SystemControlStore.isLowPowerMode = false;
        verify(Qt.colorEqual(battery.color, "transparent"));
        verify(battery.border.width > 0);
        SystemControlStore.isLowPowerMode = true;
        verify(Qt.colorEqual(battery.color, MColors.accentFill));
        compare(battery.border.width, 0);
        SystemControlStore.isLowPowerMode = false;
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

    // A tall shade opens as far as its content; a short one fills the space.
    function test_tallShadeFitsItsContent() {
        fit.height = 5000;
        compare(qs.fitHeight, Math.ceil(scroll().contentHeight));
        verify(qs.fitHeight < 5000);
        fit.height = 400;
        compare(qs.fitHeight, 400);
    }

    function card(id) {
        return findChild(qs, "card_" + id);
    }

    // A tap on a card switches it; the chevron's column, past a hairline,
    // opens its settings page, its hit area at least the touch minimum.
    function test_cardTogglesAndChevronOpens() {
        fit.height = 5000;
        const wifi = card("wifi");
        verify(wifi);
        verify(!qs.tileIds.includes("wifi"), "Wi-Fi is a card, not a switch");
        verify(findChild(wifi, "cardDivider").visible);
        const chevron = findChild(wifi, "cardChevron");
        verify(chevron.width >= Constants.touchTargetMinimum);
        const was = SystemControlStore.isWifiOn;
        SystemControlStore.calls = [];
        launchSpy.clear();
        mouseClick(wifi, wifi.width / 3, wifi.height / 2);
        compare(SystemControlStore.calls, ["wifi"]);
        compare(launchSpy.count, 0);
        mouseClick(chevron, chevron.width - 4, chevron.height / 2);
        compare(SystemControlStore.calls, ["wifi"], "the chevron doesn't switch");
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0].id, "settings");
        compare(launchSpy.signalArguments[0][0].route, "wifi");
        SystemControlStore.isWifiOn = was;
    }

    // The battery saver is on the Battery card: a tap switches it, the
    // chevron opens Battery.
    function test_batteryCardSwitchesTheSaver() {
        verify(!qs.tileIds.includes("lowpower"));
        fit.height = 5000;
        const battery = findChild(qs, "batteryCard");
        SystemControlStore.calls = [];
        SystemControlStore.isLowPowerMode = false;
        launchSpy.clear();
        mouseClick(battery, battery.width / 3, battery.height / 2);
        compare(SystemControlStore.calls, ["lowpower"]);
        verify(battery.on);
        compare(battery.status, "Saver on");
        compare(launchSpy.count, 0);
        const chevron = findChild(battery, "cardChevron");
        mouseClick(chevron, chevron.width / 2, chevron.height / 2);
        compare(SystemControlStore.calls, ["lowpower"]);
        compare(launchSpy.count, 1);
        compare(launchSpy.signalArguments[0][0].route, "battery");
        SystemControlStore.isLowPowerMode = false;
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
        compare(event.status, "No events");
    }
}
