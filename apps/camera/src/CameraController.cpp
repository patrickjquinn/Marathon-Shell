#include "CameraController.h"
#include <algorithm>
#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDebug>
#include <QFile>
#include <QFileInfo>
#include <QThreadPool>
#include <QTimer>
#include <QUrl>
#include <cmath>
#include <turbojpeg.h>
#include <utility>
#include <ZXing/ReadBarcode.h>
#include "SoftwareVideoOutput.h"

namespace {
    // QCameraDevice::Position's values, which the QML takes.
    enum Position : quint8 {
        UnspecifiedPosition,
        BackFace,
        FrontFace
    };

    // Qt 5 Camera's FlashMode values, which the QML takes.
    constexpr int kFlashAuto  = 0;
    constexpr int kFlashOn    = 2;
    constexpr int kFlashTorch = 4;
    // The flash lights this long before a photo, for the exposure to follow it.
    constexpr int kFlashLead = 550;
    // Auto flash fires when the exposure time times the gain passes this (µs):
    // a frame's full 33 ms at 6x.
    constexpr double kDarkExposure   = 33000.0 * 6;
    const QString    kShell          = QStringLiteral("org.marathonos.Shell");
    const QString    kFlashlightPath = QStringLiteral("/org/marathonos/Shell/Flashlight");
    const QString    kFlashlight     = QStringLiteral("org.marathonos.Shell.Flashlight1");

    // Digital zoom: past this the photo has too few pixels left.
    constexpr qreal kMaxZoom = 5.0;
    // Metering a point: the mid tone it aims for (linear), the most it moves
    // the exposure, in stops, how long it tries and how often it looks, in
    // frames, and how long and how still the exposure must be after a
    // correction before it looks again.
    constexpr float  kMidTone     = 0.18f;
    constexpr float  kMeterRange  = 2.5f;
    constexpr int    kMeterFrames = 90;
    constexpr int    kMeterEvery  = 4;
    constexpr int    kMeterLag    = 12;
    constexpr double kMeterSettle = 0.04;
    // QR codes: how often the viewfinder is looked at (ms), in a grey copy
    // of this many pixels on its long side, and how long a join code stays
    // offered once it has left the view (ms).
    constexpr int kCodeEvery = 333;
    constexpr int kCodeSize  = 800;
    constexpr int kCodeHold  = 3000;

    // The mean linear luminance of a sixth of the frame each way around a
    // point, from a grid of samples.
    float luminanceAround(const QImage &frame, const QPointF &point) {
        const int w = std::max(1, frame.width() / 6), h = std::max(1, frame.height() / 6);
        const int x0 = std::clamp(int(point.x() * frame.width()) - w / 2, 0, frame.width() - w);
        const int y0 = std::clamp(int(point.y() * frame.height()) - h / 2, 0, frame.height() - h);
        constexpr int steps = 16;
        float         sum   = 0;
        for (int j = 0; j < steps; ++j) {
            const uchar *line = frame.constScanLine(y0 + j * (h - 1) / (steps - 1));
            for (int i = 0; i < steps; ++i) {
                const uchar *p = line + size_t(x0 + i * (w - 1) / (steps - 1)) * 4;
                const float  y = (0.2126f * p[0] + 0.7152f * p[1] + 0.0722f * p[2]) / 255.0f;
                sum += std::pow(y, 2.2f);
            }
        }
        return sum / (steps * steps);
    }

    Position positionOf(const CameraInfo &camera) {
        switch (camera.location) {
            case libcamera::properties::LocationFront: return FrontFace;
            case libcamera::properties::LocationBack: return BackFace;
            default: return UnspecifiedPosition;
        }
    }
}

