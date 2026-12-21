import QtQuick
import QtTest
import Keel.Actions 1.0
import "../../apps/radio"

TestCase {
    id: testCase

    name: "RadioActions"

    QtObject {
        id: fakeRadio

        property var station: null
        property var played: null
        readonly property var stations: [
            {
                "id": "02dd025e",
                "name": "RTÉ Radio 1",
                "country": "Ireland",
                "fm": 0
            },
            {
                "id": "e2a68842",
                "name": "RTÉ Gold",
                "country": "Ireland",
                "fm": 0
            }
        ]

        function search(text, done) {
            done(stations.filter(s => s.name.indexOf(text) >= 0));
        }
        function play(s, list) {
            played = s;
            station = s;
        }
        function toggle() {
        }
    }

    RadioActions {
        radio: fakeRadio
    }

    function invoke(name, args) {
        const call = KeelActions.invoke(name, args);
        verify(call.succeeded, call.errorMessage);
        return call.result;
    }

    function test_playsTheIdSearchFound() {
        const found = invoke("radio.search", {
            query: "RTÉ"
        }).result;
        compare(found.length, 2);
        compare(invoke("radio.play", {
            id: found[1].id
        }).name, "RTÉ Gold");
        compare(fakeRadio.played.id, "e2a68842");
    }

    function test_playsByQuery() {
        compare(invoke("radio.play", {
            query: "Radio 1"
        }).id, "02dd025e");
    }
}
