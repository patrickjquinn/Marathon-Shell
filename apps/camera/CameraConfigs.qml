// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0

pragma Singleton

import QtQuick
import MarathonApp.Camera

// What the current camera offers, as the Jolla Camera's CameraConfigs reports
// it. An empty list hides that control.
QtObject {
    enum AspectRatio {
        AspectRatio_4_3,
        AspectRatio_16_9,
        // A square cut from the middle of the 4:3 frame.
        AspectRatio_1_1
    }

    // Set by CaptureView.
    property Camera camera

    readonly property CameraController _controller: camera ? camera.controller : null
    readonly property bool ready: !!_controller && camera.configured
    // The software ISP debayers each frame the viewfinder (or a video) gets:
    // nothing over 1080 lines, or a 12 MP sensor's full frame is offered. A
    // hardware ISP gives only its sensor's modes: if all are taller, the
    // smallest.
    readonly property var supportedViewfinderResolutions: {
        if (!ready)
            return [];
        const sizes = _controller.previewResolutions;
        const small = sizes.filter(s => s.height <= 1080);
        return small.length > 0 || sizes.length === 0 ? small : [sizes[sizes.length - 1]];
    }
    // A photo is one debayered frame: none over 13.5 MP (a 50 MP sensor's
    // full frame), which keeps a 13 MP one's 4208x3120.
    readonly property var supportedImageResolutions: ready ? _controller.photoResolutions.filter(s => s.width * s.height <= 13.5e6) : []
    readonly property var supportedHighresImageResolutions: []
    readonly property var supportedVideoResolutions: supportedViewfinderResolutions
    // 16:9 where the camera has it (or before it is known), else 4:3.
    readonly property int videoAspectRatio: supportedVideoResolutions.length === 0 || supportedVideoResolutions.some(s => Math.abs(s.width / s.height - 16 / 9) < 0.05) ? CameraConfigs.AspectRatio_16_9 : CameraConfigs.AspectRatio_4_3
    readonly property var supportedFlashModes: {
        // The torch LED is on the back.
        if (!ready || !_controller.flashAvailable || camera.position === Camera.FrontFace)
            return [];
        return camera.captureMode === Camera.CaptureVideo ? [Camera.FlashOff, Camera.FlashTorch] : [Camera.FlashOff, Camera.FlashAuto, Camera.FlashOn];
    }
    // No focus control reaches libcamera's cameras through Qt Multimedia.
    // A camera with a focus motor focuses continuously, and on a tap.
    readonly property var supportedFocusModes: ready && _controller.focusSupported ? [Camera.FocusAuto, Camera.FocusContinuous] : [Camera.FocusInfinity]
    readonly property var supportedExposureModes: [Camera.ExposureManual]
    readonly property var supportedIsoSensitivities: []
    readonly property var supportedWhiteBalanceModes: []
    readonly property var supportedColorFilters: []
    readonly property bool supportsRaw: false
    // Qt Multimedia offers it, but the software ISP ignores ExposureValue.
    readonly property bool supportsExposureCompensation: false
}
