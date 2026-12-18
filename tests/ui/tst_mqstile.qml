import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/ui"

TestCase {
    name: "MQSTile"
    when: windowShown

    Window {
        width: 360
        height: 360
        visible: true

        MQSTile {
            id: tile
            label: "Wi-Fi"
            iconName: "wifi-high"
        }
    }

    SignalSpy {
        id: heldSpy
        target: tile
        signalName: "held"
    }
    SignalSpy {
        id: toggledSpy
        target: tile
        signalName: "toggled"
    }

    function init() {
        heldSpy.clear();
        toggledSpy.clear();
        tile.on = false;
        tile.busy = false;
        tile.available = true;
    }

    // As Silica's switches: a lit disc is on, a ring is off.
    function test_onIsLitOffIsARing() {
        const ring = findChild(tile, "ring");
        compare(ring.color.a, 0, "off: no fill");
        verify(ring.border.width > 0, "off: a ring");
        tile.on = true;
        compare(ring.color, MColors.accentFill);
        // The ring fills into the disc: its edge takes the fill's colour.
        verify(Qt.colorEqual(ring.border.color, MColors.accentFill));
    }

    // A one-shot action has a flat disc, no ring.
    function test_actionIsFlat() {
        tile.checkable = false;
        const ring = findChild(tile, "ring");
        verify(Qt.colorEqual(ring.color, MColors.controlFill));
        compare(ring.border.width, 0);
        tile.checkable = true;
    }

    function test_unavailableFadesAndIgnoresTaps() {
        tile.available = false;
        verify(findChild(tile, "ring").opacity < 1);
        mouseClick(tile);
        compare(toggledSpy.count, 0);
        mousePress(tile, tile.width / 2, tile.height / 2);
        tryCompare(heldSpy, "count", 1, 2000);
        mouseRelease(tile, tile.width / 2, tile.height / 2);
    }

    function test_busyPulsesTheRing() {
        const ring = findChild(tile, "ring");
        verify(ring);
        verify(!ring.pressed);
        tile.busy = true;
        const pulse = findChild(tile, "busyPulse");
        verify(pulse.running, "busy pulse runs");
        tryVerify(() => !ring.pressed, 1000, "busy pulse dims the ring");
        tryVerify(() => ring.pressed, 1000, "busy pulse brightens the ring");
    }

    function test_busyStopsWhenResolved() {
        tile.busy = true;
        tile.busy = false;
        verify(!findChild(tile, "busyPulse").running);
    }

    function test_busyDoesNotFill() {
        const ring = findChild(tile, "ring");
        tile.busy = true;
        verify(!ring.lit);
    }

    function test_longPressHoldsWithoutToggling() {
        mousePress(tile, tile.width / 2, tile.height / 2);
        tryCompare(heldSpy, "count", 1, 2000);
        mouseRelease(tile, tile.width / 2, tile.height / 2);
        compare(toggledSpy.count, 0);
    }
}
