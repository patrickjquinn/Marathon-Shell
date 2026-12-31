import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth
    readonly property real du: Style.du
    readonly property real pad: control.backgroundVisible ? 1.5 * du : 0

    implicitWidth: 40 * du
    implicitHeight: Math.max(control.backgroundVisible ? 10.5 * du : 0, (area.length ? area.contentHeight : hint.implicitHeight) + 2 * pad)
    opacity: enabled ? 1 : 0.4

    Rectangle {
        anchors.fill: parent
        radius: 0.5 * root.du
        color: Style.fill
        visible: root.control.backgroundVisible

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: Style.line * (area.activeFocus ? 2 : 1)
            color: area.activeFocus ? Style.accent : Style.hintText
        }
    }

    Flickable {
        id: view

        function follow(cursor) {
            if (cursor.y < contentY)
                contentY = cursor.y;
            else if (cursor.y + cursor.height > contentY + height)
                contentY = cursor.y + cursor.height - height;
        }

        anchors.fill: parent
        anchors.margins: root.pad
        contentHeight: Math.max(area.contentHeight, height)
        interactive: area.contentHeight > height
        boundsBehavior: Flickable.StopAtBounds
        clip: interactive

        Text {
            id: hint

            width: parent.width
            text: root.control.hintText
            textFormat: Text.PlainText
            visible: area.length === 0 && area.preeditText === ""
            wrapMode: Text.Wrap
            color: Style.hintText
            font: area.font
        }

        TextEdit {
            id: area

            width: root.availableWidth - 2 * root.pad
            height: Math.max(contentHeight, view.height)
            readOnly: !root.control.editable
            textFormat: root.control.textFormat === 2 ? TextEdit.RichText : TextEdit.PlainText
            wrapMode: TextEdit.Wrap
            horizontalAlignment: root.control.horizontalText
            inputMethodHints: root.control.inputHints
            font: root.control.font
            color: root.control.ink
            selectionColor: Style.accent
            selectedTextColor: Style.onAccent
            selectByMouse: true
            activeFocusOnTab: root.control.editable
            Accessible.name: root.control.accessibility.name || root.control.hintText
            onTextChanged: {
                const most = root.control.maximumLength;
                if (most > 0 && length > most)
                    remove(most, length);
                else
                    root.control.edited();
            }
            onCursorRectangleChanged: view.follow(cursorRectangle)
            Component.onCompleted: root.control.attachText(area)
        }
    }
}
