import QtQuick
import Marathon.Cascades

Item {
    id: root

    property var control
    property real availableWidth

    function shown() {
        const c = control;
        const pick = (now, usual) => String(now) !== "" ? now : usual;
        if (!enabled)
            return c.checked ? pick(c.imageSourceDisabledChecked, c.imageSourceChecked) : pick(c.imageSourceDisabledUnchecked, c.imageSourceDefault);
        if (tap.pressed)
            return c.checked ? pick(c.imageSourcePressedChecked, c.imageSourceChecked) : pick(c.imageSourcePressedUnchecked, c.imageSourceDefault);
        return c.checked ? c.imageSourceChecked : c.imageSourceDefault;
    }

    implicitWidth: Math.max(1, picture.implicitWidth)
    implicitHeight: Math.max(1, picture.implicitHeight)
    activeFocusOnTab: true
    Accessible.role: Accessible.CheckBox
    Accessible.name: control.accessibility.name
    Accessible.checkable: true
    Accessible.checked: control.checked
    Accessible.onToggleAction: control.activate()

    Picture {
        id: picture

        anchors.fill: parent
        source: root.shown()
    }

    FocusRing {}

    TapHandler {
        id: tap

        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: root.control.activate()
    }
}
