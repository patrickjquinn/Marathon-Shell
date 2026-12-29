#pragma once

#include <QElapsedTimer>
#include <QImage>
#include <QObject>
#include <QPointer>
#include <QSize>
#include <QMap>
#include <QPointF>
#include <QThread>
#include <QTimer>
#include <QVariantList>
#include <QtQmlIntegration/qqmlintegration.h>

#include "CameraSession.h"

class SoftwareVideoOutput;

class CameraController : public QObject {
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(QObject *videoSink READ videoSink WRITE setVideoSink NOTIFY videoSinkChanged)
    Q_PROPERTY(bool discovered READ isDiscovered NOTIFY readyChanged)
    Q_PROPERTY(bool active READ isActive NOTIFY activeChanged)
    Q_PROPERTY(int cameraCount READ cameraCount NOTIFY cameraCountChanged)
    // Each camera as {id, description, position, rotation}; position as Qt's
    // QCameraDevice::Position.
    Q_PROPERTY(QVariantList cameras READ cameras NOTIFY cameraCountChanged)
    Q_PROPERTY(QString defaultCameraId READ defaultCameraId NOTIFY cameraCountChanged)
    // Empty for the first camera.
    Q_PROPERTY(QString cameraId READ cameraId WRITE setCameraId NOTIFY currentCameraIndexChanged)
    Q_PROPERTY(
        QVariantList previewResolutions READ previewResolutions NOTIFY currentCameraIndexChanged)
    // An empty size leaves the choice to libcamera.
    Q_PROPERTY(QSize viewfinderResolution READ viewfinderResolution WRITE setViewfinderResolution
                   NOTIFY viewfinderResolutionChanged)

    // The viewfinder and photos keep the middle 1/zoomLevel of the frame.
    Q_PROPERTY(qreal zoomLevel READ zoomLevel WRITE setZoomLevel NOTIFY zoomLevelChanged)
    Q_PROPERTY(qreal maxZoom READ maxZoom NOTIFY zoomRangeChanged)

    // The camera whose frames the viewfinder shows now, and the clockwise
    // degrees that stand them upright; both change with the first frame of
    // another camera, not when one is asked for.
    Q_PROPERTY(QString viewfinderCameraId READ viewfinderCameraId NOTIFY viewfinderChanged)
    Q_PROPERTY(int viewfinderRotation READ viewfinderRotation NOTIFY viewfinderChanged)
    // Exposure compensation in stops, while the camera takes it.
    Q_PROPERTY(bool exposureSupported READ exposureSupported NOTIFY viewfinderChanged)
    Q_PROPERTY(qreal exposureCompensation READ exposureCompensation WRITE setExposureCompensation
                   NOTIFY exposureCompensationChanged)
    // The exposure stays where it is (AE lock).
    Q_PROPERTY(bool exposureLockSupported READ exposureLockSupported NOTIFY viewfinderChanged)
    Q_PROPERTY(bool exposureLocked READ exposureLocked WRITE setExposureLocked NOTIFY
                   exposureLockedChanged)

    // Qt 5 Camera's FlashMode: auto, off, on and torch light the shell's torch
    // (Flashlight1): for a moment before a photo, or while the camera runs.
    Q_PROPERTY(int flashMode READ flashMode WRITE setFlashMode NOTIFY flashModeChanged)
    Q_PROPERTY(bool flashAvailable READ flashAvailable NOTIFY flashAvailableChanged)

    Q_PROPERTY(QVariantList photoResolutions READ photoResolutions NOTIFY photoResolutionsChanged)
    Q_PROPERTY(QSize photoResolution READ photoResolution WRITE setPhotoResolution NOTIFY
                   photoResolutionChanged)

    Q_PROPERTY(bool isRecording READ isRecording NOTIFY recordingChanged)
    // The camera runs in a photo's format, whose frames are not the viewfinder's.
    Q_PROPERTY(bool takingStill READ takingStill NOTIFY takingStillChanged)
    // Photos keep only the square in the middle of the frame.
    Q_PROPERTY(bool squarePhotos MEMBER m_squarePhotos NOTIFY squarePhotosChanged)
    // The SoC's ISP instead of the software one; read once, at the first discover().
    Q_PROPERTY(bool hardwareIsp MEMBER m_hardwareIsp NOTIFY hardwareIspChanged)
    // The camera focuses on request (libcamera's autofocus controls).
    Q_PROPERTY(bool focusSupported READ focusSupported NOTIFY viewfinderChanged)
    Q_PROPERTY(FocusState focusState READ focusState NOTIFY focusStateChanged)
    // The text of a Wi-Fi join code (a QR code's WIFI:) in view; "" once
    // none has been seen for a few seconds.
    Q_PROPERTY(QString wifiCode READ wifiCode NOTIFY wifiCodeChanged)

  public:
    explicit CameraController(QObject *parent = nullptr);
    ~CameraController() override;

    QObject     *videoSink() const;
    void         setVideoSink(QObject *sink);

    bool         isDiscovered() const;
    bool         isActive() const;
    int          cameraCount() const;
    QVariantList cameras() const;
    QString      defaultCameraId() const;
    QString      cameraId() const;
    void         setCameraId(const QString &id);
    QVariantList previewResolutions() const;
    QSize        viewfinderResolution() const;
    void         setViewfinderResolution(const QSize &size);

    qreal        zoomLevel() const;
    void         setZoomLevel(qreal level);
    qreal        maxZoom() const;

    int          flashMode() const;
    void         setFlashMode(int mode);
    bool         flashAvailable() const;

    QVariantList photoResolutions() const;
    QSize        photoResolution() const;
    void         setPhotoResolution(const QSize &size);

