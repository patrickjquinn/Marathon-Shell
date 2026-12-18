import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica

// Quick Settings card: a disc and text on a card. A tap on the card opens
// what it shows. A switch card's disc is its switch, lit when on and a ring
// when off, and a hairline and a chevron in a column of their own say the
// rest opens; a card that isn't a switch has a flat disc, as the shade's
// other actions.
Item {
    id: card

    property string iconName: "square"
    property string label: ""
    property string status: ""
    property bool checkable: false
    property bool on: false
    property bool busy: false
    property real discSize: Silica.Theme.itemSizeExtraSmall * 0.75
    property real glyphSize: Silica.Theme.iconSizeSmall
    property real labelSize: Silica.Theme.fontSizeExtraSmall
    property real statusSize: Silica.Theme.fontSizeTiny
    // The chevron's column, past the hairline, the chevron centred in it.
    property real chevronColumn: Silica.Theme.iconSizeExtraSmall + Silica.Theme.paddingSmall
    readonly property real columnWidth: checkable ? chevronColumn : 0
    // Where the text may run to: short of the hairline, or the edge.
    readonly property real textRoom: width - textColumn.x - (checkable ? columnWidth + Silica.Theme.paddingSmall : Silica.Theme.paddingMedium)

    signal toggled
    signal opened

    implicitHeight: Math.max(discSize, textColumn.implicitHeight) + Silica.Theme.paddingMedium * 2

    Accessible.role: Accessible.Button
    Accessible.name: status !== "" ? label + ", " + status : label
    Accessible.onPressAction: opened()

    Rectangle {
        anchors.fill: parent
        radius: Silica.Theme.paddingMedium
        color: MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border
    }
    MPressHighlight {
        anchors.fill: parent
        down: bodyMouse.pressed && !switchMouse.pressed
    }

    Rectangle {
        id: disc

        readonly property bool lit: card.checkable && card.on

        objectName: "cardDisc"
        x: Silica.Theme.paddingMedium
        anchors.verticalCenter: parent.verticalCenter
        width: card.discSize
        height: width
        radius: width / 2
        color: lit ? MColors.accentFill : card.checkable ? Silica.Theme.rgba(MColors.accentFill, 0) : MColors.controlFill
        opacity: card.busy && busyPulse.dim ? 0.6 : 1
        scale: switchMouse.pressed ? 0.94 : 1

        Behavior on scale {
            NumberAnimation {
                duration: MMotion.durationFor("microPress")
                easing.type: MMotion.easingFor("microPress")
            }
        }
        // The ring fills into the disc as it lights.
        border.width: card.checkable ? Math.max(1, Math.round(Silica.Theme.paddingSmall / 4)) : 0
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
            name: card.iconName
            size: card.glyphSize
            color: disc.lit ? "white" : Silica.Theme.primaryColor

            Behavior on color {
                ColorAnimation {
                    duration: MMotion.durationFor("tap")
                }
            }
        }
    }

    Column {
        id: textColumn

        x: disc.x + disc.width + Silica.Theme.paddingMedium
        anchors.verticalCenter: parent.verticalCenter
        width: card.textRoom

        // A network's or a device's name can be any length: it fades out.
        Silica.Label {
            objectName: "cardLabel"
            width: parent.width
            text: card.label
            color: Silica.Theme.primaryColor
            font.pixelSize: card.labelSize
            truncationMode: Silica.TruncationMode.Fade
        }
        Silica.Label {
            objectName: "cardStatus"
            width: parent.width
            text: card.status
            color: disc.lit ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
            font.pixelSize: card.statusSize
            truncationMode: Silica.TruncationMode.Fade

            Behavior on color {
                ColorAnimation {
                    duration: MMotion.durationFor("tap")
                }
            }
        }
    }

    Rectangle {
        objectName: "cardDivider"
        visible: card.checkable
        x: parent.width - card.columnWidth
        anchors.verticalCenter: parent.verticalCenter
        width: 1
        height: parent.height - Silica.Theme.paddingMedium * 2
        color: MColors.whiteOverlay16
    }
    GlyphIcon {
        id: chevron

        objectName: "cardChevron"
        visible: card.checkable
        x: parent.width - card.columnWidth + (card.columnWidth - size) / 2
        anchors.verticalCenter: parent.verticalCenter
        name: "caret-right"
        size: Silica.Theme.iconSizeExtraSmall
        color: bodyMouse.pressed && !switchMouse.pressed ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
    }

    Timer {
        id: busyPulse

        property bool dim: false

        interval: 500
        repeat: true
        running: card.busy && card.visible && !MMotion.reduceMotion
        onRunningChanged: dim = false
        onTriggered: dim = !dim
    }

    MouseArea {
        id: bodyMouse

        objectName: "cardBody"
        anchors.fill: parent
        onClicked: {
            MHaptics.light();
            card.opened();
        }
    }
    // The disc's column, out to the touch minimum each way.
    MouseArea {
        id: switchMouse

        objectName: "cardSwitch"
        visible: card.checkable
        anchors.verticalCenter: parent.verticalCenter
        width: Math.max(textColumn.x, Constants.touchTargetMinimum)
        height: Math.max(parent.height, Constants.touchTargetMinimum)
        Accessible.role: Accessible.CheckBox
        Accessible.name: card.label
        Accessible.checked: card.on
        Accessible.onToggleAction: card.toggled()
        Accessible.onPressAction: card.toggled()
        onClicked: {
            MHaptics.light();
            card.toggled();
        }
    }
}
