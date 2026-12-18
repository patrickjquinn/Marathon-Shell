pragma Singleton
import QtQml

QtObject {
    property var events: []
    property int refreshes: 0

    function refresh() {
        refreshes++;
    }
}
