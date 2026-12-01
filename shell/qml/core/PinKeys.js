.pragma library

// A BlackBerry keyboard prints 1-9 on these letters (q25.xkb-symbols' Alt
// layer). A PIN is only digits, so they type their digit there without Alt.
const letters = ["", "W", "E", "R", "S", "D", "F", "Z", "X", "C"];

// The digit a key types in a PIN, or "".
function digit(key) {
    if (key >= 0x30 && key <= 0x39)
        return String.fromCharCode(key);
    const at = letters.indexOf(String.fromCharCode(key));
    return at > 0 ? String(at) : "";
}

// The letter that types digit d, or "".
function letter(d) {
    return letters[Number(d)] || "";
}
