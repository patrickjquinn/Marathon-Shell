#include <bb/cascades/multimedia/camera.h>
#include "runtime.h"

namespace bb::cascades::multimedia {

    Camera::Camera(QObject *parent)
        : Control(parent) {}

    void Camera::open(int) {
        Runtime::unsupported("Camera");
        QMetaObject::invokeMethod(
            this, [this] { Q_EMIT cameraOpenFailed(CameraOpenError::Unknown); },
            Qt::QueuedConnection);
    }

    void Camera::close() {
        Q_EMIT cameraClosed();
    }

    void Camera::startViewfinder() {
        Q_EMIT viewfinderStartFailed(CameraOpenError::Unknown);
    }

    void Camera::stopViewfinder() {
        Q_EMIT viewfinderStopped();
    }

    void Camera::capturePhoto() {
        Q_EMIT photoCaptureFailed(CameraOpenError::Unknown);
    }

    void Camera::getSettings(CameraSettings *) {}

    bool Camera::applySettings(CameraSettings *) {
        return false;
    }

}
