pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Window
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import MarathonOS.Settings 1.0

// Frames this window draws, and the device's CPU, GPU and memory, once a
// second while the page is in front.
Page {
    id: page

    objectName: "developerPerformancePage"
    property bool paused: false
    readonly property bool measuring: !paused && visible && status === PageStatus.Active && Qt.application.state === Qt.ApplicationActive
    property var sample: ({})
    property real cpu: -1
    property real fps: -1
    property real intervalMs: -1
    // Counted in place: a property change on every frame would itself draw frames.
    property var frames: ({
            "start": 0,
            "count": 0,
            "first": 0,
            "last": 0
        })
    readonly property string unavailable: qsTr("Unavailable")

    function gib(kib) {
        return (kib / 1048576).toLocaleString(Qt.locale(), "f", 1);
    }

    function updateCounters(next) {
        const total = next.ticks - sample.ticks;
        const idle = next.idle - sample.idle;
        cpu = total > 0 && idle >= 0 && idle <= total ? 100 * (total - idle) / total : -1;
        sample = next;
    }

    function frameSwapped(now) {
        if (frames.count === 0)
            frames.first = now;
        frames.last = now;
        ++frames.count;
    }

    function refresh(now) {
        const duration = now - frames.start;
        fps = duration > 0 ? frames.count * 1000 / duration : -1;
        intervalMs = frames.count > 1 && frames.last > frames.first ? (frames.last - frames.first) / (frames.count - 1) : -1;
        frames.start = now;
        frames.count = 0;
        SettingsController.samplePerformance();
    }

    onMeasuringChanged: {
        if (!measuring)
            return;
        frames.start = Date.now();
        frames.count = 0;
        sample = {};
        cpu = -1;
        fps = -1;
        intervalMs = -1;
        SettingsController.samplePerformance();
    }

    Connections {
        function onPerformanceSampled(sample) {
            page.updateCounters(sample);
        }

        target: SettingsController
        enabled: page.measuring
    }

    Connections {
        function onFrameSwapped() {
            page.frameSwapped(Date.now());
        }

        target: page.measuring ? page.Window.window : null
    }

    Timer {
        running: page.measuring
        interval: 1000
        repeat: true
        onTriggered: page.refresh(Date.now())
    }

    SilicaFlickable {
        anchors.fill: parent
        contentHeight: column.height + Theme.paddingLarge

        Column {
            id: column

            width: parent.width

            PageHeader {
                title: qsTr("Performance")
            }
            Label {
                objectName: "frameRate"
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                font.pixelSize: Theme.fontSizeHuge
                color: Theme.highlightColor
                text: page.fps < 0 ? "—" : qsTr("%1 fps").arg(Math.round(page.fps))
            }
            Label {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                text: page.paused ? qsTr("Paused") : qsTr("Settings window")
            }
            DetailItem {
                objectName: "frameInterval"
                label: qsTr("Mean frame interval")
                value: page.intervalMs > 0 ? qsTr("%1 ms").arg(page.intervalMs.toLocaleString(Qt.locale(), "f", 1)) : "—"
            }
            DetailItem {
                label: qsTr("Display refresh")
                value: SettingsController.displayRefreshRate || page.unavailable
            }
            Label {
                x: Theme.horizontalPageMargin
                width: parent.width - 2 * x
                wrapMode: Text.Wrap
                font.pixelSize: Theme.fontSizeSmall
                color: Theme.secondaryColor
                text: qsTr("Scroll this page to measure drawing. A still screen draws few frames.")
            }
            SectionHeader {
                text: qsTr("Device load")
            }
            DetailItem {
                objectName: "cpuLoad"
                label: qsTr("CPU")
                value: page.cpu >= 0 ? qsTr("%1%").arg(Math.round(page.cpu)) : page.sample.ticks !== undefined ? qsTr("Measuring…") : page.unavailable
            }
            DetailItem {
                objectName: "gpuLoad"
                label: qsTr("GPU")
                value: page.sample.gpu !== undefined ? qsTr("%1%").arg(page.sample.gpu) : page.unavailable
            }
            ProgressBar {
                objectName: "memoryLoad"
                visible: page.sample.totalKiB > 0
                width: parent.width
                minimumValue: 0
                maximumValue: 1
                value: visible ? page.sample.usedKiB / page.sample.totalKiB : 0
                label: visible ? qsTr("Memory · %1 of %2 GiB").arg(page.gib(page.sample.usedKiB)).arg(page.gib(page.sample.totalKiB)) : ""
            }
            DetailItem {
                visible: !(page.sample.totalKiB > 0)
                label: qsTr("Memory")
                value: page.unavailable
            }
            Button {
                objectName: "pauseSampling"
                anchors.horizontalCenter: parent.horizontalCenter
                text: page.paused ? qsTr("Resume") : qsTr("Pause")
                onClicked: page.paused = !page.paused
            }
        }

        VerticalScrollDecorator {}
    }
}
