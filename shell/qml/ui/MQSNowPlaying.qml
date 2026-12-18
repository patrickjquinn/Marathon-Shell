pragma ComponentBehavior: Bound

import MarathonOS.Shell
import QtQuick
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

// Quick Settings now playing, on a card as the rows around it: the artwork
// (else the playing app's icon, else a note), the track, and transport on
// discs, play lit while it plays. Rich, where the shade has the height: the
// app it plays in, Silica's slider through the track, and the transport in a
// row of its own. Compact: one row, the position a line along its foot.
Item {
    id: root

    property bool rich: false
    property string label: ""
    property string sublabel: ""
    // The playing app: its name, and its id for the icon.
    property string source: ""
    property string sourceId: ""
    property url artworkSource: ""
    property bool playing: false
    property bool canGoPrevious: false
    property bool canGoNext: false
    property bool canSeek: false
    // Seconds; no length, no progress (a live stream).
    property real position: 0
    property real length: 0
    property real discSize: Silica.Theme.itemSizeExtraSmall * 0.75
    property real glyphSize: Silica.Theme.iconSizeSmall
    property real labelSize: Silica.Theme.fontSizeExtraSmall
    property real sublabelSize: Silica.Theme.fontSizeTiny
    // A compact card's height: the rows around it.
    property real rowHeight: discSize + Silica.Theme.paddingMedium * 2

    readonly property real fraction: length > 0 ? Math.max(0, Math.min(1, position / length)) : 0
    readonly property string sourceIcon: sourceId !== "" ? (AppModel.findById(sourceId).icon || "") : ""
    // Play's disc: in a rich card's own row, as large as Silica's smallest item.
    readonly property real playSize: rich ? Math.max(discSize, Silica.Theme.itemSizeExtraSmall) : discSize
    // From one transport disc's centre to the next: hit areas meet, never overlap.
    readonly property real transportPitch: Math.max(Constants.touchTargetMinimum, (discSize + playSize) / 2 + (rich ? Silica.Theme.paddingLarge * 2 : Silica.Theme.paddingMedium))

    signal activated
    signal previousClicked
    signal playPauseClicked
    signal nextClicked
    signal seekRequested(real seconds)

    implicitHeight: rich ? richColumn.y + richColumn.height + Silica.Theme.paddingMedium : rowHeight

    function clock(seconds) {
        const total = Math.max(0, Math.floor(seconds));
        const h = Math.floor(total / 3600), m = Math.floor(total / 60) % 60, s = total % 60;
        return (h > 0 ? h + ":" + (m < 10 ? "0" : "") : "") + m + ":" + (s < 10 ? "0" : "") + s;
    }

    // A transport disc: flat, or lit while the track plays.
    component Transport: MCircularIconButton {
        id: transportButton

        required property string a11y
        // Solid: a thin pause reads as two empty boxes.
        property string glyph
        property bool lit: false

        width: root.discSize
        height: width
        glyphSize: root.glyphSize
        variant: lit ? "primary" : "secondary"
        a11yName: a11y
        hitMargin: Math.max(0, (Constants.touchTargetMinimum - width) / 2)
        // A control, not a drag on the shade.
        preventStealing: true

        MMediaGlyph {
            anchors.centerIn: parent
            name: transportButton.glyph
            size: transportButton.glyphSize
            color: transportButton.lit ? "white" : Silica.Theme.primaryColor
        }
    }

    Rectangle {
        objectName: "nowPlayingCard"
        anchors.fill: parent
        radius: Silica.Theme.paddingMedium
        color: MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border
    }
    MPressHighlight {
        anchors.fill: parent
        down: area.pressed && area.containsMouse
    }

    // A tap off the transport opens the app.
    MouseArea {
        id: area

        objectName: "nowBarArea"
        anchors.fill: parent
        onClicked: root.activated()
    }

    // Artwork, else the app's icon, else a note, on a flat square.
    Item {
        id: art

        x: Silica.Theme.paddingMedium
        y: root.rich ? Silica.Theme.paddingMedium : (root.rowHeight - height) / 2
        width: root.rich ? root.discSize * 2 : root.discSize
        height: width

        Rectangle {
            anchors.fill: parent
            radius: Silica.Theme.paddingSmall
            color: MColors.controlFill
            visible: artwork.status !== Image.Ready

            MAppIcon {
                id: appIcon

                anchors.centerIn: parent
                size: Math.round(parent.width * 0.75)
                source: root.sourceIcon
                visible: root.sourceIcon !== ""
            }
            GlyphIcon {
                anchors.centerIn: parent
                visible: !appIcon.visible
                name: "music-note"
                size: root.glyphSize
                color: Silica.Theme.primaryColor
            }
        }
        Image {
            id: artwork

            objectName: "nowBarArtwork"
            anchors.fill: parent
            source: root.artworkSource
            sourceSize: Qt.size(width, height)
            fillMode: Image.PreserveAspectCrop
            asynchronous: true
            visible: status === Image.Ready
        }
    }

    Column {
        id: textColumn

        x: art.x + art.width + Silica.Theme.paddingMedium
        y: root.rich ? art.y + (art.height - height) / 2 : (root.rowHeight - height) / 2
        // As far in as the sliders' values; compact, clear of the transport's hit areas.
        width: root.rich ? root.width - x - Silica.Theme.paddingLarge : transport.x - x - Math.max(Silica.Theme.paddingMedium, (Constants.touchTargetMinimum - root.discSize) / 2)

        Silica.Label {
            objectName: "nowPlayingTitle"
            width: parent.width
            text: root.label
            color: Silica.Theme.primaryColor
            font.pixelSize: root.labelSize
            truncationMode: Silica.TruncationMode.Fade
        }
        Silica.Label {
            objectName: "nowPlayingArtist"
            width: parent.width
            visible: text !== ""
            text: root.sublabel
            color: Silica.Theme.secondaryColor
            font.pixelSize: root.sublabelSize
            truncationMode: Silica.TruncationMode.Fade
        }
        // The app it plays in, and whether it is paused.
        Silica.Label {
            objectName: "nowPlayingSource"
            width: parent.width
            visible: root.rich && text !== ""
            //: Quick settings now playing: the app and "Paused", e.g. "Music · Paused"
            text: root.playing ? root.source : root.source !== "" ? qsTr("%1 · Paused").arg(root.source) : qsTr("Paused")
            color: root.playing ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
            font.pixelSize: root.sublabelSize
            truncationMode: Silica.TruncationMode.Fade
        }
    }

    // Rich: the position under the track, the transport under that.
    Column {
        id: richColumn

        visible: root.rich
        y: art.y + art.height
        width: parent.width

        Item {
            objectName: "nowPlayingScrubber"
            width: parent.width
            height: root.length > 0 ? scrubber.height : Silica.Theme.paddingMedium
            visible: root.rich

            // As a slider row: the elapsed time on the discs' centre line, the
            // line from the text's start, the time left as far in as a value.
            Silica.Label {
                id: elapsed

                x: Math.max(Silica.Theme.paddingMedium, Silica.Theme.paddingMedium + root.discSize / 2 - width / 2)
                anchors.verticalCenter: scrubber.verticalCenter
                width: timeMetrics.advanceWidth("-" + root.clock(root.length))
                horizontalAlignment: Text.AlignHCenter
                visible: root.length > 0
                text: root.clock(scrubber.down ? scrubber.value : root.position)
                color: Silica.Theme.secondaryColor
                font.pixelSize: root.sublabelSize
                font.features: ({
                        "tnum": 1
                    })
            }
            Silica.Slider {
                id: scrubber

                objectName: "positionSlider"
                visible: root.length > 0
                width: parent.width
                // Silica paints its line a paddingMedium past each margin.
                leftMargin: Math.max(Silica.Theme.paddingMedium * 2 + root.discSize, elapsed.x + elapsed.width + Silica.Theme.paddingMedium) + Silica.Theme.paddingMedium
                rightMargin: Silica.Theme.paddingLarge + elapsed.width + Silica.Theme.paddingMedium * 2
                minimumValue: 0
                maximumValue: Math.max(1, root.length)
                handleVisible: root.canSeek
                enabled: root.canSeek
                opacity: 1
                Accessible.name: qsTr("Position")
                onReleased: root.seekRequested(value)

                Binding on value {
                    value: root.position
                    when: !scrubber.down
                    restoreMode: Binding.RestoreNone
                }
            }
            Silica.Label {
                anchors.right: parent.right
                anchors.rightMargin: Silica.Theme.paddingLarge
                anchors.verticalCenter: scrubber.verticalCenter
                width: elapsed.width
                horizontalAlignment: Text.AlignRight
                visible: root.length > 0
                text: "-" + root.clock(root.length - (scrubber.down ? scrubber.value : root.position))
                color: Silica.Theme.secondaryColor
                font.pixelSize: root.sublabelSize
                font.features: ({
                        "tnum": 1
                    })
            }
            FontMetrics {
                id: timeMetrics

                font.family: Silica.Theme.fontFamily
                font.pixelSize: root.sublabelSize
            }
        }
        Item {
            width: parent.width
            height: Math.max(Constants.touchTargetMinimum, root.playSize)
        }
    }

    // Previous, play or pause, next: on the compact card's right, as far in
    // as the sliders' values, or centred in the rich card's own row.
    Row {
        id: transport

        x: root.rich ? (root.width - width) / 2 : root.width - width - Silica.Theme.paddingLarge
        y: root.rich ? richColumn.y + richColumn.height - Math.max(Constants.touchTargetMinimum, root.playSize) / 2 - height / 2 : (root.rowHeight - height) / 2
        spacing: root.transportPitch - (root.discSize + root.playSize) / 2

        Transport {
            objectName: "previousButton"
            anchors.verticalCenter: parent.verticalCenter
            visible: root.canGoPrevious
            glyph: "skip-back"
            a11y: qsTr("Previous")
            onClicked: root.previousClicked()
        }
        Transport {
            objectName: "playPauseButton"
            anchors.verticalCenter: parent.verticalCenter
            width: root.playSize
            glyphSize: Math.round(root.glyphSize * root.playSize / root.discSize)
            lit: root.playing
            glyph: root.playing ? "pause" : "play"
            a11y: root.playing ? qsTr("Pause") : qsTr("Play")
            onClicked: root.playPauseClicked()
        }
        Transport {
            objectName: "nextButton"
            anchors.verticalCenter: parent.verticalCenter
            visible: root.canGoNext
            glyph: "skip-forward"
            a11y: qsTr("Next")
            onClicked: root.nextClicked()
        }
    }

    // Compact: how far through, a line along the card's foot.
    Rectangle {
        objectName: "progressLine"
        visible: !root.rich && root.length > 0
        x: Silica.Theme.paddingMedium
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Silica.Theme.paddingSmall
        width: parent.width - Silica.Theme.paddingMedium * 2
        height: Math.max(2, Math.round(Silica.Theme.paddingSmall / 4))
        radius: height / 2
        color: MColors.whiteOverlay16

        Rectangle {
            width: parent.width * root.fraction
            height: parent.height
            radius: parent.radius
            color: root.playing ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
        }
    }
}
