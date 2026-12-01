import QtQuick
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

TestCase {
    id: tc

    name: "ShellOrientation"

    QtObject {
        id: shell

        property string state: "home"
    }

    QtObject {
        id: compositor

        property var turns: []

        function setOutputOrientation(orientation) {
            turns = turns.concat([orientation]);
        }
    }

    ShellInitialization {
        id: init

        shell: shell
        compositor: compositor
    }

    function init() {
        AppModel.manifests = {
            "turner": {
                "id": "turner",
                "rotates": true
            },
            "upright": {
                "id": "upright",
                "rotates": false
            }
        };
        UIStore.currentAppId = "turner";
        Display.rotationLocked = false;
        Display.orientation = "portrait";
        shell.state = "home";
        compositor.turns = [];
    }

    function test_theShellStaysUpright() {
        for (const state of ["home", "locked", "pinEntry"]) {
            shell.state = state;
            Display.orientation = "landscape";
            compare(init.orientation, "portrait", state);
            Display.orientation = "portrait";
        }
        compare(compositor.turns, []);
    }

    function test_anAppTurnsWithThePhone() {
        shell.state = "app";
        Display.orientation = "landscape";
        compare(init.orientation, "landscape");
        Display.orientation = "landscape-inverted";
        compare(compositor.turns, ["landscape", "landscape-inverted"]);
    }

    function test_leavingTheAppTurnsTheShellBack() {
        shell.state = "app";
        Display.orientation = "landscape";
        shell.state = "home";
        compare(compositor.turns, ["landscape", "portrait"]);
        shell.state = "app";
        compare(init.orientation, "landscape");
    }

    // The accelerometer runs only for an app.
    function test_onlyAnAppWantsTheAccelerometer() {
        verify(!Display.rotationWanted);
        shell.state = "app";
        verify(Display.rotationWanted);
        shell.state = "locked";
        verify(!Display.rotationWanted);
    }

    function test_anAppThatDoesNotTurnStaysUpright() {
        UIStore.currentAppId = "upright";
        shell.state = "app";
        Display.orientation = "landscape";
        compare(init.orientation, "portrait");
        compare(compositor.turns, []);
        verify(!Display.rotationWanted);
    }

    // Flatpaks and desktop apps have no manifest; they resize as before.
    function test_anAppWithoutAManifestTurns() {
        UIStore.currentAppId = "org.gnome.Maps";
        shell.state = "app";
        Display.orientation = "landscape";
        compare(init.orientation, "landscape");
    }

    // Android turns its own display; the scene stays upright under it.
    function test_androidTurnsItsOwnDisplay() {
        UIStore.currentAppId = "deckard.org.fdroid.fdroid";
        shell.state = "app";
        verify(Display.rotationWanted);
        Display.orientation = "landscape";
        compare(init.orientation, "portrait");
        compare(compositor.turns, []);
        compare(Display.androidRotation, 1);
        Display.orientation = "landscape-inverted";
        compare(Display.androidRotation, 3);
        Display.orientation = "portrait-inverted";
        compare(Display.androidRotation, 2);
        Display.rotationLocked = true;
        compare(Display.androidRotation, 0);
        Display.rotationLocked = false;
        Display.orientation = "landscape";
        shell.state = "home";
        compare(Display.androidRotation, 0);
    }

    function test_theRotationLockKeepsAppsUpright() {
        Display.rotationLocked = true;
        shell.state = "app";
        Display.orientation = "landscape";
        compare(init.orientation, "portrait");
        Display.rotationLocked = false;
        compare(init.orientation, "landscape");
    }
}
