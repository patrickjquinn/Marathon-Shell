pragma Singleton
import QtQml

QtObject {
    readonly property int micro: 0
    readonly property int quick: 0
    readonly property int fast: 0
    readonly property int moderate: 0
    readonly property int normal: 0
    readonly property var easingDecelerateCurve: [0, 0, 0.2, 1, 1, 1]
    property bool reduceMotion: false
    property bool instant: false
    readonly property real swipeShare: 0.1
    function ms(duration) {
        return instant ? 0 : duration;
    }
    function dur(token) {
        return 0;
    }
    readonly property int flickDecelerationFast: 8000
    readonly property real flickDeceleration: 3500
    readonly property real flickVelocity: 16000
    readonly property int tapTimeout: 0
    readonly property real pagerFlickVelocity: 10000
    readonly property int staggerMicro: 0
    readonly property int staggerHome: 100
    // A suite that times a role sets it here; the rest are instant.
    property var durations: ({})
    function durationFor(role) {
        return durations[role] || 0;
    }
    readonly property int reducedFade: 0
    function travel(px) {
        return reduceMotion ? 0 : px;
    }
    function startScale(s) {
        return reduceMotion ? 1 : s;
    }
    function stagger(index, step) {
        return reduceMotion ? 0 : Math.min(index * step, 200);
    }
    // As the shell's: reduced motion stops the decorative animations.
    function gate(running) {
        return !reduceMotion && running;
    }
    function exitDurationFor(role) {
        return 0;
    }
    function easingCurveFor(role) {
        return [0.2, 0, 0, 1, 1, 1];
    }
    function easingFor(role) {
        return 0;
    }
    function stiffnessSpatialFor(role) {
        return 4;
    }
    function dampingSpatialFor(role) {
        return 0.5;
    }
    readonly property real epsilon: 0.01
}