CameraController::CameraController(QObject *parent)
    : QObject(parent) {
    m_session = new CameraSession;
    m_session->moveToThread(&m_thread);
    connect(&m_thread, &QThread::finished, m_session, &QObject::deleteLater);
    connect(m_session, &CameraSession::discovered, this, &CameraController::onDiscovered);
    connect(m_session, &CameraSession::streamingChanged, this,
            &CameraController::onStreamingChanged);
    connect(m_session, &CameraSession::viewfinderStarted, this,
            [this](int stream, const StreamInfo &info) {
                // Another camera starts from its own exposure.
                if (info.cameraId != std::exchange(m_startedCameraId, info.cameraId)) {
                    m_meterFrames = -1;
                    m_meterEv     = 0;
                    setExposureCompensation(0);
                    setExposureLocked(false);
                }
                m_streams.insert(stream, info);
                sendExposure();
            });
    connect(m_session, &CameraSession::frameReady, this, &CameraController::onFrameReady);
    connect(m_session, &CameraSession::stillCaptured, this, &CameraController::onStillCaptured);
    connect(m_session, &CameraSession::stillFinished, this, &CameraController::onStillFinished);
    connect(m_session, &CameraSession::focusFinished, this, [this](bool focused) {
        if (m_focusState == FocusSearching)
            setFocusState(focused ? FocusLocked : FocusUnlocked);
    });
    connect(m_session, &CameraSession::recordingChanged, this, [this](bool recording) {
        m_recording = recording;
        emit recordingChanged();
    });
    connect(m_session, &CameraSession::recordingFinished, this,
            &CameraController::onRecordingFinished);
    connect(m_session, &CameraSession::error, this, &CameraController::fail);
    m_thread.setObjectName("camera");
    m_thread.start();

    m_codeHold.setSingleShot(true);
    m_codeHold.setInterval(kCodeHold);
    connect(&m_codeHold, &QTimer::timeout, this, [this] { setWifiCode(QString()); });

    const QDBusMessage ask = QDBusMessage::createMethodCall(kShell, kFlashlightPath, kFlashlight,
                                                            QStringLiteral("IsAvailable"));
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(ask), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *w) {
        const QDBusPendingReply<bool> reply = *w;
        w->deleteLater();
        if (!reply.isValid() || !reply.value())
            return;
        m_flashAvailable = true;
        emit flashAvailableChanged();
    });
}

// The session closes the camera, finishing a recording, as its thread ends.
CameraController::~CameraController() {
    m_thread.quit();
    m_thread.wait();
}

void CameraController::discover() {
    if (m_discovered || m_discovering)
        return;
    m_discovering = true;
    QMetaObject::invokeMethod(
        m_session,
        [session = m_session, hardwareIsp = m_hardwareIsp] { session->discover(hardwareIsp); },
        Qt::QueuedConnection);
}

void CameraController::onDiscovered(const QList<CameraInfo> &cameras) {
    m_discovering = false;
    m_cameras     = cameras;
    m_discovered  = true;
    qWarning() << "[CameraController] Found" << m_cameras.size() << "cameras";
    int index = -1;
    for (int i = 0; i < m_cameras.size() && index < 0; ++i) {
        if (m_cameras.at(i).id == m_cameraId)
            index = i;
    }
    m_currentCameraIndex = std::max(0, index);
    emit cameraCountChanged();
    emit currentCameraIndexChanged();
    emit photoResolutionsChanged();
    emit readyChanged();
    want();
}

QString CameraController::currentId() const {
    return m_currentCameraIndex < m_cameras.size() ? m_cameras.at(m_currentCameraIndex).id :
                                                     QString();
}

// The session follows the camera, size and state asked for last.
void CameraController::want() {
    if (m_discovered)
        m_session->want({currentId(), m_viewfinderResolution, m_wantStreaming});
}

void CameraController::start() {
    m_wantStreaming = true;
    discover();
    want();
}

void CameraController::stop() {
    m_wantStreaming = false;
    want();
}

void CameraController::release() {
    m_wantStreaming = false;
    want();
    QMetaObject::invokeMethod(m_session, &CameraSession::release, Qt::QueuedConnection);
    if (m_videoSink)
        m_videoSink->present(QImage());
}

