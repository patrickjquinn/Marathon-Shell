pragma Singleton
import QtQml

// Mirrors src/OwnNumber: marathon-telephonyd's own number, set by the tests.
QtObject {
    property string number: ""
    property string text: ""
    property string kept: "sim"
    property var calls: []

    signal saved(string kept)
    signal failed(string error)

    function reset() {
        number = "";
        text = "";
        kept = "sim";
        calls = [];
    }
    function save(newNumber) {
        calls = calls.concat([newNumber]);
        saved(newNumber === "" ? "" : kept);
    }
}
