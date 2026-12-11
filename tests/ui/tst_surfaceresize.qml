import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/components"

// The compositor turns the window's content item (applySceneRotation), and
// the app is configured to the turned size. Constants catches up a debounce
// later, so the turn back must not be judged by its landscape width.
TestCase {
    name: "SurfaceResize"
    when: windowShown

    Window {
        id: win

        width: 360
        height: 1140
        visible: true

        Item {
            id: area

            anchors.fill: parent

            WaylandShellSurfaceItem {
                id: item

                surfaceObj: window
            }
        }
    }

    QtObject {
        id: xdg

        property QtObject surface: QtObject {
            property bool hasContent: true
        }
    }

    QtObject {
        id: window

        property QtObject xdgSurface: xdg
        property QtObject toplevel: QtObject {
            property QtObject xdgSurface: xdg
        }
    }

    QtObject {
        id: compositor

        property var sizes: []
        property bool discardFrontBuffer: false
        property var marathonSurfaces: ({})
        property var output: null

        function resizeToplevel(top, size) {
            sizes = sizes.concat([Qt.size(size.width, size.height)]);
        }
        property real nativeScale: 1
        function clientScale() {
            return 1;
        }
        function laysOutForDesktop() {
            return false;
        }
        function configureSettled() {
            return true;
        }
        function nudgeSurface() {
        }
        function activateSurface() {
        }
    }

    function turn(degrees) {
        const scene = win.contentItem;
        scene.transformOrigin = Item.TopLeft;
        scene.rotation = degrees;
        scene.width = degrees % 180 ? win.height : win.width;
        scene.height = degrees % 180 ? win.width : win.height;
        scene.x = degrees === 90 ? win.width : 0;
    }

    function lastSize() {
        return compositor.sizes[compositor.sizes.length - 1];
    }

    function initTestCase() {
        WaylandCompositorManager.compositor = compositor;
        item.hasSentInitialSize = false;
        item.scheduleSizeUpdate();
        tryVerify(() => compositor.sizes.length === 1);
        compare(lastSize().width, 360);
    }

    function cleanupTestCase() {
        turn(0);
        Constants.screenWidth = 360;
        WaylandCompositorManager.compositor = null;
    }

    // Until the client draws at the new size, its old buffer keeps its own
    // size: stretched, a portrait frame would be squashed into landscape.
    function test_anOldBufferIsNotStretched() {
        item.implicitWidth = 360;
        item.implicitHeight = 1140;
        verify(item.bufferFits);
        compare(item.width, 360);
        turn(90);
        verify(!item.bufferFits);
        compare(item.width, 360);
        compare(item.height, 1140);
        item.implicitWidth = 1140;
        item.implicitHeight = 360;
        verify(item.bufferFits);
        compare(item.width, 1140);
        compare(item.height, 360);
        turn(0);
    }

    function test_turnBackToPortrait() {
        const sent = compositor.sizes.length;
        turn(90);
        tryVerify(() => compositor.sizes.length === sent + 1);
        compare(lastSize().width, 1140);
        compare(lastSize().height, 360);
        // The shell's debounce lands: Constants holds the landscape width.
        Constants.screenWidth = 1140;
        turn(0);
        tryVerify(() => compositor.sizes.length === sent + 2);
        compare(lastSize().width, 360);
        compare(lastSize().height, 1140);
    }
}
