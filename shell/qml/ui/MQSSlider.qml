import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

// Quick Settings slider: a card row as the cards around it, its glyph where
// their discs sit, Silica's slider from where their text starts, and the
// value at the right, as far in as the cards' chevrons. A tick at either end.
Item {
    id: root

    property string iconName: "brightness"
    property real value: 50          // 0..100
    property real from: 0
    property real to: 100
    property string a11yName: ""
    property real glyphSize: Silica.Theme.iconSizeSmall
    // From the row's left to the glyph's centre, and to where the line starts.
    property real glyphCentre: Silica.Theme.paddingLarge + glyphSize / 2
    property real trackStart: glyphCentre * 2
    // From the row's right to the value's right.
    property real valueInset: Silica.Theme.paddingLarge
    property real valueSize: Silica.Theme.fontSizeSmall

    signal moved(real value)

    implicitHeight: Silica.Theme.itemSizeExtraSmall

    Rectangle {
        objectName: "sliderCard"
        anchors.fill: parent
        radius: Silica.Theme.paddingMedium
        color: MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border
    }

    GlyphIcon {
        x: root.glyphCentre - width / 2
        anchors.verticalCenter: parent.verticalCenter
        name: root.iconName
        size: root.glyphSize
        color: slider.highlighted ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
    }

    Silica.Slider {
        id: slider

        // Silica paints its line this far past each margin.
        readonly property real glass: Silica.Theme.paddingMedium

        objectName: "sliderTrack"
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width
        // The whole row, and at least the 7 mm minimum.
        height: Math.max(parent.height, Constants.touchTargetMinimum)
        leftMargin: root.trackStart + glass
        rightMargin: root.valueInset + valueMetrics.advanceWidth("100") + Silica.Theme.paddingMedium + glass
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
        anchors.rightMargin: root.valueInset
        anchors.verticalCenter: parent.verticalCenter
        horizontalAlignment: Text.AlignRight
        text: Math.round(slider.sliderValue)
        color: slider.highlighted ? Silica.Theme.highlightColor : Silica.Theme.secondaryColor
        font: valueMetrics.font
    }
    FontMetrics {
        id: valueMetrics

        font.family: Silica.Theme.fontFamily
        font.pixelSize: root.valueSize
        font.features: ({
                "tnum": 1
            })
    }
}
