import QtQuick
import Sailfish.Silica 1.0 as Silica

// A notification's text cut to its lines with one ellipsis: an app's own
// "..." or "…" ending the last line shown takes no "…" from Qt after it.
Silica.Label {
    id: root

    elide: cut.atEllipsis ? Text.ElideNone : Text.ElideRight
    visible: text.length > 0

    // The text laid out as above, to read where its last line ends.
    TextEdit {
        id: cut

        readonly property bool atEllipsis: lineCount > root.maximumLineCount && /(\.\.\.|…)\s*$/.test(text.slice(0, positionAt(width, (root.maximumLineCount - 0.5) * contentHeight / lineCount)))

        visible: false
        width: root.width
        text: root.text
        textFormat: TextEdit.PlainText
        font: root.font
        wrapMode: root.wrapMode
    }
}
