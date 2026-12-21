import QtQuick
import QtTest
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import "../../apps/radio/cover"

TestCase {
    name: "RadioCover"
    when: windowShown
    visible: true
    width: 540
    height: 960

    QtObject {
        id: fakeRadio

        property var station: null
        property bool playing: false
        property bool onFm: false
        property string title: ""
        property real frequency: 0

        function megahertz(hertz) {
            return "";
        }
        function toggle() {
        }
        function next() {
        }
    }
    Component {
        id: cover
        RadioCover {
            radio: fakeRadio
        }
    }

    function cleanup() {
        fakeRadio.station = null;
    }

    function test_placeholderWithoutStation() {
        const c = createTemporaryObject(cover, this);
        verify(findChild(c, "coverPlaceholder").visible);
        verify(!findChild(c, "coverStation").visible);
    }

    function test_showsStation() {
        fakeRadio.station = {
            "name": "RTÉ Gold"
        };
        const c = createTemporaryObject(cover, this);
        verify(!findChild(c, "coverPlaceholder").visible);
        verify(findChild(c, "coverStation").visible);
    }
}
