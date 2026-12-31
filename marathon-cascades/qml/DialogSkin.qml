import QtQuick
import Marathon.Cascades

// A system dialog: title, text, what is asked, and its buttons.
FocusScope {
    id: root

    property var control
    readonly property real du: Style.du
    readonly property bool asksText: control.inputField !== undefined
    readonly property bool asksLogin: control.usernameField !== undefined
    readonly property bool lists: control.items !== undefined
    readonly property bool progresses: control.progress !== undefined

    function confirm() {
        const button = control.confirmButton;
        if (button.enabled && button.label)
            control.press(button);
    }

    Component.onCompleted: {
        if (asksText)
            entry.forceActiveFocus();
        else if (asksLogin)
            user.forceActiveFocus();
        else
            buttons.forceActiveFocus();
    }

    Rectangle {
        anchors.fill: parent
        color: Style.scrim
    }

    MouseArea {
        anchors.fill: parent
    }

    Rectangle {
        id: panel

        width: Math.min(parent.width - 8 * root.du, 80 * root.du)
        height: Math.min(parent.height - 6 * root.du, head.height + body.contentHeight + buttons.height + 5 * root.du)
        anchors.centerIn: parent
        radius: root.du
        color: Style.raised
        border.width: Style.pagedScrolling ? 2 * Style.line : 0
        border.color: Style.text
        Accessible.role: Accessible.Dialog
        Accessible.name: root.control.title

        Column {
            id: head

            x: 3 * root.du
            y: 2.5 * root.du
            width: parent.width - 6 * root.du

            Text {
                width: parent.width
                text: root.control.title
                textFormat: Text.PlainText
                visible: text !== ""
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
                bottomPadding: root.du
                color: Style.accent
                font.family: Style.fontFamily
                font.pixelSize: 1.15 * Style.titleText
                font.weight: Style.fontWeight
            }
        }

        Flickable {
            id: body

            anchors.top: head.bottom
            anchors.bottom: buttons.top
            x: 3 * root.du
            width: parent.width - 6 * root.du
            contentHeight: contents.height
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Column {
                id: contents

                width: parent.width
                bottomPadding: 1.5 * root.du
                spacing: root.du

                Text {
                    width: parent.width
                    text: root.control.body
                    textFormat: Text.PlainText
                    visible: text !== ""
                    wrapMode: Text.Wrap
                    color: Style.text
                    font.family: Style.fontFamily
                    font.pixelSize: Style.bodyText
                    font.weight: Style.fontWeight
                }

                ActivityIndicatorSkin {
                    control: ({
                            "running": true,
                            "accessibility": {
                                "name": ""
                            }
                        })
                    visible: root.control.activityIndicatorVisible
                    anchors.horizontalCenter: parent.horizontalCenter
                }

                PromptField {
                    id: entry

                    width: parent.width
                    visible: root.asksText
                    field: root.asksText ? root.control.inputField : null
                    showable: root.control.includeShowPassword
                    onEdited: root.control.enter(text)
                    onAccepted: root.confirm()
                }

                PromptField {
                    id: user

                    width: parent.width
                    visible: root.asksLogin
                    field: root.asksLogin ? root.control.usernameField : null
                    onEdited: root.control.enter(text, password.text)
                    onAccepted: password.forceActiveFocus()
                }

                PromptField {
                    id: password

                    width: parent.width
                    visible: root.asksLogin
                    field: root.asksLogin ? root.control.passwordField : null
                    showable: root.control.includeShowPassword
                    onEdited: root.control.enter(user.text, text)
                    onAccepted: root.confirm()
                }

                Repeater {
                    model: root.lists ? root.control.items : null

                    Item {
                        id: row

                        required property var modelData
                        required property int index

                        width: contents.width
                        height: choice.visible ? choice.implicitHeight : modelData.kind === "header" ? 6 * root.du : Style.line

                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            visible: row.modelData.kind === "header"
                            text: row.modelData.text
                            color: Style.accent
                            font.family: Style.fontFamily
                            font.pixelSize: Style.smallText
                        }

                        Rectangle {
                            anchors.fill: parent
                            visible: row.modelData.kind === "separator"
                            color: Style.divider
                        }

                        OptionRow {
                            id: choice

                            width: parent.width
                            visible: row.modelData.kind === "item"
                            option: row.modelData
                            several: root.control.selectionMode === 2
                            onPicked: root.control.pick(row.index)
                        }
                    }
                }

                ProgressIndicatorSkin {
                    width: parent.width
                    visible: root.progresses
                    availableWidth: width
                    control: ({
                            "fromValue": 0,
                            "toValue": 100,
                            "value": root.progresses ? Math.max(0, root.control.progress) : 0,
                            "state": root.progresses && root.control.progress < 0 ? 1 : 0,
                            "accessibility": {
                                "name": ""
                            }
                        })
                }

                Text {
                    width: parent.width
                    visible: root.progresses && text !== ""
                    text: root.progresses ? root.control.statusMessage : ""
                    wrapMode: Text.Wrap
                    color: Style.secondaryText
                    font.family: Style.fontFamily
                    font.pixelSize: Style.smallText
                }

                CheckBoxSkin {
                    id: remember

                    visible: root.control.includeRememberMe
                    availableWidth: parent.width
                    width: parent.width
                    control: ({
                            "checked": root.control.rememberMeChecked,
                            "text": root.control.rememberMeText || qsTr("Remember me"),
                            "accessibility": {
                                "name": ""
                            },
                            "activate": () => root.control.rememberMeChecked = !root.control.rememberMeChecked
                        })
                }
            }
        }

        // Side by side while the words fit, else one under another.
        Flow {
            id: buttons

            readonly property var list: root.control.shownButtons
            readonly property bool stacked: list.length > 2

            anchors.bottom: parent.bottom
            anchors.bottomMargin: 2 * root.du
            x: 2.5 * root.du
            width: parent.width - 5 * root.du
            spacing: root.du
            focus: true
            Keys.onReturnPressed: root.confirm()

            Repeater {
                model: buttons.list

                BarButton {
                    required property var modelData

                    width: buttons.stacked ? buttons.width : (buttons.width - root.du * (buttons.list.length - 1)) / buttons.list.length
                    height: 9 * root.du
                    filled: modelData === root.control.confirmButton
                    action: ({
                            "title": modelData.label,
                            "enabled": modelData.enabled,
                            "trigger": () => root.control.press(modelData)
                        })
                }
            }
        }
    }
}