void CameraController::onStreamingChanged(bool streaming) {
    if (!streaming && m_still.first.isEmpty())
        setFocusState(FocusUnlocked);
    if (m_active == streaming)
        return;
    m_active = streaming;
    followTorch();
    emit activeChanged();
}

// A frame shows once its stream is known, with that stream's rotation, so a
// camera's frames never show turned as another's.
void CameraController::onFrameReady() {
    int          stream = 0;
    const QImage frame  = m_session->takeFrame(&stream);
    if (frame.isNull())
        return;
    if (stream != m_shownStream) {
        const auto it = m_streams.constFind(stream);
        if (it == m_streams.cend())
            return;
        const StreamInfo info = *it;
        m_streams.erase(m_streams.begin(), it);
        m_shownStream      = stream;
        const bool changed = info.cameraId != m_shown.cameraId ||
            info.rotation != m_shown.rotation || info.autofocus != m_shown.autofocus ||
            info.exposureValue != m_shown.exposureValue ||
            info.exposureLock != m_shown.exposureLock;
        m_shown = info;
        if (changed)
            emit viewfinderChanged();
        if (m_videoSink)
            m_videoSink->present(frame);
        emit viewfinderRestarted();
    } else if (m_videoSink) {
        m_videoSink->present(frame);
    }
    meter(frame);
    readCode(frame);
}

// Off the UI thread, on a small grey copy: the frame itself goes back to
// the session's pool at once.
void CameraController::readCode(const QImage &frame) {
    if (m_readingCode || m_recording ||
        (m_codeClock.isValid() && m_codeClock.elapsed() < kCodeEvery))
        return;
    m_codeClock.start();
    m_readingCode = true;

    const QImage               grey = frame.scaled(kCodeSize, kCodeSize, Qt::KeepAspectRatio)
                                          .convertToFormat(QImage::Format_Grayscale8);
    QPointer<CameraController> self(this);
    QThreadPool::globalInstance()->start([self, grey] {
        ZXing::ReaderOptions options;
        options.setFormats(ZXing::BarcodeFormat::QRCode);
        const ZXing::Result code =
            ZXing::ReadBarcode({grey.constBits(), grey.width(), grey.height(),
                                ZXing::ImageFormat::Lum, int(grey.bytesPerLine())},
                               options);
        const QString text = code.isValid() ? QString::fromStdString(code.text()) : QString();
        QMetaObject::invokeMethod(QCoreApplication::instance(), [self, text] {
            if (!self)
                return;
            self->m_readingCode = false;
            if (text.startsWith(QLatin1String("WIFI:"), Qt::CaseInsensitive)) {
                self->setWifiCode(text);
                self->m_codeHold.start();
            }
        });
    });
}

QString CameraController::wifiCode() const {
    return m_wifiCode;
}

void CameraController::setWifiCode(const QString &code) {
    if (m_wifiCode == code)
        return;
    m_wifiCode = code;
    emit wifiCodeChanged();
}

// From the exposure shown, which the frames already have.
void CameraController::meterAt(qreal x, qreal y) {
    m_meterPoint     = QPointF(std::clamp(x, 0.0, 1.0), std::clamp(y, 0.0, 1.0));
    m_meterFrames    = 0;
    m_meterCorrected = 0;
    m_meterExposure  = m_session->exposure();
    m_meterMoved     = true;
    setExposureLocked(false);
    sendExposure();
}

void CameraController::meterWholeFrame() {
    m_meterFrames = -1;
    if (std::exchange(m_meterEv, 0.0f) != 0.0f)
        sendExposure();
}

