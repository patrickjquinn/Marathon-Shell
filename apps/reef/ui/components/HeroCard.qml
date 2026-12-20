// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

// One featured app as the home page's banner, in the app's own colour:
// the colour its icon mostly is (Reef.iconColor), deepened, with rings of
// it rising from a point below the banner that the app's name picks. The
// icon, name, summary and price are on the left, and the app's first
// screenshot on the right: a tall one rises from the bottom edge, a wide
// one sits whole. An app without a screenshot gets its icon there, large;
// a grey icon gets a grey banner. Same roles as PackageDelegate
// (featuredModel).

pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Shipwright.Reef 1.0
import "Texts.js" as Texts

BackgroundItem {
    id: card

    required property string name
    required property string title
    required property string summary
    required property string iconPath
    required property string heroPath
    required property string licenceModel
    required property bool licensed
    required property string installState

    // The banner is always dark, whatever the ambience.
    readonly property string iconColor: Reef.iconColor(iconPath)
    readonly property bool tinted: iconColor.length > 0
    readonly property color tone: tinted ? iconColor : "black"
    readonly property real saturation: tinted ? Math.min(0.55, tone.hslSaturation) : 0
    readonly property real base: tinted ? 0.16 : 0.08
    readonly property real step: tinted ? 0.03 : 0.025
    // Where the rings' centre is along the bottom, from the app's name.
    readonly property real ringsX: {
        let hash = 0;
        for (let i = 0; i < name.length; i++)
            hash = (hash * 31 + name.charCodeAt(i)) % 1000;
        return 0.72 + hash / 1000 * 0.2;
    }

    function shade(level) {
        return Qt.hsla(tinted ? tone.hslHue : 0, saturation, base + level * step, 1);
    }

    clip: true

    Rectangle {
        anchors.fill: parent
        color: card.shade(0)
    }
    Repeater {
        model: 3
        Rectangle {
            required property int index
            // The largest first, so each smaller one lies on it.
            width: Math.round(card.height * (2.5 - 0.8 * index))
            height: width
            radius: width / 2
            x: Math.round(card.width * card.ringsX - width / 2)
            y: Math.round(card.height * 1.15 - height / 2)
            color: card.shade(index + 1)
        }
    }

    // The app: its first screenshot, whole across. A tall one rises from
    // the bottom edge, its foot cut off, like a phone held up; a wide one
    // fits inside the banner.
    Image {
        id: phone
        // The picture's height over its width, read once it has loaded:
        // bound to the image's own size instead, the size and the fitted
        // image fed each other (a binding loop on every layout).
        property real aspect: 2.2
        readonly property bool tall: aspect > 1.2
        x: card.width - width - Theme.horizontalPageMargin
        y: tall ? 2 * Theme.paddingLarge : Math.round((card.height - height) / 2)
        width: tall ? Math.round(card.width * 0.3) : Math.min(Math.round(card.width * 0.42), Math.round((card.height - 2 * Theme.paddingLarge) / aspect))
        height: Math.round(width * aspect)
        visible: status === Image.Ready
        source: Texts.imageUrl(card.heroPath)
        // Decoded at the banner's width at most; its height follows.
        sourceSize.width: Math.round(card.width * 0.42)
        fillMode: Image.PreserveAspectFit
        asynchronous: true
        smooth: true
        onStatusChanged: {
            if (status === Image.Ready && implicitWidth > 0)
                aspect = implicitHeight / implicitWidth;
        }
    }
    AppIcon {
        anchors.verticalCenter: parent.verticalCenter
        anchors.right: parent.right
        anchors.rightMargin: 2 * Theme.horizontalPageMargin
        visible: !phone.visible
        iconPath: card.iconPath
        title: card.title
        size: Math.round(card.height * 0.5)
    }

    Column {
        anchors.left: parent.left
        anchors.leftMargin: Theme.horizontalPageMargin
        anchors.right: phone.visible ? phone.left : parent.horizontalCenter
        anchors.rightMargin: Theme.paddingLarge
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.paddingSmall

        AppIcon {
            iconPath: card.iconPath
            title: card.title
            size: Theme.iconSizeLauncher
        }
        Label {
            width: parent.width
            topPadding: Theme.paddingSmall
            text: card.title
            color: Theme.lightPrimaryColor
            font.pixelSize: Theme.fontSizeExtraLarge
            font.family: Theme.fontFamilyHeading
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
        }
        Label {
            width: parent.width
            text: card.summary
            color: Theme.lightSecondaryColor
            font.pixelSize: Theme.fontSizeSmall
            wrapMode: Text.Wrap
            maximumLineCount: 2
            elide: Text.ElideRight
        }
        Label {
            width: parent.width
            topPadding: Theme.paddingSmall
            text: card.installState === "update_available" ? qsTr("Update ready") : card.installState === "installed" ? qsTr("Installed") : Texts.price(card.licenceModel, card.licensed)
            color: card.tinted ? Qt.hsla(card.tone.hslHue, Math.max(0.5, card.tone.hslSaturation), 0.78, 1) : Theme.lightSecondaryColor
            font.pixelSize: Theme.fontSizeSmall
            truncationMode: TruncationMode.Fade
        }
    }
}
