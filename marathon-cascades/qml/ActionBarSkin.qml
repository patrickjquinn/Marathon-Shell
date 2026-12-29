import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property var actions: control.selecting ? control.selecting.actions : control.actions
    readonly property var signature: control.selecting ? null : control.signature
    readonly property real leftEnd: lead.visible ? lead.width : 0
    readonly property real rightEnd: more.visible ? more.width : 0

    implicitWidth: availableWidth
    implicitHeight: 12 * du

    Rectangle {
        anchors.fill: parent
        color: Style.surface
    }

    Rectangle {
        width: parent.width
        height: Style.line
        color: Style.divider
    }

    BarItem {
        id: lead

        readonly property bool back: root.control.hasBack || !!root.control.selecting

        height: parent.height
        width: back ? 11 * root.du : 15 * root.du
        visible: back || (!!root.control.activeTab && root.control.tabs.length === 0)
        glyph: root.control.selecting ? "close" : back ? "back" : "tabs"
        title: back ? "" : root.control.activeTab ? root.control.activeTab.title : ""
        name: root.control.selecting ? qsTr("Cancel") : back ? (root.control.backAction ? root.control.backAction.title : "") || qsTr("Back") : qsTr("Tabs")
        onPicked: root.control.selecting ? root.control.stopSelecting() : back ? root.control.goBack() : root.control.openTabs()
    }

    Rectangle {
        x: lead.width
        y: 2 * root.du
        width: Style.line
        height: parent.height - 4 * root.du
        color: Style.divider
        visible: lead.visible
    }

    Text {
        x: lead.width + 2 * root.du
        width: parent.width - x - items.width - 2 * root.du
        anchors.verticalCenter: parent.verticalCenter
        visible: !!root.control.selecting
        text: root.control.selecting ? root.control.selecting.status : ""
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: Style.text
        font.family: Style.fontFamily
        font.pixelSize: Style.bodyText
        font.weight: Style.fontWeight
    }

    Repeater {
        model: root.control.tabs

        BarItem {
            required property var modelData
            required property int index

            x: index * width
            width: (root.width - root.rightEnd) / root.control.tabs.length
            height: root.height
            action: modelData
            chosen: modelData === root.control.activeTab
            onPicked: root.control.pickTab(modelData)
        }
    }

    // The bar's actions, around the signature action where there is one.
    Item {
        id: items

        readonly property int count: root.actions.length
        readonly property real room: root.width - root.leftEnd - root.rightEnd
        readonly property real slot: count ? Math.min(20 * root.du, (room - (root.signature ? 16 * root.du : 0)) / count) : 0
        readonly property int before: root.signature ? Math.ceil(count / 2) : count

        x: root.control.selecting ? root.width - width : root.leftEnd
        width: root.control.selecting ? count * slot : room
        height: parent.height

        Repeater {
            model: root.actions

            BarItem {
                required property var modelData
                required property int index

                readonly property bool ahead: index < items.before
                // Halves on each side of the middle, or spread over the bar.
                readonly property real half: root.width / 2 - 8 * root.du - root.leftEnd
                readonly property real rightHalf: root.width / 2 - 8 * root.du - root.rightEnd

                x: !root.signature ? index * items.slot + (items.width - items.count * items.slot) / 2 : ahead ? index * width : root.width / 2 + 8 * root.du - root.leftEnd + (index - items.before) * width
                width: !root.signature ? items.slot : ahead ? half / items.before : rightHalf / (items.count - items.before)
                height: root.height
                action: modelData
                onPicked: root.control.trigger(modelData)
            }
        }
    }

    Item {
        id: disc

        visible: !!root.signature
        enabled: visible && root.signature.enabled
        width: 13 * root.du
        height: width
        x: (root.width - width) / 2
        y: -3 * root.du
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: root.signature ? root.signature.title : ""
        Accessible.onPressAction: root.control.trigger(root.signature)
        Keys.onReturnPressed: root.control.trigger(root.signature)

        Rectangle {
            anchors.fill: parent
            radius: width / 2
            color: !disc.enabled ? Style.raised : press.pressed ? Qt.darker(Style.accent, 1.2) : Style.accent
            border.width: 0.6 * root.du
            border.color: Style.background
        }

        FocusRing {
            radius: width / 2
        }

        Picture {
            id: icon

            anchors.centerIn: parent
            width: 6.5 * root.du
            height: width
            source: root.signature ? root.signature.imageSource : ""
            image: root.signature ? root.signature.image : undefined
            tint: disc.enabled ? Style.onAccent : Style.hintText
        }

        Text {
            anchors.centerIn: parent
            width: parent.width - 2 * root.du
            visible: icon.implicitWidth <= 0
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
            text: root.signature ? root.signature.title : ""
            color: disc.enabled ? Style.onAccent : Style.hintText
            font.family: Style.fontFamily
            font.pixelSize: 0.8 * Style.smallText
        }

        TapHandler {
            id: press

            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.control.trigger(root.signature)
        }
    }

    BarItem {
        id: more

        anchors.right: parent.right
        width: 11 * root.du
        height: parent.height
        visible: root.control.hasMenu && !root.control.selecting
        glyph: "more"
        name: qsTr("More")
        onPicked: root.control.openMenu()
    }
}
