import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

// Quick Settings slider: Silica's slider, as Settings shows brightness and
// volume, between its glyph and its value. A tick at either end.
Item {
    id: root

    property string iconName: "brightness"
    property real value: 50          // 0..100
    property real from: 0
    property real to: 100
    property string a11yName: ""
    property real glyphSize: Silica.Theme.iconSizeSmall
    // From the row's ends to the glyph's and the value's centres.
    property real glyphCentre: Silica.Theme.paddingLarge + glyphSize / 2
    property real valueSize: Silica.Theme.fontSizeSmall

    signal moved(real value)

    implicitHeight: Silica.Theme.itemSizeExtraSmall

    GlyphIcon {
        x: root.glyphCentre - width / 2
        anchors.verticalCenter: parent.verticalCenter
        name: root.iconName
        size: root.glyphSize
        color: slider.highlighted ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
    }

    Silica.Slider {
        id: slider

        objectName: "sliderTrack"
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width
        // The whole row, and at least the 7 mm minimum.
        height: Math.max(parent.height, Constants.touchTargetMinimum)
        leftMargin: root.glyphCentre * 2
        rightMargin: root.glyphCentre * 2
        minimumValue: root.from
        maximumValue: root.to
        // Whole values: the stores take an int.
        stepSize: 1
        Accessible.name: root.a11yName
        onValueChanged: {
            if (!down)
                return;
            if (value === minimumValue || value === maximumValue)
                MHaptics.tick();
            root.moved(value);
        }

        Binding on value {
            value: root.value
            when: !slider.down
            restoreMode: Binding.RestoreNone
        }
    }

    Text {
        objectName: "sliderValue"
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        width: root.glyphCentre * 2
        horizontalAlignment: Text.AlignHCenter
        text: Math.round(slider.sliderValue)
        color: slider.highlighted ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
        font.family: Silica.Theme.fontFamily
        font.pixelSize: root.valueSize
        font.features: ({
                "tnum": 1
            })
    }
}
