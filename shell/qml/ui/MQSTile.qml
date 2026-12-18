import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica

// Quick Settings switch, as BB10's: a disc with the glyph at the left, lit
// when on, a ring when off and faded when unavailable, as Silica's switches;
// what it is and how it stands at the right ("SKYZMTGV" over "Wi-Fi · good").
// A tap switches it; holding it opens its settings page. A one-shot action
// has a flat disc and its name alone.
Item {
    id: tile

    property string iconName: "square"
    property string label: ""
    property string status: ""
    property bool on: false
    // Nothing a tap could switch (no SIM): faded, and a tap does nothing.
    property bool available: true
    // One-shot actions (Screenshot, Camera) are buttons, not switches.
    property bool checkable: true
    // Its settings page, if it has one: holding the tile opens it.
    property bool hasPage: false
    // The backend is switching: pulse the disc as Silica's Switch.busy does.
    property bool busy: false
    property real discSize: Silica.Theme.itemSizeExtraSmall * 0.75
    property real glyphSize: Silica.Theme.iconSizeSmall
    property real labelSize: Silica.Theme.fontSizeExtraSmall
    property real statusSize: Silica.Theme.fontSizeTiny

    signal toggled
    signal held
    signal opened

    implicitWidth: Silica.Theme.itemSizeExtraLarge * 2
    implicitHeight: Math.max(discSize, textColumn.implicitHeight) + Silica.Theme.paddingMedium * 2

    Accessible.role: Accessible.Button
    Accessible.name: status !== "" ? label + ", " + status : label
    Accessible.checkable: checkable
    Accessible.checked: checkable && on
    Accessible.onPressAction: tap()
    // Tab reaches each tile on a hardware keyboard; Return or Space toggles it.
    activeFocusOnTab: true
    Keys.onReturnPressed: tap()
    Keys.onEnterPressed: tap()
    Keys.onSpacePressed: tap()

    function tap() {
        if (available)
            toggled();
    }

    MPressHighlight {
        anchors.fill: parent
        down: tileMouse.pressed
    }

    // A keyboard-focused tile wears a ring.
    Rectangle {
        anchors.fill: parent
        visible: tile.activeFocus
        radius: Silica.Theme.paddingMedium
        color: "transparent"
        border.width: Math.max(2, Math.round(Silica.Theme.paddingSmall / 2))
        border.color: Silica.Theme.highlightColor
    }

    Rectangle {
        id: disc

        readonly property bool lit: tile.checkable && tile.on
        readonly property bool pressed: tile.busy && busyPulse.bright

        objectName: "ring"
        x: Silica.Theme.paddingMedium
        anchors.verticalCenter: parent.verticalCenter
        width: tile.discSize
        height: width
        radius: width / 2
        color: lit ? MColors.accentFill : tile.checkable ? Silica.Theme.rgba(MColors.accentFill, 0) : MColors.controlFill
        opacity: (tile.available ? 1 : Silica.Theme.opacityLow) * (pressed ? 0.6 : 1)
        // The ring fills into the disc as it lights.
        border.width: tile.checkable ? Math.max(1, Math.round(Silica.Theme.paddingSmall / 4)) : 0
        border.color: lit ? MColors.accentFill : MColors.eink ? MColors.border : Silica.Theme.secondaryColor

        Behavior on color {
            ColorAnimation {
                duration: MMotion.durationFor("tap")
            }
        }
        Behavior on border.color {
            ColorAnimation {
                duration: MMotion.durationFor("tap")
            }
        }

        GlyphIcon {
            anchors.centerIn: parent
            name: tile.iconName
            size: tile.glyphSize
            color: parent.lit ? "white" : Silica.Theme.primaryColor

            Behavior on color {
                ColorAnimation {
                    duration: MMotion.durationFor("tap")
                }
            }
        }
    }

    Column {
        id: textColumn

        anchors.left: disc.right
        anchors.leftMargin: Silica.Theme.paddingMedium
        anchors.right: parent.right
        anchors.rightMargin: Silica.Theme.paddingSmall
        anchors.verticalCenter: parent.verticalCenter
        opacity: tile.available ? 1 : Silica.Theme.opacityLow

        // As a card's: a long name fades out.
        Silica.Label {
            objectName: "tileLabel"
            width: parent.width
            text: tile.label
            color: Silica.Theme.primaryColor
            font.pixelSize: tile.labelSize
            truncationMode: Silica.TruncationMode.Fade
        }
        Silica.Label {
            objectName: "status"
            width: parent.width
            visible: text !== ""
            text: tile.status
            // Silica's highlight for what is on, as Settings shows a chosen value.
            color: disc.lit ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
            font.pixelSize: tile.statusSize
            truncationMode: Silica.TruncationMode.Fade

            Behavior on color {
                ColorAnimation {
                    duration: MMotion.durationFor("tap")
                }
            }
        }
    }

    Timer {
        id: busyPulse

        property bool bright: true

        objectName: "busyPulse"
        interval: 500
        repeat: true
        running: tile.busy && tile.visible && !MMotion.reduceMotion
        onRunningChanged: bright = true
        onTriggered: bright = !bright
    }

    MouseArea {
        id: tileMouse

        anchors.fill: parent
        onClicked: tile.tap()
        // Held: its settings page, or what `held` does where it has none.
        onPressAndHold: tile.hasPage ? tile.opened() : tile.held()
    }
}
