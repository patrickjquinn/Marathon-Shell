.pragma library

// Settings.keyRemaps: a key's evdev code to "key:<code>", "app:<id>" or
// "action:<name>". The compositor applies them (shell/src/wayland/keyremap.h).

const letters = {
    16: "Q", 17: "W", 18: "E", 19: "R", 20: "T", 21: "Y", 22: "U", 23: "I", 24: "O", 25: "P",
    30: "A", 31: "S", 32: "D", 33: "F", 34: "G", 35: "H", 36: "J", 37: "K", 38: "L",
    44: "Z", 45: "X", 46: "C", 47: "V", 48: "B", 49: "N", 50: "M"
};

function names() {
    return {
        1: qsTr("Esc"),
        14: qsTr("Backspace"),
        15: qsTr("Tab"),
        28: qsTr("Enter"),
        29: qsTr("Ctrl"),
        41: "$",
        42: qsTr("Shift"),
        54: qsTr("Right Shift"),
        56: qsTr("Alt"),
        57: qsTr("Space"),
        58: qsTr("Caps Lock"),
        97: qsTr("Right Ctrl"),
        100: qsTr("Sym"),
        102: qsTr("Home"),
        103: qsTr("Up"),
        104: qsTr("Page Up"),
        105: qsTr("Left"),
        106: qsTr("Right"),
        107: qsTr("End"),
        108: qsTr("Down"),
        109: qsTr("Page Down"),
        111: qsTr("Delete"),
        113: qsTr("Mute"),
        125: qsTr("Super"),
        139: qsTr("Menu"),
        158: qsTr("Back"),
        172: qsTr("Home key"),
        212: qsTr("Camera"),
        217: qsTr("Search"),
        353: qsTr("Trackpad press"),
        445: qsTr("Call"),
        446: qsTr("End call"),
        580: qsTr("Recents")
    };
}

// What a key is called on the keyboard: "Sym", "Q", "Esc".
function keyName(code) {
    const c = Number(code);
    if (letters[c])
        return letters[c];
    if (c >= 2 && c <= 11)
        return String((c - 1) % 10);
    return names()[c] || qsTr("Key %1").arg(c);
}

// The jobs a key can be given, in the order the picker lists them.
function actions() {
    return [
        { id: "back", name: qsTr("Back") },
        { id: "home", name: qsTr("Home") },
        { id: "switcher", name: qsTr("Active Frames") },
        { id: "search", name: qsTr("Search") },
        { id: "quicksettings", name: qsTr("Quick settings") },
        { id: "flashlight", name: qsTr("Flashlight on or off") },
        { id: "silent", name: qsTr("Silent on or off") },
        { id: "brightness-up", name: qsTr("Brighter") },
        { id: "brightness-down", name: qsTr("Dimmer") },
        { id: "screenshot", name: qsTr("Screenshot") },
        { id: "lock", name: qsTr("Lock") }
    ];
}

// Keys a phone keyboard leaves out, offered without pressing one.
const keys = [1, 15, 29, 111, 103, 108, 105, 106, 104, 109, 102, 107];

function actionName(id) {
    const action = actions().find(a => a.id === id);
    return action ? action.name : id;
}

// A target as the list shows it; appName gives an app id's name.
function targetName(target, appName) {
    const value = String(target || "");
    if (value.startsWith("key:"))
        return keyName(value.slice(4));
    if (value.startsWith("app:"))
        return qsTr("Open %1").arg(appName(value.slice(4)));
    if (value.startsWith("action:"))
        return actionName(value.slice(7));
    return "";
}

// The codes with a mapping, in keyboard order.
function codes(remaps) {
    return Object.keys(remaps || {}).map(Number).sort((a, b) => a - b);
}

function assigned(remaps, code, target) {
    const out = Object.assign({}, remaps);
    if (target)
        out[String(code)] = target;
    else
        delete out[String(code)];
    return out;
}
