import QtQuick

// The C++ CameraController's QML surface, with two back cameras and a front
// one that has no 16:9 mode.
QtObject {
    enum FocusState {
        FocusUnlocked,
        FocusSearching,
        FocusLocked
    }

    property QtObject videoSink: null
    property bool discovered: false
    property bool active: false
    property bool none: false
    readonly property int cameraCount: discovered && !none ? cameras.length : 0
    readonly property var cameras: discovered ? [
        {
            id: "back",
            description: "Back camera",
            position: 1,
            rotation: 90
        },
        {
            id: "wide",
            description: "Back camera",
            position: 1,
            rotation: 90
        },
        {
            id: "front",
            description: "Front camera",
            position: 2,
            rotation: 270
        }
    ] : []
    readonly property string defaultCameraId: discovered ? "back" : ""
    property string cameraId
    readonly property var previewResolutions: cameraId === "front" ? [Qt.size(1280, 960), Qt.size(640, 480)] : [Qt.size(1920, 1080), Qt.size(1280, 960), Qt.size(640, 480)]
    property size viewfinderResolution: Qt.size(-1, -1)
    property real zoomLevel: 1
    readonly property real maxZoom: 4
    property int flashMode: 1
    readonly property bool flashAvailable: false
    readonly property var photoResolutions: [Qt.size(4000, 3000), Qt.size(1920, 1080)]
    property size photoResolution: Qt.size(-1, -1)
    property bool isRecording: false
    readonly property bool takingStill: false
    property bool squarePhotos: false
    property bool hardwareIsp: false
    property var photos: []
    property bool photoMirrored: false
    readonly property bool focusSupported: false
    property int focusState: CameraController.FocusUnlocked
    readonly property string viewfinderCameraId: active ? cameraId : ""
    readonly property int viewfinderRotation: 90
    readonly property bool exposureSupported: true
    property real exposureCompensation: 0
    readonly property bool exposureLockSupported: true
    property bool exposureLocked: false
    property string wifiCode: ""

    signal readyChanged
    signal viewfinderRestarted
    signal errorOccurred(string message)
    signal photoExposed
    signal photoSaved(string url)
    signal videoSaved(string url)

    onDiscoveredChanged: readyChanged()

    function discover() {
        discovered = true;
    }
    function start() {
        active = discovered;
    }
    function stop() {
        active = false;
    }
    function release() {
        active = false;
    }
    function capturePhoto(path, rotation, mirrored) {
        photoMirrored = mirrored;
        photos = photos.concat([path]);
        photoExposed();
        photoSaved("file://" + path);
    }
    function startRecording(path, posterPath, rotation) {
        isRecording = true;
    }
    function stopRecording() {
        isRecording = false;
    }
    function focusOnPoint(x, y) {
    }
    function meterAt(x, y) {
    }
    function meterWholeFrame() {
    }
    function unlockFocus() {
        focusState = CameraController.FocusUnlocked;
    }
}
