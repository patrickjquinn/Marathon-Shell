import MarathonOS.Shell
import QtQuick
import Sailfish.Silica 1.0 as Silica

// A round button: a flat disc with a white digit or icon. Flat because it sits
// on a glass container or the ambience; "primary", the suggested one
// (play/pause, confirm), is filled with the accent.
Item {
    id: root

    property string iconName: ""
    property string text: ""
    // Small, under the text: the hardware key that types it in a PIN.
    property string subText: ""
    property int iconSize: 28
    property color iconColor: Silica.Theme.primaryColor
    property color textColor: Silica.Theme.primaryColor
    property bool disabled: false
    property string variant: "primary"
    property int buttonSize: 62
    property string a11yName: text.length > 0 ? text : iconName
    // Pressed from a hardware key.
    property bool held: false
    // Off where the press itself is the answer: a look of its own would be
    // one more e-paper update.
    property bool pressFeedback: true
    // activated() fires at touch-down instead of on release.
    property bool takesPress: false
    // Keeps its press when a drag on whatever holds it starts (a shade).
    property alias preventStealing: mouseArea.preventStealing
    property bool down: (pressFeedback && mouseArea.pressed) || held
    readonly property real scaleFactor: Constants.scaleFactor || 1
    readonly property real diameter: Math.round(buttonSize * scaleFactor)
    property real glyphSize: Math.min(Math.round(iconSize * scaleFactor), Math.floor(Math.min(width, height) * 0.45))
    // How far the touch area reaches past the circle; at least to the 7 mm minimum.
    property real hitMargin: Math.max(0, (Constants.touchTargetMinimum - diameter) / 2)
    readonly property bool hasText: text !== ""

    signal clicked
    signal pressed
    // The button's action: a click, a touch-down with takesPress, or an assistive press.
    signal activated

    Accessible.role: Accessible.Button
    Accessible.name: a11yName
    Accessible.onPressAction: {
        if (!disabled) {
            clicked();
            activated();
        }
    }
    implicitWidth: diameter
    implicitHeight: diameter
    opacity: disabled ? Silica.Theme.opacityLow : 1

    // Drawn on the disc, pressed with it.
    default property alias discData: disc.data

    Rectangle {
        id: disc

        anchors.centerIn: parent
        width: Math.min(root.width, root.height)
        height: width
        radius: width / 2
        scale: root.down ? 0.94 : 1
        color: root.variant === "primary" ? MColors.accentFill : root.down ? MColors.whiteOverlay16 : MColors.controlFill
        border.width: MColors.eink ? 1 : 0
        border.color: MColors.border

        Behavior on scale {
            NumberAnimation {
                duration: MMotion.ms(MMotion.quick)
                easing.type: Easing.OutCubic
            }
        }

        GlyphIcon {
            visible: !root.hasText
            anchors.centerIn: parent
            name: root.iconName
            size: root.glyphSize
            color: root.iconColor
        }

        Text {
            visible: root.hasText
            anchors.centerIn: parent
            anchors.verticalCenterOffset: root.subText !== "" ? -Math.round(parent.height * 0.1) : 0
            text: root.text
            color: root.textColor
            font.family: Silica.Theme.fontFamilyHeading
            font.pixelSize: Math.min(Silica.Theme.fontSizeExtraLarge, Math.floor(parent.width * 0.45))
            font.weight: Font.Light
        }

        Text {
            visible: root.hasText && root.subText !== ""
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.verticalCenter: parent.verticalCenter
            anchors.verticalCenterOffset: Math.round(parent.height * 0.25)
            text: root.subText
            color: Silica.Theme.secondaryColor
            font.family: Silica.Theme.fontFamily
            font.pixelSize: Math.min(Silica.Theme.fontSizeTiny, Math.floor(parent.width * 0.18))
            font.weight: Font.Light
        }
    }

    MouseArea {
        id: mouseArea

        anchors.fill: parent
        anchors.margins: -root.hitMargin
        enabled: !root.disabled
        onPressed: {
            MHaptics.lightImpact();
            root.pressed();
            if (root.takesPress)
                root.activated();
        }
        onClicked: {
            root.clicked();
            if (!root.takesPress)
                root.activated();
        }
    }
}
