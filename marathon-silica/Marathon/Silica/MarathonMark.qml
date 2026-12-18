import QtQuick
import QtQuick.Shapes

// The Marathon mark (docs/brand/BRAND_GUIDE.md): a teal disc carrying a black
// M, on the master's 96-unit grid (docs/brand/assets/svg/marathon-mark.svg;
// build.py --verify checks these paths). Below 21 px it takes the small cut.
// On a light surface, monochrome: one colour, the M cut out of the disc.
Item {
    id: root

    // The disc's diameter.
    property real size: 96
    property bool monochrome: false
    property color color: "#040404"
    // The boot splash's halo, for a mark standing in for it.
    property bool glow: false
    // The stacked wordmark below, caps size / 8 high, half a disc down.
    property bool showLabel: false
    property color labelColor: monochrome ? color : "#ffffff"
    // 0 to 1: the M's outline draws on (to 0.65), then the disc fills.
    property real reveal: 1

    readonly property real unit: size / 96
    readonly property string mPath: size < 21 ? "M24 66 24 30 36 30 48 49.8 60 30 72 30 72 66 60 66 60 40.8 48 63.12 36 40.8 36 66z" : "M30 63V33h6l12 18 12-18h6v30h-6V43L48 59 36 43v20z"
    readonly property real filled: Math.max(0, (reveal - 0.65) / 0.35)

    implicitWidth: showLabel ? Math.max(size, label.width) : size
    implicitHeight: showLabel ? label.y + label.height : size

    Shape {
        visible: root.glow
        x: (root.width - width) / 2
        y: -22 * root.unit
        width: 140 * root.unit
        height: width
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            strokeColor: "transparent"
            fillGradient: RadialGradient {
                centerX: 70 * root.unit
                centerY: 70 * root.unit
                centerRadius: 70 * root.unit
                focalX: centerX
                focalY: centerY
                GradientStop {
                    position: 44 / 70
                    color: Qt.rgba(0.11, 0.91, 0.71, 0.55)
                }
                GradientStop {
                    position: 57 / 70
                    color: Qt.rgba(0.11, 0.91, 0.71, 0.18)
                }
                GradientStop {
                    position: 1
                    color: "transparent"
                }
            }
            PathAngleArc {
                centerX: 70 * root.unit
                centerY: 70 * root.unit
                radiusX: 70 * root.unit
                radiusY: 70 * root.unit
                sweepAngle: 360
            }
        }
    }

    // Drawn at the size it shows, so it is sharp at any size.
    Shape {
        id: mark

        x: (root.width - width) / 2
        width: root.size
        height: root.size
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            scale: Qt.size(root.unit, root.unit)
            strokeColor: "transparent"
            fillColor: root.monochrome ? Qt.rgba(root.color.r, root.color.g, root.color.b, root.color.a * root.filled) : "transparent"
            fillRule: ShapePath.OddEvenFill
            fillGradient: root.monochrome ? null : teal

            PathAngleArc {
                centerX: 48
                centerY: 48
                radiusX: 48
                radiusY: 48
                sweepAngle: 360
            }
            PathSvg {
                path: root.monochrome ? root.mPath : ""
            }
        }
        ShapePath {
            scale: Qt.size(root.unit, root.unit)
            strokeColor: "transparent"
            fillColor: root.monochrome ? "transparent" : "#000000"

            PathSvg {
                path: root.monochrome || root.filled === 0 ? "" : root.mPath
            }
        }
    }

    LinearGradient {
        id: teal

        y2: root.size
        GradientStop {
            position: 0
            color: Qt.rgba(0.114, 0.914, 0.714, root.filled)
        }
        GradientStop {
            position: 1
            color: Qt.rgba(0, 0.749, 0.647, root.filled)
        }
    }

    // The draw-on: the M's outline in teal, then the disc fills behind it.
    Shape {
        visible: root.reveal < 1
        x: mark.x
        width: root.size
        height: root.size
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            // 207.3: the outline's length on the 96 grid; dashes count in stroke widths.
            readonly property real length: 207.3 / 2
            readonly property real drawn: Math.min(1, root.reveal / 0.65)

            scale: Qt.size(root.unit, root.unit)
            strokeColor: Qt.rgba(0.114, 0.914, 0.714, 1 - root.filled)
            strokeWidth: 2 * root.unit
            fillColor: "transparent"
            joinStyle: ShapePath.MiterJoin
            strokeStyle: ShapePath.DashLine
            dashPattern: [length * drawn, length]

            PathSvg {
                path: root.mPath
            }
        }
    }

    MarathonWordmark {
        id: label

        visible: root.showLabel
        x: (root.width - width) / 2
        y: root.size * 1.5
        capHeight: root.size / 8
        color: root.labelColor
    }
}