// Moves the exposure until the metered point is a mid tone, then holds it.
// A correction is judged once the exposure has followed it: correcting
// again before then adds up to more than the point needs.
void CameraController::meter(const QImage &frame) {
    if (m_meterFrames < 0 || !m_shown.exposureValue || m_exposureLocked)
        return;
    if (++m_meterFrames % kMeterEvery != 0)
        return;
    const double exposure = m_session->exposure();
    const bool   moving   = std::abs(exposure - m_meterExposure) > kMeterSettle * m_meterExposure;
    m_meterExposure       = exposure;
    m_meterMoved |= moving;
    const bool following =
        moving || (!m_meterMoved && m_meterFrames - m_meterCorrected < kMeterLag);
    if (following && m_meterFrames < kMeterFrames)
        return;
    const float error = std::log2(kMidTone / std::max(luminanceAround(frame, m_meterPoint), 1e-4f));
    if (std::abs(error) < 0.15f || m_meterFrames >= kMeterFrames) {
        m_meterFrames = -1;
        return;
    }
    m_meterEv        = std::clamp(m_meterEv + error, -kMeterRange, kMeterRange);
    m_meterCorrected = m_meterFrames;
    m_meterMoved     = false;
    sendExposure();
}

void CameraController::sendExposure() {
    const float ev     = m_meterEv + float(m_exposureCompensation);
    const bool  locked = m_exposureLocked;
    QMetaObject::invokeMethod(m_session, [session = m_session, ev, locked] {
        session->setExposureValue(ev);
        session->holdExposure(locked);
    });
}

QString CameraController::viewfinderCameraId() const {
    return m_shown.cameraId;
}

int CameraController::viewfinderRotation() const {
    return m_shown.rotation;
}

bool CameraController::exposureSupported() const {
    return m_shown.exposureValue;
}

qreal CameraController::exposureCompensation() const {
    return m_exposureCompensation;
}

void CameraController::setExposureCompensation(qreal stops) {
    stops = std::clamp(stops, -kMeterRange + 0.5, kMeterRange - 0.5);
    if (qFuzzyCompare(1 + m_exposureCompensation, 1 + stops))
        return;
    m_exposureCompensation = stops;
    sendExposure();
    emit exposureCompensationChanged();
}

bool CameraController::exposureLockSupported() const {
    return m_shown.exposureLock;
}

bool CameraController::exposureLocked() const {
    return m_exposureLocked;
}

void CameraController::setExposureLocked(bool locked) {
    if (m_exposureLocked == locked)
        return;
    m_exposureLocked = locked;
    if (locked)
        m_meterFrames = -1;
    sendExposure();
    emit exposureLockedChanged();
}

void CameraController::capturePhoto(const QString &path, int rotation, bool mirrored) {
    if (!m_active || !m_still.first.isEmpty()) {
        fail("Camera not ready");
        return;
    }
    m_photoClock.start();
    m_still         = {path, rotation};
    m_stillMirrored = mirrored;
    m_stillZoom     = m_zoomLevel;
    emit        takingStillChanged();
    const QSize size = m_photoResolution.isValid() ? m_photoResolution : m_viewfinderResolution;
    const auto  take = [session = m_session, size] { session->takeStill(size); };
    // The flash lights first, and the exposure settles on it.
    const bool flash = m_flashAvailable && m_flashMode != kFlashTorch &&
        (m_flashMode == kFlashOn ||
         (m_flashMode == kFlashAuto && m_session->exposure() > kDarkExposure));
    if (!flash) {
        QMetaObject::invokeMethod(m_session, take, Qt::QueuedConnection);
        return;
    }
    setTorch(true);
    QTimer::singleShot(kFlashLead, m_session, take);
}

void CameraController::onStillCaptured(const StillPhoto &photo) {
    const auto [fileName, rotation] = m_still;
    if (fileName.isEmpty())
        return;
    emit photoExposed();
    savePhoto(photo, fileName, rotation);
}

void CameraController::onStillFinished() {
    m_still = {};
    followTorch();
    emit takingStillChanged();
}

bool CameraController::takingStill() const {
    return !m_still.first.isEmpty();
}

