// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <QElapsedTimer>
#include <QImage>
#include <QList>
#include <QMutex>
#include <QObject>
#include <QPointF>
#include <QSize>
#include <QString>
#include <array>
#include <atomic>
#include <functional>
#include <map>
#include <memory>
#include <vector>

// libcamera's Signal has members named after Qt's emit and slots macros.
#pragma push_macro("emit")
#pragma push_macro("slots")
#undef emit
#undef slots
#include <libcamera/camera.h>
#include <libcamera/camera_manager.h>
#include <libcamera/control_ids.h>
#include <libcamera/controls.h>
#include <libcamera/formats.h>
#include <libcamera/framebuffer_allocator.h>
#include <libcamera/geometry.h>
#include <libcamera/property_ids.h>
#include <libcamera/request.h>
#include <libcamera/stream.h>
#pragma pop_macro("slots")
#pragma pop_macro("emit")

// A camera as libcamera names it, with the frame sizes it makes.
class Recorder;

struct CameraInfo {
    QString id;
    // Largest first.
    QList<QSize> sizes;
    // libcamera's Location and Rotation properties; -1 without a Location.
    int location = -1;
    int rotation = 0;
    // The sensor's pixel array, in pixels.
    qint64 pixels = 0;
};

// What a viewfinder stream shows, from its start on.
struct StreamInfo {
    QString cameraId;
    // Clockwise degrees that stand its frames upright, as configured.
    int  rotation  = 0;
    bool autofocus = false;
    // ExposureValue, and holding the exposure.
    bool exposureValue = false;
    bool exposureLock  = false;
};

// Makes a photo's picture from what the camera gave, upright or not, null on
// failure. Slow: a burst is merged. Any thread, once.
using StillPhoto = std::function<QImage()>;

// libcamera, driven from the thread this object lives on: everything that
// waits for the camera (start, stop, configure) runs there. Frames arrive on
// libcamera's own thread.
class CameraSession : public QObject {
    Q_OBJECT

  public:
    struct Wanted {
        QString cameraId;
        // Invalid: libcamera's choice.
        QSize size;
        bool  streaming = false;
    };

    CameraSession();
    ~CameraSession() override;

    // These from any thread.
    void want(const Wanted &wanted);
    // A point of the frame, 0..1 each way: focus there once and hold.
    bool focusOn(const QPointF &point);
    void focusContinuously();
    // Exposure compensation in stops, on top of the automatic exposure.
    void setExposureValue(float ev);
    // Holds the exposure and gain where they are, or lets them follow the scene.
    void holdExposure(bool hold);
    // The viewfinder's last exposure time times its analogue gain, in µs.
    double exposure() const;
    // The newest viewfinder frame, once; null if it was taken already. stream:
    // the viewfinderStarted() it belongs to.
    QImage takeFrame(int *stream);

    // On the session's thread. hardwareIsp: the SoC's ISP takes the cameras
    // its pipeline handler matches; a failure on it falls back to the
    // software ISP.
    void discover(bool hardwareIsp);
    void takeStill(const QSize &size);
    // rotation: clockwise degrees that stand the video upright.
    void startRecording(const QString &path, int rotation);
    void stopRecording();
    // Closes the camera and libcamera; want() opens them again.
    void release();

  signals:
    void discovered(const QList<CameraInfo> &cameras);
    // Before the stream's first frame.
    void viewfinderStarted(int stream, const StreamInfo &info);
    void streamingChanged(bool streaming);
    void frameReady();
    // The photo is exposed; it holds its buffers.
    void stillCaptured(const StillPhoto &photo);
    // The viewfinder runs again, or will not.
    void stillFinished();
    // The scan a focusOn() started has ended.
    void focusFinished(bool focused);
    void recordingChanged(bool recording);
    void recordingFinished(const QString &path, bool saved);
    void error(const QString &message);

  private:
    struct Mapping {
        const uchar *data;
        size_t       length;
        int          fd;
    };

    bool                                            startManager();
    void                                            fail(const QString &message);
    void                                            reconcile();
    bool                                            open(const QString &id);
    void                                            close();
    bool                                            configureViewfinder(const QSize &size);
    bool                                            startViewfinder();
    void                                            stopCamera();
    void                                            finishStill();
    void                                            finishRecording();
    void                                            requestCompleted(libcamera::Request *request);
    QImage                                          copyFrame(const libcamera::FrameBuffer *buffer);
    bool                                            settled(const libcamera::ControlList &metadata);
    void                                            addControls(libcamera::Request *request);

    std::unique_ptr<libcamera::CameraManager>       m_manager;
    std::shared_ptr<libcamera::Camera>              m_camera;
    QString                                         m_cameraId;
    std::unique_ptr<libcamera::CameraConfiguration> m_config;
    QSize                                           m_size;
    // The camera runs m_config, not a photo's.
    bool                                              m_configured = false;
    std::unique_ptr<libcamera::FrameBufferAllocator>  m_allocator;
    std::vector<std::unique_ptr<libcamera::Request>>  m_requests;
    std::map<const libcamera::FrameBuffer *, Mapping> m_mappings;
    QSize                                             m_frameSize;
    unsigned int                                      m_stride   = 0;
    int                                               m_rotation = 0;
    bool                                              m_nv12     = false;
    std::atomic<bool>                                 m_streaming{false};
    // Counts viewfinder starts; frames carry the one they came from.
    std::atomic<int> m_stream{0};
    QElapsedTimer    m_startClock;
    // A camera just opened: its frames until its exposure settles (-1: settled),
    // and the last frame's exposure and red and blue gains.
    int                   m_settleFrames = -1;
    std::atomic<double>   m_exposure{0};
    double                m_settleExposure = 0;
    std::array<double, 2> m_settleGains{};
    std::atomic<bool>     m_firstFrame{false};
    bool                  m_hardwareIsp = false;

    // Frames handed out are only reused once nobody holds them.
    std::vector<QImage> m_pool;
    QMutex              m_frameLock;
    QImage              m_frame;
    int                 m_frameStream = 0;
    std::atomic<bool>   m_framePosted{false};

    QMutex              m_wantLock;
    Wanted              m_wanted;
    std::atomic<bool>   m_reconcilePosted{false};

    // A photo: its buffers, and the frames left until its own.
    std::shared_ptr<libcamera::FrameBufferAllocator> m_stillAllocator;
    std::vector<std::unique_ptr<libcamera::Request>> m_stillRequests;
    std::atomic<int>                                 m_stillFrames{0};
    bool                                             m_stillFirst = false;
    // The burst's frames, less its first.
    std::vector<const libcamera::FrameBuffer *> m_stillBuffers;
    bool                                        m_stillActive = false;

    // Controls for the next request; the sticky ones also follow a reconfigure.
    QMutex                 m_controlLock;
    libcamera::ControlList m_controls;
    libcamera::ControlList m_sticky;
    libcamera::Rectangle   m_scalerCrop;
    float                  m_lensPosition = -1;
    std::atomic<bool>      m_hasAutofocus{false};
    std::atomic<bool>      m_hasExposureValue{false};
    std::atomic<bool>      m_hasExposureModes{false};
    // The request carrying a focus trigger, until it completes; then the scan's end is awaited.
    libcamera::Request       *m_triggerRequest = nullptr;
    bool                      m_scanning       = false;

    QMutex                    m_recorderLock;
    std::unique_ptr<Recorder> m_recorder;
    bool                      m_recordingSensorFrames = false;
    QString                   m_recordingPath;
    bool                      m_recorderPrepared = false;
};
