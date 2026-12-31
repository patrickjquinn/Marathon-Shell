#ifndef BB_CASCADES_MULTIMEDIA_CAMERA_H
#define BB_CASCADES_MULTIMEDIA_CAMERA_H

#include <bb/cascades/container.h>

namespace bb::cascades::multimedia {

    BB_ENUM(CameraUnit, None, Front, Rear);
    BB_ENUM(CameraMode, None, Photo, Video);
    BB_ENUM(CameraFocusMode, None, Fixed, Auto, Macro, ContinuousAuto, ContinuousMacro, EDof);
    BB_ENUM(CameraShootingMode, None, Auto, Normal, Burst, Hdr, Portrait, Scene, Night, Beach, Snow,
            Stabilization);
    BB_ENUM(CameraFlashMode, None, Off, On, Auto, Light);
    BB_ENUM(CameraOpenError, None, Unknown, InvalidUnit, Busy);
    BB_ENUM(BarcodeFormat, None = 0, Aztec = 1, Codabar = 2, Code39 = 4, Code93 = 8, Code128 = 16,
            DataMatrix = 32, Ean8 = 64, Ean13 = 128, Itf = 256, MaxiCode = 512, Pdf417 = 1024,
            QrCode = 2048, Rss14 = 4096, RssExpanded = 8192, UpcA = 16384, UpcE = 32768,
            UpcEanExtension = 65536, Any = 131071);

    class BB_EXPORT CameraSettings : public UIObject {
        Q_OBJECT
        BB_PROP(bb::cascades::multimedia::CameraMode::Type, cameraMode, CameraMode,
                CameraMode::Photo);
        BB_PROP(bb::cascades::multimedia::CameraFocusMode::Type, focusMode, FocusMode,
                CameraFocusMode::Auto);
        BB_PROP(bb::cascades::multimedia::CameraShootingMode::Type, shootingMode, ShootingMode,
                CameraShootingMode::Auto);
        BB_PROP(bb::cascades::multimedia::CameraFlashMode::Type, flashMode, FlashMode,
                CameraFlashMode::Off);
        BB_PROP(QString, cameraRollPath, CameraRollPath, {});
        BB_PROP(int, zoomLevel, ZoomLevel, 0);
        BB_PROP(QSize, captureResolution, CaptureResolution, {});

      public:
        explicit CameraSettings(QObject *parent = nullptr)
            : UIObject(parent) {}
    };

    // Not connected to Marathon's cameras: open() fails, and says so with
    // cameraOpenFailed.
    class BB_EXPORT Camera : public Control {
        Q_OBJECT
      public:
        explicit Camera(QObject *parent = nullptr);

        Q_INVOKABLE void open(int unit = CameraUnit::Rear);
        Q_INVOKABLE void close();
        Q_INVOKABLE void startViewfinder();
        Q_INVOKABLE void stopViewfinder();
        Q_INVOKABLE void capturePhoto();
        Q_INVOKABLE void getSettings(bb::cascades::multimedia::CameraSettings *settings);
        Q_INVOKABLE bool applySettings(bb::cascades::multimedia::CameraSettings *settings);
        Q_INVOKABLE bool isCameraAccessible(int) const {
            return false;
        }

      Q_SIGNALS:
        void cameraOpened();
        void cameraClosed();
        void cameraOpenFailed(int error);
        void viewfinderStarted();
        void viewfinderStopped();
        void viewfinderStartFailed(int error);
        void photoCaptured(quint64 imageSize);
        void photoCaptureFailed(int error);
        void photoSaved(const QString &fileName, quint64 length);
        void photoSaveFailed(int error);
        void shutterFired();

      protected:
        QSizeF contentSize(const QSizeF &available) override {
            return available;
        }
    };

    // Reads barcodes from an open Camera.
    class BB_EXPORT BarcodeDetector : public UIObject {
        Q_OBJECT
        BB_PROP(bb::cascades::multimedia::Camera *, camera, Camera, nullptr);
        BB_PROP(int, formats, Formats, BarcodeFormat::Any);

      public:
        explicit BarcodeDetector(QObject *parent = nullptr)
            : UIObject(parent) {}
      Q_SIGNALS:
        void detected(const QString &data, bb::cascades::multimedia::BarcodeFormat::Type format,
                      const QVariantMap &metadata);
    };

}

#endif
