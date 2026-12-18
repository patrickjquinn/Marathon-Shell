import QtQuick

// Plymouth's boot splash (marathon.script) at the same pixels, so the PIN pad
// and the shell take over its frame without a visible change. Positions are
// the script's, in this item's pixels, which are the panel's.
Item {
    id: root

    // PlymouthScale (main.cpp): the script's ui, 1 or 2 on a dense panel.
    property int deviceScale: 1
    // The wordmark and the progress bar.
    property real chromeOpacity: 1
    property real logoOpacity: 1
    property real progress: 0
    // 0 at the script's place, 1 at liftTarget.
    property real lift: 0
    property rect liftTarget

    readonly property string theme: "file:///usr/share/plymouth/themes/marathon/"
    readonly property string suffix: deviceScale === 2 ? "@2x" : ""
    readonly property int ui: deviceScale

    Image {
        id: logo

        readonly property real splashX: Math.floor(root.width / 2 - sourceSize.width / 2)
        readonly property real splashY: Math.floor(root.height / 2 - sourceSize.height / 2 - 24 * root.ui)

        source: root.theme + "marathon-logo" + root.suffix + ".png"
        opacity: root.logoOpacity
        x: splashX + (root.liftTarget.x - splashX) * root.lift
        y: splashY + (root.liftTarget.y - splashY) * root.lift
        width: sourceSize.width + (root.liftTarget.width - sourceSize.width) * root.lift
        height: sourceSize.height + (root.liftTarget.height - sourceSize.height) * root.lift
    }
    Image {
        // Half a disc below it: the disc is 96 across, centred in the 200 image.
        source: root.theme + "marathon-wordmark" + root.suffix + ".png"
        opacity: root.chromeOpacity
        // In image pixels: Qt reads "@2x" in a name as a scale to undo.
        width: sourceSize.width
        height: sourceSize.height
        x: Math.floor(root.width / 2 - sourceSize.width / 2)
        y: logo.splashY + (100 + 48 + 48) * root.ui - root.ui
    }
    Image {
        id: track

        source: root.theme + "progress-track.png"
        opacity: root.chromeOpacity
        width: 140 * root.ui
        height: 2 * root.ui
        x: Math.floor(root.width / 2 - width / 2)
        y: root.height - 110 * root.ui
    }
    Image {
        source: root.theme + "progress-fill.png"
        opacity: root.chromeOpacity
        visible: root.progress > 0
        x: track.x
        y: track.y
        width: Math.round(track.width * root.progress)
        height: track.height
        fillMode: Image.Stretch
    }
}
