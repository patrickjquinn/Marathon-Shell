import QtQml

// The Rust WifiCode, for codes without escapes.
QtObject {
    property string text
    readonly property string ssid: {
        if (!text.startsWith("WIFI:"))
            return "";
        const field = text.slice(5).split(";").find(f => f.startsWith("S:"));
        return field ? field.slice(2) : "";
    }
}