void CameraController::startRecording(const QString &path, const QString &posterPath,
                                      int rotation) {
    if (!m_active || m_recording) {
        fail("Camera not ready for recording");
        return;
    }
    m_posterPath      = posterPath;
    m_recordingPoster = m_videoSink ? m_videoSink->frame() : QImage();
    QMetaObject::invokeMethod(
        m_session,
        [session = m_session, path, rotation] { session->startRecording(path, rotation); },
        Qt::QueuedConnection);
}

void CameraController::stopRecording() {
    QMetaObject::invokeMethod(m_session, &CameraSession::stopRecording, Qt::QueuedConnection);
}

void CameraController::onRecordingFinished(const QString &path, bool saved) {
    const QImage  poster     = std::exchange(m_recordingPoster, {});
    const QString posterPath = std::exchange(m_posterPath, {});
    if (!saved || !QFileInfo::exists(path))
        return;
    QPointer<CameraController> self(this);
    QThreadPool::globalInstance()->start([self, poster, posterPath, path] {
        if (!posterPath.isEmpty() && !poster.isNull())
            poster.scaled(512, 512, Qt::KeepAspectRatio, Qt::SmoothTransformation).save(posterPath);
        QMetaObject::invokeMethod(QCoreApplication::instance(), [self, path] {
            if (self)
                emit self->videoSaved(QUrl::fromLocalFile(path).toString());
        });
    });
}

bool CameraController::isRecording() const {
    return m_recording;
}

void CameraController::focusOnPoint(qreal x, qreal y) {
    if (!m_active || !focusSupported())
        return;
    if (m_session->focusOn(QPointF(x, y)))
        setFocusState(FocusSearching);
}

void CameraController::unlockFocus() {
    if (m_focusState != FocusUnlocked)
        m_session->focusContinuously();
    setFocusState(FocusUnlocked);
}

bool CameraController::focusSupported() const {
    return m_shown.autofocus;
}

CameraController::FocusState CameraController::focusState() const {
    return m_focusState;
}

void CameraController::setFocusState(FocusState state) {
    if (m_focusState == state)
        return;
    m_focusState = state;
    emit focusStateChanged();
}

QObject *CameraController::videoSink() const {
    return m_videoSink;
}

void CameraController::setVideoSink(QObject *sink) {
    auto *output = qobject_cast<SoftwareVideoOutput *>(sink);
    if (m_videoSink == output)
        return;
    m_videoSink = output;
    if (m_videoSink)
        m_videoSink->setZoom(m_zoomLevel);
    emit videoSinkChanged();
}

bool CameraController::isDiscovered() const {
    return m_discovered;
}

bool CameraController::isActive() const {
    return m_active;
}

int CameraController::cameraCount() const {
    return m_cameras.size();
}

QVariantList CameraController::cameras() const {
    QVariantList list;
    for (const CameraInfo &camera : m_cameras)
        list.append(QVariantMap{{"id", camera.id},
                                {"description", camera.id},
                                {"position", int(positionOf(camera))},
                                {"rotation", camera.rotation}});
    return list;
}

// The first camera on the back, else the first.
QString CameraController::defaultCameraId() const {
    for (const CameraInfo &camera : m_cameras) {
        if (positionOf(camera) == BackFace)
            return camera.id;
    }
    return m_cameras.isEmpty() ? QString() : m_cameras.first().id;
}

QString CameraController::cameraId() const {
    return m_discovered ? currentId() : m_cameraId;
}

void CameraController::setCameraId(const QString &id) {
    if (id == cameraId())
        return;
    m_cameraId = id;
    for (int i = 0; i < m_cameras.size(); ++i) {
        if (m_cameras.at(i).id == id)
            m_currentCameraIndex = i;
    }
    emit currentCameraIndexChanged();
    emit photoResolutionsChanged();
    if (!photoResolutions().contains(QVariant(m_photoResolution))) {
        m_photoResolution = QSize();
        emit photoResolutionChanged();
    }
    want();
}

