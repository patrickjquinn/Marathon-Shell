import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica

// Quick Settings card: a disc and what it shows over how it stands; a switch
// card adds a hairline and a chevron in a column of its own at the right.
// A tap on a switch card switches it and the chevron's column opens its
// page; a card that isn't a switch opens wherever it is tapped. Stacked, the
// disc sits over the text, leaving the text the card's width.
Item {
    id: card

    property string iconName: "square"
    property string label: ""
    property string status: ""
    property bool checkable: false
    property bool on: false
    property bool busy: false
    property bool stacked: false
    property real discSize: Silica.Theme.itemSizeExtraSmall * 0.75
    property real glyphSize: Silica.Theme.iconSizeSmall
    property real labelSize: Silica.Theme.fontSizeExtraSmall
    property real statusSize: Silica.Theme.fontSizeTiny
    // The chevron's column; its hit area reaches the touch minimum.
    readonly property real columnWidth: checkable ? chevron.size + Silica.Theme.paddingMedium * 2 : 0
    // Where the text may run to.
    readonly property real textRoom: width - (stacked ? 0 : discSize + Silica.Theme.paddingMedium) - Silica.Theme.paddingMedium - Silica.Theme.paddingSmall - columnWidth

    signal toggled
    signal opened

    implicitHeight: stacked ? discSize + Silica.Theme.paddingSmall + textColumn.implicitHeight + Silica.Theme.paddingLarge * 2 : Math.max(discSize, textColumn.implicitHeight) + Silica.Theme.paddingMedium * 2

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
        width: parent.width - card.columnWidth
        height: parent.height
        down: bodyMouse.pressed
    }
    MPressHighlight {
        x: parent.width - card.columnWidth
        width: card.columnWidth
        height: parent.height
        down: chevronMouse.pressed
    }

    Rectangle {
        id: disc

        readonly property bool lit: card.checkable && card.on

        objectName: "cardDisc"
        x: Silica.Theme.paddingMedium
        y: card.stacked ? Silica.Theme.paddingLarge : (parent.height - height) / 2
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

        x: card.stacked ? Silica.Theme.paddingMedium : disc.x + disc.width + Silica.Theme.paddingMedium
        y: card.stacked ? disc.y + disc.height + Silica.Theme.paddingSmall : (parent.height - height) / 2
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

        visible: card.checkable
        x: parent.width - card.columnWidth + (card.columnWidth - width) / 2
        anchors.verticalCenter: parent.verticalCenter
        name: "caret-right"
        size: Silica.Theme.iconSizeExtraSmall
        color: chevronMouse.pressed ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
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
            card.checkable ? card.toggled() : card.opened();
        }
    }
    MouseArea {
        id: chevronMouse

        objectName: "cardChevron"
        visible: card.checkable
        anchors.right: parent.right
        width: Math.max(card.columnWidth, Constants.touchTargetMinimum)
        height: parent.height
        onClicked: {
            MHaptics.light();
            card.opened();
        }
    }
}
