import QtQuick
import MarathonOS.Shell
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

// Quick Settings slider: a card row as the cards around it, its glyph where
// their discs sit, Silica's slider from where their text starts, and the
// value at the right, a large padding in. A tick at either end. A slider
// with a switch of its own (brightness: Auto) puts its glyph on the
// switches' disc, lit when on and a ring when off; a tap on it switches, holding it opens its page.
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
    property bool checkable: false
    property bool on: false
    property string switchName: ""
    property real discSize: Silica.Theme.itemSizeExtraSmall * 0.75

    signal moved(real value)
    signal toggled
    signal opened

    implicitHeight: Silica.Theme.itemSizeExtraSmall

    Rectangle {
        objectName: "sliderCard"
        anchors.fill: parent
        radius: Silica.Theme.paddingMedium
        color: MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border
    }

    Rectangle {
        id: disc

        objectName: "sliderDisc"
        visible: root.checkable
        x: root.glyphCentre - width / 2
        anchors.verticalCenter: parent.verticalCenter
        width: root.discSize
        height: width
        radius: width / 2
        color: root.on ? MColors.accentFill : Silica.Theme.rgba(MColors.accentFill, 0)
        border.width: Math.max(1, Math.round(Silica.Theme.paddingSmall / 4))
        border.color: root.on ? MColors.accentFill : MColors.eink ? MColors.border : Silica.Theme.secondaryColor
        scale: switchMouse.pressed ? 0.94 : 1

        Behavior on scale {
            NumberAnimation {
                duration: MMotion.durationFor("microPress")
                easing.type: MMotion.easingFor("microPress")
            }
        }
        Behavior on color {
            ColorAnimation {
                duration: MMotion.durationFor("tap")
            }
        }
        Behavior on border.color {
            ColorAnimation {
                duration: MMotion.durationFor("tap")
            }
        }
    }
    GlyphIcon {
        x: root.glyphCentre - width / 2
        anchors.verticalCenter: parent.verticalCenter
        name: root.iconName
        size: root.glyphSize
        color: root.checkable && root.on ? "white" : slider.highlighted ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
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
        // Any change but the binding's is the user's: a drag, a key, an
        // accessibility action.
        onValueChanged: {
            if (value === root.value)
                return;
            if (down && (value === minimumValue || value === maximumValue))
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

    // The disc's column, out to the touch minimum, over the line's start.
    MouseArea {
        id: switchMouse

        objectName: "sliderSwitch"
        visible: root.checkable
        anchors.verticalCenter: parent.verticalCenter
        width: Math.max(root.trackStart, Constants.touchTargetMinimum)
        height: Math.max(parent.height, Constants.touchTargetMinimum)
        Accessible.role: Accessible.CheckBox
        Accessible.name: root.switchName
        Accessible.checked: root.on
        Accessible.onToggleAction: root.toggled()
        Accessible.onPressAction: root.toggled()
        onClicked: {
            MHaptics.light();
            root.toggled();
        }
        onPressAndHold: root.opened()
    }
}
