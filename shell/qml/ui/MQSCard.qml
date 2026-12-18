import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica

// Quick Settings card: a disc, what it shows over how it stands, and a
// chevron to its page. A switch card's disc toggles and the rest opens its
// page; `bodyToggles` makes the whole card the switch and leaves the chevron
// to open. A card that isn't a switch opens wherever it is tapped.
Item {
    id: card

    property string iconName: "square"
    property string label: ""
    property string status: ""
    property bool checkable: false
    property bool on: false
    property bool bodyToggles: false
    property bool busy: false
    property real discSize: Silica.Theme.itemSizeExtraSmall * 0.75
    property real glyphSize: Silica.Theme.iconSizeSmall
    property real labelSize: Silica.Theme.fontSizeExtraSmall
    property real statusSize: Silica.Theme.fontSizeTiny

    signal toggled
    signal opened

    implicitHeight: Math.max(discSize + Silica.Theme.paddingMedium * 2, textColumn.implicitHeight + Silica.Theme.paddingMedium * 2)

    Accessible.role: Accessible.Button
    Accessible.name: status !== "" ? label + ", " + status : label
    Accessible.checkable: checkable
    Accessible.checked: checkable && on
    Accessible.onPressAction: checkable ? toggled() : opened()

    Rectangle {
        anchors.fill: parent
        radius: Silica.Theme.paddingMedium
        color: MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border
    }
    MPressHighlight {
        anchors.fill: parent
        down: bodyMouse.pressed || discMouse.pressed || chevronMouse.pressed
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
        color: lit ? MColors.accentFill : card.checkable ? "transparent" : Silica.Theme.rgba(Silica.Theme.highlightColor, 0.16)
        opacity: card.busy && busyPulse.dim ? 0.6 : 1
        border.width: card.checkable && !lit ? Math.max(1, Math.round(Silica.Theme.paddingSmall / 4)) : 0
        border.color: MColors.eink ? MColors.border : Silica.Theme.secondaryColor

        GlyphIcon {
            anchors.centerIn: parent
            name: card.iconName
            size: card.glyphSize
            color: disc.lit ? "white" : card.checkable ? Silica.Theme.primaryColor : Silica.Theme.highlightColor
        }
    }

    Column {
        id: textColumn

        anchors.left: disc.right
        anchors.leftMargin: Silica.Theme.paddingMedium
        anchors.right: chevron.visible ? chevron.left : parent.right
        anchors.rightMargin: chevron.visible ? 0 : Silica.Theme.paddingSmall
        anchors.verticalCenter: parent.verticalCenter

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
            visible: text !== ""
            text: card.status
            color: disc.lit ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
            font.pixelSize: card.statusSize
            truncationMode: Silica.TruncationMode.Fade
        }
    }

    GlyphIcon {
        id: chevron

        // Where a tap opens a page, beside a switch.
        visible: card.checkable
        anchors.right: parent.right
        anchors.rightMargin: Silica.Theme.paddingSmall / 2
        anchors.verticalCenter: parent.verticalCenter
        name: "caret-right"
        size: Math.round(Silica.Theme.iconSizeExtraSmall * 0.75)
        color: Silica.Theme.secondaryColor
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
            card.checkable && card.bodyToggles ? card.toggled() : card.opened();
        }
    }
    MouseArea {
        id: discMouse

        objectName: "cardToggle"
        visible: card.checkable && !card.bodyToggles
        width: disc.x * 2 + disc.width
        height: parent.height
        onClicked: {
            MHaptics.light();
            card.toggled();
        }
    }
    MouseArea {
        id: chevronMouse

        objectName: "cardChevron"
        visible: card.bodyToggles
        anchors.right: parent.right
        width: chevron.width + Silica.Theme.paddingLarge * 2
        height: parent.height
        onClicked: {
            MHaptics.light();
            card.opened();
        }
    }
}
