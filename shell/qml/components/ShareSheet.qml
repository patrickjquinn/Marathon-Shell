pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica

// The share sheet (ShareService): what is shared, and the apps that take it.
// A tap on one hands it over; a tap outside, a swipe down or back cancels.
// Bluetooth turns the sheet into a picker of the paired devices that take
// files; "Pair a device" opens Settings and keeps the share for when
// pairing succeeds.
Item {
    id: shareSheet

    property var request: null
    property bool shown: false
    property real dragOffset: 0
    property bool pickingDevice: false
    // The share waits in Settings for a device to pair.
    property bool pairing: false
    readonly property var targets: request ? request.targets || [] : []
    readonly property var devices: (BluetoothManagerCpp.pairedDevices || []).filter(d => d.objectPush)

    signal chosen(string targetId)
    signal dismissed
    signal pairRequested

    function open(next) {
        request = next;
        dragOffset = 0;
        pickingDevice = false;
        pairing = false;
        shown = true;
    }

    // Android's targets, when deckardd has answered.
    function addTargets(more) {
        if (request)
            request = Object.assign({}, request, {
                "targets": targets.concat(more)
            });
    }

    function close(cancelled) {
        if (!shown)
            return;
        shown = false;
        if (cancelled)
            pairing = false;
        dragOffset = 0;
        if (cancelled)
            dismissed();
    }

    anchors.fill: parent
    z: 2900
    visible: shown || panel.y < height

    Connections {
        function onPairingSucceeded() {
            if (!shareSheet.pairing)
                return;
            shareSheet.pairing = false;
            shareSheet.dragOffset = 0;
            shareSheet.shown = true;
        }

        target: shareSheet.pairing ? BluetoothManagerCpp : null
    }

    Rectangle {
        objectName: "shareScrim"
        anchors.fill: parent
        color: "black"
        opacity: shareSheet.shown ? 0.5 : 0

        Behavior on opacity {
            NumberAnimation {
                duration: shareSheet.shown ? MMotion.durationFor("sheet") : MMotion.exitDurationFor("sheet")
                easing.type: Easing.OutCubic
            }
        }

        MouseArea {
            anchors.fill: parent
            enabled: shareSheet.shown
            onClicked: shareSheet.close(true)
        }
    }

    Item {
        id: panel

        objectName: "sharePanel"
        width: parent.width
        height: content.implicitHeight + Constants.safeAreaBottom + Silica.Theme.paddingLarge
        y: (shareSheet.shown ? parent.height - height : parent.height) + shareSheet.dragOffset
        clip: true

        // The ambience, edge to edge, as behind a Keel app's pages.
        KeelAmbienceBackground {
            width: shareSheet.width
            height: shareSheet.height
            y: -panel.y
            wallpaper: AmbienceService.wallpaperUrl
            light: AmbienceService.light
            brightest: AmbienceService.brightest
            darkest: AmbienceService.darkest
        }

        // Lit along its top edge in the highlight, as Sailfish's sheets were.
        MGlowLine {
            width: parent.width
        }

        Behavior on y {
            enabled: !dragArea.pressed

            NumberAnimation {
                duration: shareSheet.shown ? MMotion.durationFor("sheet") : MMotion.exitDurationFor("sheet")
                easing.type: MMotion.easingFor("sheet")
                easing.bezierCurve: MMotion.easingCurveFor("sheet")
            }
        }

        MouseArea {
            id: dragArea

            property real startY: 0

            anchors.fill: parent
            onPressed: mouse => startY = mapToItem(shareSheet, mouse.x, mouse.y).y
            onPositionChanged: mouse => shareSheet.dragOffset = Math.max(0, mapToItem(shareSheet, mouse.x, mouse.y).y - startY)
            onReleased: {
                if (shareSheet.dragOffset > Silica.Theme.startDragDistance * 2)
                    shareSheet.close(true);
                else
                    shareSheet.dragOffset = 0;
            }
        }

        Column {
            id: content

            x: Silica.Theme.horizontalPageMargin
            y: Silica.Theme.paddingLarge
            width: parent.width - 2 * Silica.Theme.horizontalPageMargin
            spacing: Silica.Theme.paddingLarge

            Silica.Label {
                width: parent.width
                text: shareSheet.pickingDevice ? qsTr("Send with Bluetooth") : shareSheet.request && shareSheet.request.title ? shareSheet.request.title : qsTr("Share")
                color: Silica.Theme.highlightColor
                font.pixelSize: Silica.Theme.fontSizeExtraLarge
                wrapMode: Text.Wrap
                maximumLineCount: 2
                elide: Text.ElideRight
            }

            Row {
                width: parent.width
                spacing: Silica.Theme.paddingMedium
                visible: (shareSheet.request && !!shareSheet.request.image) || previewText.text !== ""

                Image {
                    id: preview

                    objectName: "sharePreviewImage"
                    width: visible ? Silica.Theme.itemSizeLarge : 0
                    height: width
                    fillMode: Image.PreserveAspectCrop
                    sourceSize.width: Silica.Theme.itemSizeLarge
                    sourceSize.height: Silica.Theme.itemSizeLarge
                    source: shareSheet.request && shareSheet.request.image ? shareSheet.request.image : ""
                    visible: shareSheet.request ? !!shareSheet.request.image : false
                    asynchronous: true
                }

                Silica.Label {
                    id: previewText

                    objectName: "sharePreviewText"
                    width: parent.width - (preview.visible ? preview.width + parent.spacing : 0)
                    anchors.verticalCenter: parent.verticalCenter
                    text: {
                        if (!shareSheet.request)
                            return "";
                        if (shareSheet.request.text)
                            return shareSheet.request.text;
                        const count = shareSheet.request.count || 0;
                        return count > 1 ? qsTr("%n items", "", count) : "";
                    }
                    color: Silica.Theme.secondaryColor
                    font.pixelSize: Silica.Theme.fontSizeSmall
                    wrapMode: Text.Wrap
                    maximumLineCount: 3
                    elide: Text.ElideRight
                }
            }

            Silica.Label {
                objectName: "shareNoTargets"
                width: parent.width
                visible: !shareSheet.pickingDevice && shareSheet.targets.length === 0
                text: qsTr("No app can take this")
                color: Silica.Theme.secondaryColor
                horizontalAlignment: Text.AlignHCenter
            }

            Grid {
                id: grid

                readonly property real cellWidth: Math.floor(width / columns)

                width: parent.width
                columns: 4
                visible: !shareSheet.pickingDevice

                Repeater {
                    model: shareSheet.targets

                    delegate: Silica.BackgroundItem {
                        id: target

                        required property var modelData

                        objectName: "shareTarget-" + target.modelData.id
                        width: grid.cellWidth
                        height: targetColumn.implicitHeight + 2 * Silica.Theme.paddingMedium
                        Accessible.name: target.modelData.action ? target.modelData.action : target.modelData.name
                        onClicked: {
                            if (target.modelData.id === "bluetooth") {
                                shareSheet.pickingDevice = true;
                                return;
                            }
                            shareSheet.close(false);
                            shareSheet.chosen(target.modelData.id);
                        }

                        Column {
                            id: targetColumn

                            anchors.centerIn: parent
                            width: parent.width - Silica.Theme.paddingSmall * 2
                            spacing: Silica.Theme.paddingSmall

                            Item {
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: Silica.Theme.iconSizeLauncher
                                height: width

                                MAppIcon {
                                    anchors.fill: parent
                                    size: parent.width
                                    source: target.modelData.icon || ""
                                    visible: !target.modelData.glyph && !picture.visible
                                }

                                // An Android app's icon comes as a data: URI.
                                Image {
                                    id: picture

                                    objectName: "shareTargetPicture"
                                    anchors.fill: parent
                                    visible: (target.modelData.icon || "").indexOf("data:") === 0
                                    source: visible ? target.modelData.icon : ""
                                    sourceSize.width: width
                                    sourceSize.height: height
                                }

                                Rectangle {
                                    anchors.fill: parent
                                    radius: width / 4
                                    color: Silica.Theme.rgba(Silica.Theme.primaryColor, 0.1)
                                    visible: !!target.modelData.glyph

                                    GlyphIcon {
                                        anchors.centerIn: parent
                                        name: target.modelData.glyph || ""
                                        size: Silica.Theme.iconSizeMedium
                                        color: Silica.Theme.primaryColor
                                    }
                                }
                            }

                            Silica.Label {
                                width: parent.width
                                text: target.modelData.action || target.modelData.name
                                color: target.highlighted ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
                                font.pixelSize: Silica.Theme.fontSizeExtraSmall
                                horizontalAlignment: Text.AlignHCenter
                                wrapMode: Text.Wrap
                                maximumLineCount: 2
                                elide: Text.ElideRight
                            }
                        }
                    }
                }
            }

            Column {
                objectName: "shareDevices"
                width: parent.width
                visible: shareSheet.pickingDevice

                DeviceRow {
                    objectName: "shareBluetoothOn"
                    glyph: "bluetooth"
                    label: qsTr("Turn on Bluetooth")
                    lit: true
                    visible: !BluetoothManagerCpp.enabled
                    onClicked: BluetoothManagerCpp.enabled = true
                }

                Repeater {
                    model: BluetoothManagerCpp.enabled ? shareSheet.devices : []

                    delegate: DeviceRow {
                        required property var modelData

                        objectName: "shareDevice-" + modelData.address
                        glyph: modelData.icon || "bluetooth"
                        label: modelData.alias || modelData.name || modelData.address
                        detail: modelData.connected ? qsTr("Connected") : ""
                        onClicked: {
                            shareSheet.close(false);
                            shareSheet.chosen("bluetooth:" + modelData.address);
                        }
                    }
                }

                DeviceRow {
                    objectName: "sharePairDevice"
                    glyph: "plus"
                    label: qsTr("Pair a device")
                    lit: true
                    visible: BluetoothManagerCpp.enabled
                    onClicked: {
                        shareSheet.pairing = true;
                        shareSheet.close(false);
                        shareSheet.pairRequested();
                    }
                }
            }
        }
    }

    // A device as a BB10 row: its glyph in a disc, its name and state beside.
    component DeviceRow: Silica.BackgroundItem {
        id: row

        property string glyph
        property string label
        property string detail
        property bool lit: false

        width: parent ? parent.width : 0
        height: Silica.Theme.itemSizeMedium
        Accessible.name: label

        Rectangle {
            id: disc

            anchors.verticalCenter: parent.verticalCenter
            width: Silica.Theme.iconSizeMedium + Silica.Theme.paddingMedium
            height: width
            radius: width / 2
            color: MColors.controlFill

            GlyphIcon {
                anchors.centerIn: parent
                name: row.glyph
                size: Silica.Theme.iconSizeSmallPlus
                color: row.lit ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
            }
        }

        Column {
            anchors.left: disc.right
            anchors.leftMargin: Silica.Theme.paddingLarge
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter

            Silica.Label {
                width: parent.width
                text: row.label
                color: row.lit || row.highlighted ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
                truncationMode: Silica.TruncationMode.Fade
            }

            Silica.Label {
                width: parent.width
                text: row.detail
                visible: text !== ""
                color: Silica.Theme.secondaryColor
                font.pixelSize: Silica.Theme.fontSizeExtraSmall
            }
        }
    }
}