QVariantList CameraController::previewResolutions() const {
    QVariantList list;
    if (m_currentCameraIndex < m_cameras.size()) {
        for (const QSize &size : m_cameras.at(m_currentCameraIndex).sizes)
            list.append(size);
    }
    return list;
}

QSize CameraController::viewfinderResolution() const {
    return m_viewfinderResolution;
}

void CameraController::setViewfinderResolution(const QSize &size) {
    if (m_viewfinderResolution == size)
        return;
    m_viewfinderResolution = size;
    want();
    emit viewfinderResolutionChanged();
}

// Digital: libcamera's software ISP has no ScalerCrop control. The viewfinder
// shows the middle of the frame, and the photo keeps it.
qreal CameraController::zoomLevel() const {
    return m_zoomLevel;
}

void CameraController::setZoomLevel(qreal level) {
    level = std::clamp(level, 1.0, kMaxZoom);
    if (qFuzzyCompare(m_zoomLevel, level))
        return;
    m_zoomLevel = level;
    if (m_videoSink)
        m_videoSink->setZoom(level);
    emit zoomLevelChanged();
}

qreal CameraController::maxZoom() const {
    return kMaxZoom;
}

int CameraController::flashMode() const {
    return m_flashMode;
}

void CameraController::setFlashMode(int mode) {
    if (m_flashMode == mode)
        return;
    m_flashMode = mode;
    followTorch();
    emit flashModeChanged();
}

bool CameraController::flashAvailable() const {
    return m_flashAvailable;
}

void CameraController::setTorch(bool on) {
    if (m_torchOn == on || !m_flashAvailable)
        return;
    m_torchOn         = on;
    QDBusMessage call = QDBusMessage::createMethodCall(kShell, kFlashlightPath, kFlashlight,
                                                       QStringLiteral("SetTorch"));
    call << on;
    QDBusConnection::sessionBus().asyncCall(call);
}

// The torch mode's light is on while the camera runs; a photo's flash lights
// it only around the photo.
void CameraController::followTorch() {
    if (m_still.first.isEmpty())
        setTorch(m_flashMode == kFlashTorch && m_active);
}

QVariantList CameraController::photoResolutions() const {
    return previewResolutions();
}

QSize CameraController::photoResolution() const {
    return m_photoResolution;
}

// An empty size takes photos at the viewfinder's.
void CameraController::setPhotoResolution(const QSize &size) {
    if (m_photoResolution == size ||
        (size.isValid() && !photoResolutions().contains(QVariant(size))))
        return;
    m_photoResolution = size;
    emit photoResolutionChanged();
}

