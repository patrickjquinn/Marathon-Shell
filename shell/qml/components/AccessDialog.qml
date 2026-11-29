pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

// A portal's yes-or-no question for an app (AccessPortal): a Flatpak asking
// for the camera or location. Laid out as PermissionDialog: Deny and Allow in
// the header corners, the app, what it asks, then any choices that come with
// the question. Back is Deny; home leaves it unanswered. Held while locked.
Item {
    id: accessDialog

    property var request: null
    property var choiceValues: ({})
    readonly property bool asking: request !== null
    readonly property bool shown: asking && !SessionStore.isLocked
    readonly property var appData: asking && request.appId && AppModel.findById ? AppModel.findById(request.appId) : null
    readonly property string appName: appData && appData.name ? appData.name : (asking && request.appName ? request.appName : (asking ? request.appId : ""))
    readonly property string appIcon: appData && appData.icon ? appData.icon : (asking ? request.appIcon || "" : "")

    signal answered(bool granted, var choices)
    signal dismissed

    function open(next) {
        const values = {};
        for (const choice of next.choices || [])
            values[choice.id] = choice.value;
        choiceValues = values;
        request = next;
    }

    function close() {
        request = null;
    }

    function answer(granted) {
        const values = choiceValues;
        close();
        answered(granted, values);
    }

    function dismiss() {
        close();
        dismissed();
    }

    // The portals' symbolic icon names, in Phosphor.
    function glyph(icon) {
        const m = {
            "camera-web-symbolic": "camera",
            "camera-photo-symbolic": "camera",
            "find-location-symbolic": "map-pin",
            "audio-input-microphone-symbolic": "microphone",
            "applets-screenshooter-symbolic": "selection",
            "preferences-desktop-wallpaper-symbolic": "image",
            "media-removable-symbolic": "usb"
        };
        return m[icon] || "shield";
    }

    anchors.fill: parent
    visible: opacity > 0
    opacity: shown ? 1 : 0

    KeelAmbienceBackground {
        width: accessDialog.width
        height: accessDialog.height
        wallpaper: AmbienceService.wallpaperUrl
        light: AmbienceService.light
        brightest: AmbienceService.brightest
        darkest: AmbienceService.darkest
    }

    // Swallow touches meant for whatever is underneath.
    MouseArea {
        anchors.fill: parent
        enabled: accessDialog.shown
    }

    Item {
        id: header

        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.topMargin: Constants.statusBarHeight
        height: Silica.Theme.itemSizeLarge

        Silica.BackgroundItem {
            objectName: "accessDenyButton"
            Accessible.role: Accessible.Button
            Accessible.name: denyLabel.text
            Accessible.onPressAction: accessDialog.answer(false)
            anchors.left: parent.left
            width: parent.width / 2
            height: parent.height
            enabled: accessDialog.shown
            onClicked: accessDialog.answer(false)

            Silica.Label {
                id: denyLabel

                anchors.left: parent.left
                anchors.leftMargin: Silica.Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                text: accessDialog.asking && accessDialog.request.denyLabel ? accessDialog.request.denyLabel : qsTr("Deny")
                font.pixelSize: Silica.Theme.fontSizeLarge
                color: parent.highlighted ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
            }
        }

        Silica.BackgroundItem {
            objectName: "accessAllowButton"
            Accessible.role: Accessible.Button
            Accessible.name: allowLabel.text
            Accessible.onPressAction: accessDialog.answer(true)
            anchors.right: parent.right
            width: parent.width / 2
            height: parent.height
            enabled: accessDialog.shown
            onClicked: accessDialog.answer(true)

            Silica.Label {
                id: allowLabel

                anchors.right: parent.right
                anchors.rightMargin: Silica.Theme.horizontalPageMargin
                anchors.verticalCenter: parent.verticalCenter
                text: accessDialog.asking && accessDialog.request.grantLabel ? accessDialog.request.grantLabel : qsTr("Allow")
                font.pixelSize: Silica.Theme.fontSizeLarge
                color: Silica.Theme.highlightColor
            }
        }
    }

    Silica.SilicaFlickable {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: header.bottom
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Constants.navBarHeight
        clip: true
        contentHeight: content.y + content.height + Silica.Theme.paddingLarge

        Column {
            id: content

            y: Silica.Theme.paddingLarge
            width: parent.width
            spacing: Silica.Theme.paddingMedium

            MAppIcon {
                anchors.horizontalCenter: parent.horizontalCenter
                source: accessDialog.appIcon
                size: Silica.Theme.iconSizeLauncher
                width: size
                height: size
            }

            Silica.Label {
                x: Silica.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                horizontalAlignment: Text.AlignHCenter
                text: accessDialog.appName
                color: Silica.Theme.highlightColor
                font.pixelSize: Silica.Theme.fontSizeLarge
                truncationMode: Silica.TruncationMode.Fade
            }

            Silica.Label {
                objectName: "accessTitle"
                x: Silica.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                lineHeight: 1.1
                text: accessDialog.asking ? accessDialog.request.title : ""
                color: Silica.Theme.secondaryHighlightColor
                font.pixelSize: Silica.Theme.fontSizeSmall
            }

            Item {
                width: parent.width
                height: Math.max(Silica.Theme.itemSizeMedium, subtitle.height + Silica.Theme.paddingMedium * 2)
                visible: subtitle.text.length > 0

                GlyphIcon {
                    id: questionIcon

                    x: Silica.Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    name: accessDialog.glyph(accessDialog.asking ? accessDialog.request.icon : "")
                    size: Silica.Theme.iconSizeSmall
                    color: Silica.Theme.primaryColor
                }

                Silica.Label {
                    id: subtitle

                    objectName: "accessSubtitle"
                    anchors.left: questionIcon.right
                    anchors.leftMargin: Silica.Theme.paddingLarge
                    anchors.right: parent.right
                    anchors.rightMargin: Silica.Theme.horizontalPageMargin
                    anchors.verticalCenter: parent.verticalCenter
                    wrapMode: Text.Wrap
                    text: accessDialog.asking ? accessDialog.request.subtitle : ""
                }
            }

            Repeater {
                model: accessDialog.asking ? accessDialog.request.choices || [] : []

                delegate: Item {
                    id: choice

                    required property var modelData
                    readonly property bool boolean: modelData.options.length === 0

                    width: parent.width
                    height: boolean ? choiceSwitch.height : choiceFlow.height

                    Silica.TextSwitch {
                        id: choiceSwitch

                        objectName: "accessChoice-" + choice.modelData.id
                        visible: choice.boolean
                        text: choice.modelData.label
                        automaticCheck: false
                        checked: accessDialog.choiceValues[choice.modelData.id] === "true"
                        onClicked: accessDialog.choiceValues = Object.assign({}, accessDialog.choiceValues, {
                            [choice.modelData.id]: checked ? "false" : "true"
                        })
                    }

                    Flow {
                        id: choiceFlow

                        x: Silica.Theme.horizontalPageMargin
                        width: parent.width - 2 * x
                        visible: !choice.boolean
                        spacing: Silica.Theme.paddingSmall

                        Silica.Label {
                            height: Silica.Theme.itemSizeExtraSmall
                            verticalAlignment: Text.AlignVCenter
                            text: choice.modelData.label
                            color: Silica.Theme.secondaryHighlightColor
                            font.pixelSize: Silica.Theme.fontSizeSmall
                        }

                        Repeater {
                            model: choice.modelData.options

                            delegate: Silica.FilterChip {
                                required property var modelData

                                objectName: "accessChoice-" + choice.modelData.id + "-" + modelData.id
                                text: modelData.label
                                automaticCheck: false
                                checked: accessDialog.choiceValues[choice.modelData.id] === modelData.id
                                onClicked: accessDialog.choiceValues = Object.assign({}, accessDialog.choiceValues, {
                                    [choice.modelData.id]: modelData.id
                                })
                            }
                        }
                    }
                }
            }

            Silica.Label {
                objectName: "accessBody"
                x: Silica.Theme.horizontalPageMargin
                width: parent.width - 2 * x
                topPadding: Silica.Theme.paddingLarge
                wrapMode: Text.Wrap
                visible: text.length > 0
                text: accessDialog.asking ? accessDialog.request.body : ""
                color: Silica.Theme.secondaryColor
                font.pixelSize: Silica.Theme.fontSizeExtraSmall
            }
        }

        Silica.VerticalScrollDecorator {}
    }

    Behavior on opacity {
        NumberAnimation {
            duration: MMotion.ms(MMotion.quick)
            easing.type: Easing.OutCubic
        }
    }
}
