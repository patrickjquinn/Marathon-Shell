import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

// The compositor turns the window's content item (applySceneRotation); the
// turn holds the shell's last frame upright over it until the app is ready.
TestCase {
    name: "SceneTurn"
    when: windowShown

    Window {
        id: win

        width: 360
        height: 1140
        visible: true

        Rectangle {
            id: shell

            anchors.fill: parent
            color: "steelblue"
        }

        SceneTurn {
            id: turner

            source: shell
            compositor: compositor
        }
    }

    QtObject {
        id: compositor

        property var turns: []

        function setOutputOrientation(orientation) {
            turns = turns.concat([orientation]);
            const degrees = {
                "landscape": 90,
                "portrait-inverted": 180,
                "landscape-inverted": 270
            }[orientation] || 0;
            const scene = win.contentItem;
            scene.transformOrigin = Item.TopLeft;
            scene.rotation = degrees;
            scene.width = degrees % 180 ? win.height : win.width;
            scene.height = degrees % 180 ? win.width : win.height;
            scene.x = degrees === 90 || degrees === 180 ? win.width : 0;
            scene.y = degrees === 180 || degrees === 270 ? win.height : 0;
        }
    }

    function init() {
        MMotion.durations = {
            "hero": 200
        };
        turner.ready = true;
        compositor.turns = [];
    }

    function cleanup() {
        MMotion.durations = {};
        MMotion.reduceMotion = false;
        MMotion.instant = false;
        turner.ready = true;
        if (turner._applied !== "portrait") {
            turner.turn("portrait");
            tryVerify(() => !turner.visible, 2000);
        }
    }

    function frame() {
        return turner.children.find(c => c.sourceComponent !== undefined);
    }

    function test_theFrameHoldsUntilTheAppHasDrawn() {
        turner.ready = false;
        turner.turn("landscape");
        // The frame is captured before the scene turns.
        compare(compositor.turns, []);
        tryVerify(() => compositor.turns.length === 1);
        compare(turner.liveAngle, -90);
        compare(frame().rotation, -90);
        // Centred in the turned scene, so it stands as it did.
        compare(frame().width, 360);
        compare(frame().x, (1140 - 360) / 2);
        wait(200);
        compare(turner.liveAngle, -90);
        turner.ready = true;
        tryVerify(() => turner.liveAngle > -90 && turner.liveAngle < 0);
        tryVerify(() => !turner.visible);
        compare(turner.liveAngle, 0);
        compare(compositor.turns, ["landscape"]);
    }

    function test_aClientThatNeverRedrawsDoesNotKeepTheFrameUp() {
        turner.ready = false;
        turner.turn("landscape-inverted");
        tryVerify(() => compositor.turns.length === 1);
        tryVerify(() => !turner.visible, 1500);
        compare(turner.liveAngle, 0);
    }

    function test_turnsTheShortWayRound() {
        turner.turn("landscape");
        tryVerify(() => !turner.visible, 1500);
        turner.ready = false;
        turner.turn("landscape-inverted");
        tryVerify(() => compositor.turns.length === 2);
        compare(turner.liveAngle, -180);
        turner.ready = true;
        tryVerify(() => !turner.visible, 1500);
        turner.turn("portrait");
        turner.ready = false;
        tryVerify(() => compositor.turns.length === 3);
        compare(turner.liveAngle, -90);
    }

    function test_reducedMotionOnlyFades() {
        MMotion.reduceMotion = true;
        turner.turn("landscape");
        tryVerify(() => turner._phase === "turn");
        compare(turner.liveAngle, 0);
        compare(frame().rotation, -90);
        tryVerify(() => !turner.visible, 1500);
    }

    function test_instantMotionTurnsAtOnce() {
        MMotion.instant = true;
        turner.turn("landscape");
        compare(compositor.turns, ["landscape"]);
        verify(!turner.visible);
    }

    function test_aTurnWhileCapturingTakesTheLatest() {
        // Held until the app draws, so the angle is read before the turn.
        turner.ready = false;
        turner.turn("landscape");
        turner.turn("landscape-inverted");
        tryVerify(() => compositor.turns.length === 1);
        compare(compositor.turns, ["landscape-inverted"]);
        compare(turner.liveAngle, 90);
    }
}