    bool         isRecording() const;
    bool         takingStill() const;
    QString      wifiCode() const;

    // Enumerates the cameras without starting one.
    Q_INVOKABLE void discover();
    Q_INVOKABLE void start();
    Q_INVOKABLE void stop();
    // Stops and closes the camera and libcamera, so its devices close;
    // start() opens them again.
    Q_INVOKABLE void release();
    // Paths come from Captures (crates/marathon-app-native/src/camera.rs).
    // rotation: clockwise degrees that stand the photo upright.
    Q_INVOKABLE void capturePhoto(const QString &path, int rotation, bool mirrored);
    // rotation: clockwise degrees that stand the video upright.
    Q_INVOKABLE void startRecording(const QString &path, const QString &posterPath, int rotation);
    Q_INVOKABLE void stopRecording();
    // A point of the frame, 0..1 each way: focus there and hold.
    Q_INVOKABLE void focusOnPoint(qreal x, qreal y);
    // A point of the frame, 0..1 each way, that the exposure brings to a mid
    // tone; or the whole frame again.
    Q_INVOKABLE void meterAt(qreal x, qreal y);
    Q_INVOKABLE void meterWholeFrame();
    // Back to continuous focus over the whole frame.
    Q_INVOKABLE void unlockFocus();

  public:
    enum FocusState : quint8 {
        FocusUnlocked,
        FocusSearching,
        FocusLocked
    };
    Q_ENUM(FocusState)

    bool       focusSupported() const;
    FocusState focusState() const;

    QString    viewfinderCameraId() const;
    int        viewfinderRotation() const;
    bool       exposureSupported() const;
    qreal      exposureCompensation() const;
    void       setExposureCompensation(qreal stops);
    bool       exposureLockSupported() const;
    bool       exposureLocked() const;
    void       setExposureLocked(bool locked);

  signals:
    void focusStateChanged();
    void viewfinderChanged();
    // The first frame of a new viewfinder start is up.
    void viewfinderRestarted();
    void exposureCompensationChanged();
    void exposureLockedChanged();
    void videoSinkChanged();
    void readyChanged();
    void activeChanged();
    void cameraCountChanged();
    void currentCameraIndexChanged();
    void viewfinderResolutionChanged();
    void zoomLevelChanged();
    void zoomRangeChanged();
    void flashModeChanged();
    void flashAvailableChanged();
    void photoResolutionsChanged();
    void photoResolutionChanged();
    void recordingChanged();
    void takingStillChanged();
    void squarePhotosChanged();
    void hardwareIspChanged();
    void wifiCodeChanged();
    void errorOccurred(const QString &message);
    void photoExposed();
    void photoSaved(const QString &url);
    void videoSaved(const QString &url);

  private:
    void    want();
    QString currentId() const;
    void    onDiscovered(const QList<CameraInfo> &cameras);
    void    onStreamingChanged(bool streaming);
    void    onFrameReady();
    void    meter(const QImage &frame);
    void    readCode(const QImage &frame);
    void    setWifiCode(const QString &code);
    void    sendExposure();
    void    setTorch(bool on);
    void    followTorch();
    void    onStillCaptured(const StillPhoto &photo);
    void    onStillFinished();
    void    onRecordingFinished(const QString &path, bool saved);
    void    savePhoto(const StillPhoto &photo, const QString &fileName, int rotation);
    void    setFocusState(FocusState state);
    void    fail(const QString &message);

    QThread m_thread;
    // Lives on m_thread.
    CameraSession                *m_session = nullptr;
    QPointer<SoftwareVideoOutput> m_videoSink;

    QList<CameraInfo>             m_cameras;
    int                           m_currentCameraIndex = 0;
    QString                       m_cameraId;
    bool                          m_discovered    = false;
    bool                          m_discovering   = false;
    bool                          m_wantStreaming = false;
    bool                          m_active        = false;

    qreal                         m_zoomLevel = 1.0;

    // Each viewfinder start, by its number, until its frames show.
    QMap<int, StreamInfo> m_streams;
    int                   m_shownStream = 0;
    StreamInfo            m_shown;
    QString               m_startedCameraId;
    qreal                 m_exposureCompensation = 0;
    bool                  m_exposureLocked       = false;
    // Metering a point: where, the stops it has asked for so far, the frames
    // it has looked at, the frame of its last correction, the exposure last
    // seen, and whether that has moved since the correction.
    QPointF m_meterPoint;
    float   m_meterEv        = 0;
    int     m_meterFrames    = -1;
    int     m_meterCorrected = 0;
    double  m_meterExposure  = 0;
    bool    m_meterMoved     = true;
    int     m_flashMode      = 1;
    bool    m_flashAvailable = false;
    bool    m_torchOn        = false;

    QSize   m_photoResolution;
    QSize   m_viewfinderResolution;

    // A photo being taken: its path and rotation.
    std::pair<QString, int> m_still;
    bool                    m_squarePhotos  = false;
    bool                    m_stillMirrored = false;
    qreal                   m_stillZoom     = 1.0;
    bool                    m_hardwareIsp   = false;
    // From the shutter to the photo's frame.
    QElapsedTimer m_photoClock;

    FocusState    m_focusState = FocusUnlocked;

    bool          m_recording = false;
    QImage        m_recordingPoster;
    QString       m_posterPath;

    // QR codes: since the last look, whether one is being read, and the
    // code's hold after it leaves the view.
    QElapsedTimer m_codeClock;
    bool          m_readingCode = false;
    QString       m_wifiCode;
    QTimer        m_codeHold;
};
