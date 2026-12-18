pragma ComponentBehavior: Bound
import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0

// Touches and arrow keys as the app sees them.
Page {
    id: page

    objectName: "developerInputPage"
    property int forwardSteps: 0
    property int reverseSteps: 0
    property int peakContacts: 0
    property string lastKey: ""
    readonly property int contacts: Number(first.pressed) + Number(second.pressed)

    function reset() {
        forwardSteps = 0;
        reverseSteps = 0;
        peakContacts = contacts;
        lastKey = "";
    }

    function coordinates(point) {
        return point.pressed ? qsTr("X %1   Y %2").arg(Math.round(point.x)).arg(Math.round(point.y)) : qsTr("Released");
    }

    onContactsChanged: peakContacts = Math.max(peakContacts, contacts)
    onStatusChanged: {
        if (status !== PageStatus.Active) {
            pad.focus = false;
            reset();
        }
    }

    component Hint: Label {
        x: Theme.horizontalPageMargin
        width: page.width - 2 * x
        wrapMode: Text.Wrap
        font.pixelSize: Theme.fontSizeSmall
        color: Theme.secondaryColor
    }

    component Contact: Rectangle {
        required property TouchPoint point
        required property string number

        x: point.x - width / 2
        y: point.y - height / 2
        visible: point.pressed
        width: Theme.itemSizeExtraSmall
        height: width
        radius: width / 2
        color: Theme.highlightColor

        Label {
            anchors.centerIn: parent
            text: parent.number
            color: Theme.highlightBackgroundColor
        }
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Input tester")
            }
            Hint {
                text: qsTr("Touch the pad with one or two fingers. While it has focus, press an arrow key or roll the trackpad.")
            }
            Item {
                width: parent.width
                height: Theme.paddingMedium
            }
            Rectangle {
                id: pad

                objectName: "inputTestPad"
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                height: Math.max(Theme.itemSizeLarge, Math.min(page.height / 3, Theme.itemSizeLarge * 2))
                color: Theme.rgba(Theme.highlightColor, activeFocus ? 0.15 : 0.08)
                radius: Theme.paddingSmall
                clip: true
                activeFocusOnTab: true
                Accessible.role: Accessible.Button
                Accessible.name: qsTr("Focus input test pad")
                Accessible.onPressAction: forceActiveFocus()

                // System keys and focus moves stay with the shell.
                Keys.onPressed: function (event) {
                    if (page.status !== PageStatus.Active || event.modifiers !== Qt.NoModifier)
                        return;
                    switch (event.key) {
                    case Qt.Key_Up:
                        page.reverseSteps++;
                        page.lastKey = qsTr("Up");
                        break;
                    case Qt.Key_Down:
                        page.forwardSteps++;
                        page.lastKey = qsTr("Down");
                        break;
                    case Qt.Key_Left:
                        page.lastKey = qsTr("Left");
                        break;
                    case Qt.Key_Right:
                        page.lastKey = qsTr("Right");
                        break;
                    case Qt.Key_Enter:
                    case Qt.Key_Return:
                        page.lastKey = qsTr("Enter");
                        break;
                    default:
                        return;
                    }
                    event.accepted = true;
                }

                Label {
                    anchors.centerIn: parent
                    visible: page.contacts === 0
                    color: pad.activeFocus ? Theme.highlightColor : Theme.secondaryColor
                    text: !pad.activeFocus ? qsTr("Tap to focus") : page.lastKey || qsTr("Listening")
                    font.pixelSize: Theme.fontSizeLarge
                }
                MultiPointTouchArea {
                    objectName: "inputTouchArea"
                    anchors.fill: parent
                    maximumTouchPoints: 2
                    touchPoints: [
                        TouchPoint {
                            id: first
                        },
                        TouchPoint {
                            id: second
                        }
                    ]
                    onPressed: pad.forceActiveFocus()
                    onGestureStarted: gesture => gesture.grab()
                }
                Contact {
                    point: first
                    number: "1"
                }
                Contact {
                    point: second
                    number: "2"
                }
                FocusFrame {}
            }
            DetailItem {
                label: qsTr("First contact")
                value: page.coordinates(first)
            }
            DetailItem {
                label: qsTr("Second contact")
                value: page.coordinates(second)
            }
            DetailItem {
                label: qsTr("Peak contacts")
                value: page.peakContacts.toString()
            }
            DetailItem {
                label: qsTr("Up and down")
                value: qsTr("Up %1   Down %2").arg(page.reverseSteps).arg(page.forwardSteps)
            }
            DetailItem {
                label: qsTr("Last control")
                value: page.lastKey || qsTr("None")
            }
            Button {
                objectName: "resetInput"
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(parent.width - 2 * Theme.horizontalPageMargin, Theme.itemSizeLarge * 3)
                text: qsTr("Reset readings")
                onClicked: {
                    page.reset();
                    pad.forceActiveFocus();
                }
            }
        }

        VerticalScrollDecorator {}
    }
}
