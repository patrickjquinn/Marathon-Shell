import QtQuick
import Marathon.Cascades

Flickable {
    id: root

    property var control
    property bool horizontal: false
    property bool vertical: true
    property bool indicator: true
    // Moves past its start even when all of it fits.
    property bool pullable: false
    readonly property real mostX: Math.max(0, contentWidth - width)
    readonly property real mostY: Math.max(0, contentHeight - height)

    function scrollTo(x: real, y: real, animated: bool) {
        cancelFlick();
        glide.stop();
        const toX = Math.max(0, Math.min(mostX, x));
        const toY = Math.max(0, Math.min(mostY, y));
        if (!animated) {
            contentX = toX;
            contentY = toY;
            return;
        }
        glideX.to = toX;
        glideY.to = toY;
        glide.start();
    }

    // E-paper cannot follow a finger: a swipe turns a page instead.
    function page(by) {
        if (vertical)
            contentY = Math.max(0, Math.min(mostY, contentY + by * height * 0.9));
        else
            contentX = Math.max(0, Math.min(mostX, contentX + by * width * 0.9));
    }

    interactive: !Style.pagedScrolling && (pullable || (vertical && contentHeight > height) || (horizontal && contentWidth > width))
    flickableDirection: horizontal && vertical ? Flickable.HorizontalAndVerticalFlick : horizontal ? Flickable.HorizontalFlick : Flickable.VerticalFlick
    boundsBehavior: Flickable.DragAndOvershootBounds
    clip: true
    onMovementStarted: glide.stop()

    ParallelAnimation {
        id: glide

        NumberAnimation {
            id: glideX

            target: root
            property: "contentX"
            duration: 300
            easing.type: Easing.OutCubic
        }

        NumberAnimation {
            id: glideY

            target: root
            property: "contentY"
            duration: 300
            easing.type: Easing.OutCubic
        }
    }

    DragHandler {
        property real travel

        enabled: Style.pagedScrolling
        target: null
        onActiveTranslationChanged: travel = root.vertical ? activeTranslation.y : activeTranslation.x
        onActiveChanged: {
            if (!active && Math.abs(travel) > 5 * Style.du)
                root.page(travel < 0 ? 1 : -1);
        }
    }

    Rectangle {
        parent: root
        visible: root.indicator && root.vertical && root.mostY > 0
        width: 0.5 * Style.du
        radius: width / 2
        height: Math.max(6 * Style.du, root.height * root.height / Math.max(1, root.contentHeight))
        anchors.right: parent.right
        anchors.rightMargin: 0.3 * Style.du
        y: Math.max(0, Math.min(1, root.contentY / Math.max(1, root.mostY))) * (root.height - height)
        color: Style.secondaryText
        opacity: root.moving || glide.running || Style.pagedScrolling ? 0.7 : 0
        z: 2

        Behavior on opacity {
            NumberAnimation {
                duration: Style.ms(300)
            }
        }
    }
}
