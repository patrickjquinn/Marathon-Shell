pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Shapes

// Solid media transport glyphs (play, pause, skip-back, skip-forward), drawn
// where a thin outline would read as an empty box. In a square `size` box,
// on Phosphor's grid.
Item {
    id: root

    property string name: "play"
    property real size: 24
    property color color: "white"
    readonly property real u: size / 32
    // The triangles' corners, rounded by a stroke of the fill's colour.
    readonly property real round: Math.max(1, 2 * u)

    width: size
    height: size

    // Pause: two bars.
    Repeater {
        model: root.name === "pause" ? [8, 19] : []

        delegate: Rectangle {
            required property real modelData

            x: modelData * root.u
            y: 5 * root.u
            width: 5 * root.u
            height: 22 * root.u
            radius: root.round
            color: root.color
        }
    }

    // Skip: a bar at the end it skips to.
    Rectangle {
        visible: root.name === "skip-forward" || root.name === "skip-back"
        x: (root.name === "skip-forward" ? 23 : 6) * root.u
        y: 6 * root.u
        width: 3 * root.u
        height: 20 * root.u
        radius: width / 2
        color: root.color
    }

    Shape {
        anchors.fill: parent
        visible: root.name !== "pause"
        preferredRendererType: Shape.GeometryRenderer

        ShapePath {
            id: path

            readonly property bool play: root.name === "play"

            fillColor: root.color
            strokeColor: root.color
            strokeWidth: root.round
            joinStyle: ShapePath.RoundJoin
            // Play: 9..26 across, centred on its weight; skip: 7..21, before the bar.
            startX: (play ? 10 : 7) * root.u
            startY: (play ? 5.5 : 7) * root.u

            PathLine {
                x: (path.play ? 26.5 : 21) * root.u
                y: 16 * root.u
            }

            PathLine {
                x: (path.play ? 10 : 7) * root.u
                y: (path.play ? 26.5 : 25) * root.u
            }

            PathLine {
                x: (path.play ? 10 : 7) * root.u
                y: (path.play ? 5.5 : 7) * root.u
            }
        }

        // Skip-back is skip-forward mirrored.
        transform: Scale {
            origin.x: root.size / 2
            xScale: root.name === "skip-back" ? -1 : 1
        }
    }
}
