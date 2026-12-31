import QtQuick

// What accessibility tools hear of a container or a label.
Item {
    id: root

    property var control
    readonly property var about: control ? control.accessibility : null
    // By A11yRole.
    readonly property var roles: [control && control.text !== undefined ? Accessible.StaticText : Accessible.Grouping, Accessible.Button, Accessible.CheckBox, Accessible.Grouping, Accessible.Heading, Accessible.Graphic, Accessible.StaticText, Accessible.List, Accessible.ListItem, Accessible.ProgressBar, Accessible.RadioButton, Accessible.Slider, Accessible.PageTab, Accessible.EditableText, Accessible.EditableText, Accessible.CheckBox]

    anchors.fill: parent
    Accessible.role: roles[about ? about.role : 0]
    Accessible.name: about ? about.name || (about.labelledBy ? about.labelledBy.text : "") || control.text || "" : ""
    Accessible.description: about ? about.description : ""
    Accessible.onPressAction: about.activate()
}
