import QtQuick

Item {
    property string name
    property real size
    property color color

    // A Phosphor glyph's advance is its em.
    implicitWidth: size
    implicitHeight: size
}