// The photo as a JPEG stood upright, then mirrored for a front camera, as its
// viewfinder showed it: libjpeg-turbo turns the coded blocks
// (lossless), far quicker than turning 12 million pixels before encoding. A
// lossless turn needs whole 16-pixel blocks, so a few edge columns go.
static QByteArray encodePhoto(const QImage &image, int rotation, bool mirrored, bool square,
                              qreal zoom, QString *error) {
    int pixelFormat;
    switch (image.format()) {
        case QImage::Format_RGBA8888:
        case QImage::Format_RGBX8888: pixelFormat = TJPF_RGBX; break;
        case QImage::Format_ARGB32:
        case QImage::Format_RGB32: pixelFormat = TJPF_BGRX; break;
        default:
            return encodePhoto(image.convertToFormat(QImage::Format_RGB32), rotation, mirrored,
                               square, zoom, error);
    }
    // Whole 16-pixel blocks, so the turn below is lossless; a square from the
    // middle; the zoom's middle of that.
    const int    side   = int(std::min(image.width(), image.height()) / zoom) & ~15;
    const int    width  = square ? side : int(image.width() / zoom) & ~15;
    const int    height = square ? side : int(image.height() / zoom) & ~15;
    const uchar *top    = image.constBits() + (image.width() - width) / 2 * 4 +
        (image.height() - height) / 2 * image.bytesPerLine();

    tjhandle       encoder = tjInitCompress();
    unsigned char *jpeg    = nullptr;
    unsigned long  size    = 0;
    const bool     encoded = encoder &&
        tjCompress2(encoder, top, width, int(image.bytesPerLine()), height, pixelFormat, &jpeg,
                    &size, TJSAMP_420, 92, 0) == 0;
    if (!encoded)
        *error = QString::fromUtf8(tjGetErrorStr2(encoder));
    tjDestroy(encoder);
    if (!encoded) {
        tjFree(jpeg);
        return {};
    }

    rotation = ((rotation % 360) + 360) % 360;
    if (rotation == 0 && !mirrored) {
        QByteArray out(reinterpret_cast<const char *>(jpeg), qsizetype(size));
        tjFree(jpeg);
        return out;
    }
    tjtransform          turn{};
    static constexpr int turns[4][2] = {{TJXOP_NONE, TJXOP_HFLIP},
                                        {TJXOP_ROT90, TJXOP_TRANSPOSE},
                                        {TJXOP_ROT180, TJXOP_VFLIP},
                                        {TJXOP_ROT270, TJXOP_TRANSVERSE}};
    turn.op                          = turns[rotation / 90][mirrored];
    turn.options                     = TJXOPT_PERFECT;
    tjhandle       rotator           = tjInitTransform();
    unsigned char *turned            = nullptr;
    unsigned long  turnedSize        = 0;
    const bool     rotated =
        rotator && tjTransform(rotator, jpeg, size, 1, &turned, &turnedSize, &turn, 0) == 0;
    if (!rotated)
        *error = QString::fromUtf8(tjGetErrorStr2(rotator));
    tjDestroy(rotator);
    tjFree(jpeg);
    QByteArray out;
    if (rotated)
        out = QByteArray(reinterpret_cast<const char *>(turned), qsizetype(turnedSize));
    tjFree(turned);
    return out;
}

void CameraController::savePhoto(const StillPhoto &photo, const QString &fileName, int rotation) {
    QPointer<CameraController> self(this);
    const qint64               exposedAfter = m_photoClock.elapsed();
    const bool                 mirrored     = m_stillMirrored;
    const bool                 square       = m_squarePhotos;
    const qreal                zoom         = m_stillZoom;
    QThreadPool::globalInstance()->start([self, photo, fileName, rotation, mirrored, square, zoom,
                                          exposedAfter] {
        QElapsedTimer clock;
        clock.start();
        QString    error;
        QByteArray jpeg;
        if (const QImage image = photo(); image.isNull())
            error = QStringLiteral("Could not read the photo's frame");
        else
            jpeg = encodePhoto(image, rotation, mirrored, square, zoom, &error);
        // Under another name until whole: the camera roll shows the folder.
        const QString part = fileName + ".part";
        QFile         file(part);
        bool          saved = !jpeg.isEmpty() && file.open(QIODevice::WriteOnly) &&
            file.write(jpeg) == jpeg.size() && file.flush();
        file.close();
        if (saved)
            saved = QFile::rename(part, fileName);
        if (!saved) {
            QFile::remove(part);
            if (error.isEmpty())
                error = file.errorString();
        }
        const qint64 writtenIn = clock.elapsed();
        QMetaObject::invokeMethod(
            QCoreApplication::instance(), [self, saved, fileName, error, exposedAfter, writtenIn] {
                if (!self)
                    return;
                if (!saved) {
                    self->fail(error);
                    return;
                }
                qWarning().noquote()
                    << "[CameraController] Photo saved:" << fileName << "- exposed after"
                    << exposedAfter << "ms, written in" << writtenIn << "ms";
                emit self->photoSaved(QUrl::fromLocalFile(fileName).toString());
            });
    });
}

void CameraController::fail(const QString &message) {
    qWarning() << "[CameraController]" << message;
    emit errorOccurred(message);
}
