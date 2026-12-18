import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica

// Quick Settings slider: a flat pill the lit fill grows across as the value
// rises, its glyph at the left end and the value at the right. The whole
// pill is the control; there is no thumb.
Item {
    id: root

    property string iconName: "brightness"
    property real value: 50          // 0..100
    property real from: 0
    property real to: 100
    property string a11yName: ""
    property real glyphSize: Silica.Theme.iconSizeSmall
    // From the track's left end to the glyph's centre.
    property real glyphCentre: Silica.Theme.paddingLarge + glyphSize / 2
    property real valueSize: Silica.Theme.fontSizeSmall

    signal moved(real value)

    implicitHeight: Silica.Theme.itemSizeExtraSmall

    Accessible.role: Accessible.Slider
    Accessible.name: a11yName

    readonly property real fraction: (value - from) / Math.max(1, to - from)

    Rectangle {
        id: track

        objectName: "sliderTrack"
        anchors.fill: parent
        radius: height / 2
        color: trackHit.pressed ? MColors.whiteOverlay16 : MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border

        Rectangle {
            id: fill

            // Never narrower than the glyph and the handle beside it.
            width: Math.max(parent.height, glyph.x + glyph.width + Silica.Theme.paddingSmall * 2 + handle.width, parent.width * root.fraction)
            height: parent.height
            radius: parent.radius
            // A flat edge at the handle; rounded only where it meets the track's end.
            topRightRadius: full ? radius : 0
            bottomRightRadius: full ? radius : 0
            color: MColors.accentFill

            readonly property bool full: width >= parent.width - 0.5

            // The handle, as Silica's slider: an upright bar of light at the fill's edge.
            Rectangle {
                id: handle

                objectName: "sliderHandle"
                x: parent.width - width - Silica.Theme.paddingSmall
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(2, Math.round(Silica.Theme.paddingSmall / 2))
                height: Math.round(parent.height / 2)
                radius: width / 2
                color: Silica.Theme.lightPrimaryColor
            }
        }

        GlyphIcon {
            id: glyph

            x: root.glyphCentre - width / 2
            anchors.verticalCenter: parent.verticalCenter
            name: root.iconName
            size: root.glyphSize
            // Over the fill: paper on e-paper's black, light on the deep fill.
            color: MColors.eink ? MColors.textOnAccent : Silica.Theme.lightPrimaryColor
        }

        Text {
            anchors.right: parent.right
            // Mirrors the glyph.
            anchors.rightMargin: glyph.x
            anchors.verticalCenter: parent.verticalCenter
            text: Math.round(root.value)
            color: Silica.Theme.secondaryColor
            font.family: Silica.Theme.fontFamily
            font.pixelSize: root.valueSize
            font.features: ({
                    "tnum": 1
                })
        }
    }

    MouseArea {
        id: trackHit
        // The whole pill, and at least the 7 mm minimum.
        anchors.fill: track
        anchors.topMargin: -Math.max(0, (Constants.touchTargetMinimum - track.height) / 2)
        anchors.bottomMargin: anchors.topMargin
        // Undecided until the finger passes the drag threshold:
        // sideways locks the slider against the shade's Flickable
        // and dismiss drag, vertical leaves the gesture to them.
        property bool dragging: false
        property real pressX: 0
        property real pressY: 0
        preventStealing: dragging
        // Continuous haptic on every value-step. iOS pulses
        // at every integer crossing on the Control Center
        // slider — same idea: gives the dragged track a
        // physical "click" cadence.
        property int _lastHapticStep: -1
        onPressed: {
            _lastHapticStep = -1;
            dragging = false;
            pressX = mouseX;
            pressY = mouseY;
        }
        onReleased: {
            if (!dragging)
                applyDragAt(mouseX);
            dragging = false;
            // Release haptic = settle confirmation.
            MHaptics.light();
        }
        onCanceled: dragging = false
        onPositionChanged: {
            if (!pressed)
                return;
            if (!dragging) {
                const dx = Math.abs(mouseX - pressX);
                if (dx < Application.styleHints.startDragDistance || dx <= Math.abs(mouseY - pressY))
                    return;
                dragging = true;
            }
            applyDragAt(mouseX);
        }
        // Not drag(): that is MouseArea's own grouped property.
        function applyDragAt(x) {
            const f = Math.max(0, Math.min(1, x / track.width));
            // Whole values: the stores take an int, which would truncate.
            root.value = Math.round(root.from + f * (root.to - root.from));
            const step = Math.round(root.value / 5) * 5;   // every 5%
            if (step !== _lastHapticStep) {
                _lastHapticStep = step;
                MHaptics.light();
            }
            root.moved(root.value);
        }
    }
}
