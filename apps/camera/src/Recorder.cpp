// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0
#include "Recorder.h"

#include <QDebug>
#include <algorithm>
#include <atomic>
#include <cerrno>
#include <cstring>
#include <fcntl.h>
#include <gst/app/gstappsrc.h>
#include <gst/gst.h>
#include <linux/videodev2.h>
#include <mutex>
#include <poll.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <thread>
#include <unistd.h>
#include <vector>

namespace {

    // The encoders Qt's recorder picked: openh264enc keeps up on the phone's CPU,
    // on four cores with a slice each. Under QP 24 its rate control overshoots on a
    // hardware ISP's whole frame in dim light (34 Mbit/s for 14 at 2048x1536) and
    // takes half again the CPU; on a smaller frame the floor starves still scenes.
    constexpr char kSoftwareVideo[] =
        "appsrc name=video is-live=true format=time max-buffers=4 leaky-type=downstream ! queue ! "
        "videoconvert ! openh264enc name=encoder rate-control=bitrate complexity=low%1 "
        "multi-thread=4 slice-mode=n-slices num-slices=4 ! h264parse ! ";
    // The hardware encoder's bitstream, pushed by HardwareEncoder.
    constexpr char kHardwareVideo[] =
        "appsrc name=video is-live=true format=time "
        "caps=video/x-h264,stream-format=byte-stream,alignment=au ! h264parse ! ";
    constexpr char kMux[] =
        "taginject name=orientation scope=stream ! queue ! mp4mux name=mux ! filesink name=file "
        "async=false "
        "pulsesrc name=audio ! queue ! audioconvert ! audioresample ! audio/x-raw,channels=2 ! "
        "fdkaacenc bitrate=128000 ! queue ! mux.";

    QByteArray softwarePipeline(bool qpFloor) {
        return (QString::fromLatin1(kSoftwareVideo).arg(qpFloor ? " qp-min=24" : "") +
                QLatin1String(kMux))
            .toLatin1();
    }

    // About 0.15 bits a pixel (14 Mbit/s at 2048x1536), never under 5 Mbit/s.
    int bitrate(const QSize &size) {
        return int(std::max(qint64(5000000), qint64(size.width()) * size.height() * 9 / 2));
    }

    int xioctl(int fd, unsigned long request, void *arg) {
        int ret;
        do
            ret = ioctl(fd, request, arg);
        while (ret < 0 && errno == EINTR);
        return ret;
    }

    bool hasFormat(int fd, v4l2_buf_type type, quint32 fourcc) {
        v4l2_fmtdesc desc{};
        desc.type = type;
        for (; xioctl(fd, VIDIOC_ENUM_FMT, &desc) == 0; ++desc.index) {
            if (desc.pixelformat == fourcc)
                return true;
        }
        return false;
    }

} // namespace

// A stateful V4L2 H.264 encoder: NV12 frames in, H.264 access units out to an
// appsrc, one frame in the encoder at a time per OUTPUT buffer.
class HardwareEncoder {
  public:
    static std::unique_ptr<HardwareEncoder> open(const QSize &size, GstElement *appsrc);
    ~HardwareEncoder();

    // Drops the frame when every buffer is still in the encoder.
    void push(const uchar *nv12, unsigned int stride, qint64 pts);
    // Encodes what was pushed and stops.
    void finish();

  private:
    struct Mapping {
        void  *data   = MAP_FAILED;
        size_t length = 0;
    };

    bool                 setup(const QSize &size);
    bool                 map(v4l2_buf_type type, std::vector<Mapping> &mappings);
    void                 read();

    int                  m_fd = -1;
    GstElement          *m_appsrc;
    QSize                m_size;
    unsigned int         m_bytesPerLine = 0;
    unsigned int         m_codedHeight  = 0;
    std::vector<Mapping> m_output, m_capture;
    std::vector<quint32> m_free;
    std::mutex           m_lock; // m_free
    std::thread          m_reader;
    std::atomic<bool>    m_stopping{false};

    explicit HardwareEncoder(GstElement *appsrc)
        : m_appsrc(appsrc) {}
};

std::unique_ptr<HardwareEncoder> HardwareEncoder::open(const QSize &size, GstElement *appsrc) {
    for (int i = 0; i < 64; ++i) {
        const QByteArray path = "/dev/video" + QByteArray::number(i);
        const int        fd   = ::open(path.constData(), O_RDWR | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0)
            continue;
        v4l2_capability cap{};
        const quint32   caps = xioctl(fd, VIDIOC_QUERYCAP, &cap) < 0 ? 0 :
            (cap.capabilities & V4L2_CAP_DEVICE_CAPS)                ? cap.device_caps :
                                                                       cap.capabilities;
        if ((caps & V4L2_CAP_VIDEO_M2M_MPLANE) && (caps & V4L2_CAP_STREAMING) &&
            hasFormat(fd, V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE, V4L2_PIX_FMT_H264) &&
            hasFormat(fd, V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE, V4L2_PIX_FMT_NV12)) {
            std::unique_ptr<HardwareEncoder> encoder(new HardwareEncoder(appsrc));
            encoder->m_fd = fd;
            if (encoder->setup(size))
                return encoder;
            qWarning() << "[Recorder]" << path << "does not encode" << size << errno;
            continue;
        }
        ::close(fd);
    }
    return nullptr;
}

bool HardwareEncoder::setup(const QSize &size) {
    m_size = size;

    v4l2_format format{};
    format.type                              = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
    format.fmt.pix_mp.width                  = quint32(size.width());
    format.fmt.pix_mp.height                 = quint32(size.height());
    format.fmt.pix_mp.pixelformat            = V4L2_PIX_FMT_H264;
    format.fmt.pix_mp.num_planes             = 1;
    format.fmt.pix_mp.plane_fmt[0].sizeimage = quint32(size.width() * size.height());
    if (xioctl(m_fd, VIDIOC_S_FMT, &format) < 0)
        return false;

    format                        = {};
    format.type                   = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
    format.fmt.pix_mp.width       = quint32(size.width());
    format.fmt.pix_mp.height      = quint32(size.height());
    format.fmt.pix_mp.pixelformat = V4L2_PIX_FMT_NV12;
    format.fmt.pix_mp.num_planes  = 1;
    if (xioctl(m_fd, VIDIOC_S_FMT, &format) < 0 ||
        format.fmt.pix_mp.pixelformat != V4L2_PIX_FMT_NV12 ||
        format.fmt.pix_mp.width < quint32(size.width()) ||
        format.fmt.pix_mp.height < quint32(size.height()))
        return false;
    m_bytesPerLine = format.fmt.pix_mp.plane_fmt[0].bytesperline;
    m_codedHeight  = format.fmt.pix_mp.height;

    // The picture is the frame, not the encoder's aligned buffer.
    v4l2_selection crop{};
    crop.type     = V4L2_BUF_TYPE_VIDEO_OUTPUT;
    crop.target   = V4L2_SEL_TGT_CROP;
    crop.r.width  = quint32(size.width());
    crop.r.height = quint32(size.height());
    xioctl(m_fd, VIDIOC_S_SELECTION, &crop);

    v4l2_streamparm parm{};
    parm.type                                 = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
    parm.parm.output.timeperframe.numerator   = 1;
    parm.parm.output.timeperframe.denominator = 30;
    xioctl(m_fd, VIDIOC_S_PARM, &parm);

    // One keyframe a second, its SPS and PPS in front of it, High profile at
    // the level the frame size needs.
    const int macroblocks = ((size.width() + 15) / 16) * ((size.height() + 15) / 16);
    const struct {
        quint32 id;
        int     value;
    } controls[] = {
        {V4L2_CID_MPEG_VIDEO_BITRATE, bitrate(size)},
        {V4L2_CID_MPEG_VIDEO_GOP_SIZE, 30},
        {V4L2_CID_MPEG_VIDEO_H264_I_PERIOD, 30},
        {V4L2_CID_MPEG_VIDEO_HEADER_MODE, V4L2_MPEG_VIDEO_HEADER_MODE_JOINED_WITH_1ST_FRAME},
        {V4L2_CID_MPEG_VIDEO_H264_PROFILE, V4L2_MPEG_VIDEO_H264_PROFILE_HIGH},
        {V4L2_CID_MPEG_VIDEO_H264_LEVEL,
         macroblocks > 8192 ? V4L2_MPEG_VIDEO_H264_LEVEL_5_0 : V4L2_MPEG_VIDEO_H264_LEVEL_4_0},
    };
    for (const auto &c : controls) {
        v4l2_control control{c.id, c.value};
        if (xioctl(m_fd, VIDIOC_S_CTRL, &control) < 0 && c.id == V4L2_CID_MPEG_VIDEO_H264_LEVEL)
            return false;
    }

    if (!map(V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE, m_output) ||
        !map(V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE, m_capture))
        return false;
    for (quint32 i = 0; i < m_capture.size(); ++i) {
        v4l2_plane  plane{};
        v4l2_buffer buffer{};
        buffer.type     = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        buffer.memory   = V4L2_MEMORY_MMAP;
        buffer.index    = i;
        buffer.m.planes = &plane;
        buffer.length   = 1;
        if (xioctl(m_fd, VIDIOC_QBUF, &buffer) < 0)
            return false;
    }
    for (quint32 i = 0; i < m_output.size(); ++i)
        m_free.push_back(i);
    int type = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
    if (xioctl(m_fd, VIDIOC_STREAMON, &type) < 0)
        return false;
    type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
    if (xioctl(m_fd, VIDIOC_STREAMON, &type) < 0)
        return false;
    m_reader = std::thread(&HardwareEncoder::read, this);
    return true;
}

bool HardwareEncoder::map(v4l2_buf_type type, std::vector<Mapping> &mappings) {
    v4l2_requestbuffers request{};
    request.count  = 4;
    request.type   = type;
    request.memory = V4L2_MEMORY_MMAP;
    if (xioctl(m_fd, VIDIOC_REQBUFS, &request) < 0 || request.count == 0)
        return false;
    mappings.resize(request.count);
    for (quint32 i = 0; i < request.count; ++i) {
        v4l2_plane  plane{};
        v4l2_buffer buffer{};
        buffer.type     = type;
        buffer.memory   = V4L2_MEMORY_MMAP;
        buffer.index    = i;
        buffer.m.planes = &plane;
        buffer.length   = 1;
        if (xioctl(m_fd, VIDIOC_QUERYBUF, &buffer) < 0)
            return false;
        mappings[i].length = plane.length;
        mappings[i].data   = mmap(nullptr, plane.length, PROT_READ | PROT_WRITE, MAP_SHARED, m_fd,
                                  plane.m.mem_offset);
        if (mappings[i].data == MAP_FAILED)
            return false;
    }
    return true;
}

HardwareEncoder::~HardwareEncoder() {
    m_stopping = true;
    if (m_reader.joinable())
        m_reader.join();
    for (auto *mappings : {&m_output, &m_capture}) {
        for (const Mapping &mapping : *mappings) {
            if (mapping.data != MAP_FAILED)
                munmap(mapping.data, mapping.length);
        }
    }
    if (m_fd >= 0)
        ::close(m_fd);
}

void HardwareEncoder::push(const uchar *nv12, unsigned int stride, qint64 pts) {
    std::lock_guard<std::mutex> locked(m_lock);
    // Take back the frames the encoder is done with.
    for (;;) {
        v4l2_plane  plane{};
        v4l2_buffer buffer{};
        buffer.type     = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
        buffer.memory   = V4L2_MEMORY_MMAP;
        buffer.m.planes = &plane;
        buffer.length   = 1;
        if (xioctl(m_fd, VIDIOC_DQBUF, &buffer) < 0)
            break;
        m_free.push_back(buffer.index);
    }
    if (m_free.empty())
        return;
    const quint32 index = m_free.back();
    m_free.pop_back();

    auto        *data  = static_cast<uchar *>(m_output[index].data);
    const size_t width = size_t(m_size.width()), height = size_t(m_size.height());
    for (size_t y = 0; y < height; ++y)
        memcpy(data + y * m_bytesPerLine, nv12 + y * stride, width);
    uchar *chroma = data + size_t(m_bytesPerLine) * m_codedHeight;
    for (size_t y = 0; y < height / 2; ++y)
        memcpy(chroma + y * m_bytesPerLine, nv12 + (height + y) * stride, width);

    v4l2_plane  plane{};
    v4l2_buffer buffer{};
    buffer.type              = V4L2_BUF_TYPE_VIDEO_OUTPUT_MPLANE;
    buffer.memory            = V4L2_MEMORY_MMAP;
    buffer.index             = index;
    buffer.m.planes          = &plane;
    buffer.length            = 1;
    plane.bytesused          = quint32(m_output[index].length);
    buffer.timestamp.tv_sec  = pts / 1000000000;
    buffer.timestamp.tv_usec = (pts % 1000000000) / 1000;
    if (xioctl(m_fd, VIDIOC_QBUF, &buffer) < 0)
        m_free.push_back(index);
}

// The encoder's thread: hands each access unit to the appsrc.
void HardwareEncoder::read() {
    int idle = 0;
    for (;;) {
        pollfd    ready{m_fd, POLLIN, 0};
        const int polled = poll(&ready, 1, 100);
        if (polled < 0 && errno != EINTR)
            break;
        if (polled <= 0 || !(ready.revents & POLLIN)) {
            // A stopped encoder that has sent nothing for a second is drained.
            if (m_stopping && ++idle > 10)
                break;
            continue;
        }
        idle = 0;
        v4l2_plane  plane{};
        v4l2_buffer buffer{};
        buffer.type     = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        buffer.memory   = V4L2_MEMORY_MMAP;
        buffer.m.planes = &plane;
        buffer.length   = 1;
        if (xioctl(m_fd, VIDIOC_DQBUF, &buffer) < 0) {
            if (errno == EAGAIN)
                continue;
            break;
        }
        if (plane.bytesused > 0) {
            GstBuffer *out = gst_buffer_new_memdup(
                static_cast<const uchar *>(m_capture[buffer.index].data) + plane.data_offset,
                plane.bytesused - plane.data_offset);
            GST_BUFFER_PTS(out) = GstClockTime(qint64(buffer.timestamp.tv_sec) * 1000000000 +
                                               qint64(buffer.timestamp.tv_usec) * 1000);
            GST_BUFFER_DTS(out) = GST_BUFFER_PTS(out);
            if (!(buffer.flags & V4L2_BUF_FLAG_KEYFRAME))
                GST_BUFFER_FLAG_SET(out, GST_BUFFER_FLAG_DELTA_UNIT);
            gst_app_src_push_buffer(GST_APP_SRC(m_appsrc), out);
        }
        if (buffer.flags & V4L2_BUF_FLAG_LAST)
            break;
        xioctl(m_fd, VIDIOC_QBUF, &buffer);
    }
}

void HardwareEncoder::finish() {
    v4l2_encoder_cmd command{};
    command.cmd = V4L2_ENC_CMD_STOP;
    xioctl(m_fd, VIDIOC_ENCODER_CMD, &command);
    m_stopping = true;
    if (m_reader.joinable())
        m_reader.join();
}

void Recorder::prepare() {
    if (!gst_is_initialized())
        gst_init(nullptr, nullptr);
    if (GstElement *pipeline = gst_parse_launch(softwarePipeline(false).constData(), nullptr))
        gst_object_unref(pipeline);
}

std::unique_ptr<Recorder> Recorder::start(const QString &path, const QSize &size,
                                          const char *format, int rotation, QString *error) {
    if (!gst_is_initialized())
        gst_init(nullptr, nullptr);
    const bool  nv12       = strcmp(format, "NV12") == 0;
    GError     *parseError = nullptr;
    GstElement *pipeline = gst_parse_launch(nv12 ? (QByteArray(kHardwareVideo) + kMux).constData() :
                                                   softwarePipeline(false).constData(),
                                            &parseError);
    if (parseError) {
        *error = QString::fromUtf8(parseError->message);
        g_error_free(parseError);
        if (pipeline)
            gst_object_unref(pipeline);
        return nullptr;
    }
    std::unique_ptr<Recorder> recorder(new Recorder);
    recorder->m_video = gst_bin_get_by_name(GST_BIN(pipeline), "video");
    if (nv12)
        recorder->m_hardware = HardwareEncoder::open(size, recorder->m_video);
    if (nv12 && !recorder->m_hardware) {
        // No encoder for the frame: openh264 on the CPU, its QP floored for a
        // whole frame's noise.
        gst_object_unref(recorder->m_video);
        gst_object_unref(pipeline);
        pipeline = gst_parse_launch(softwarePipeline(true).constData(), nullptr);
        if (!pipeline) {
            *error = QStringLiteral("Could not start recording");
            return nullptr;
        }
        recorder->m_video = gst_bin_get_by_name(GST_BIN(pipeline), "video");
    }
    recorder->m_pipeline = pipeline;
    recorder->m_audio    = gst_bin_get_by_name(GST_BIN(pipeline), "audio");
    recorder->m_size     = size;
    qWarning() << "[Recorder]" << size << format
               << (recorder->m_hardware ? "on the hardware encoder" : "on openh264");

    if (!recorder->m_hardware) {
        GstCaps *caps = gst_caps_new_simple(
            "video/x-raw", "format", G_TYPE_STRING, format, "width", G_TYPE_INT, size.width(),
            "height", G_TYPE_INT, size.height(), "framerate", GST_TYPE_FRACTION, 30, 1, nullptr);
        g_object_set(recorder->m_video, "caps", caps, nullptr);
        gst_caps_unref(caps);

        GstElement *encoder = gst_bin_get_by_name(GST_BIN(pipeline), "encoder");
        g_object_set(encoder, "bitrate", guint(bitrate(size)), nullptr);
        gst_object_unref(encoder);
    }

    GstElement *file = gst_bin_get_by_name(GST_BIN(pipeline), "file");
    g_object_set(file, "location", path.toUtf8().constData(), nullptr);
    gst_object_unref(file);

    rotation = ((rotation % 360) + 360) % 360;
    if (rotation != 0) {
        GstElement      *orientation = gst_bin_get_by_name(GST_BIN(pipeline), "orientation");
        const QByteArray tags        = "image-orientation=rotate-" + QByteArray::number(rotation);
        g_object_set(orientation, "tags", tags.constData(), nullptr);
        gst_object_unref(orientation);
    }

    // The frames carry libcamera's CLOCK_MONOTONIC timestamps, the system clock's.
    GstClock *clock = gst_system_clock_obtain();
    gst_pipeline_use_clock(GST_PIPELINE(pipeline), clock);
    gst_object_unref(clock);

    if (gst_element_set_state(pipeline, GST_STATE_PLAYING) == GST_STATE_CHANGE_FAILURE ||
        gst_element_get_state(pipeline, nullptr, nullptr, 3 * GST_SECOND) ==
            GST_STATE_CHANGE_FAILURE) {
        *error = QStringLiteral("Could not start recording");
        return nullptr;
    }
    recorder->m_base = qint64(gst_element_get_base_time(pipeline));
    return recorder;
}

Recorder::~Recorder() {
    m_hardware.reset();
    gst_element_set_state(m_pipeline, GST_STATE_NULL);
    gst_object_unref(m_video);
    gst_object_unref(m_audio);
    gst_object_unref(m_pipeline);
}

void Recorder::push(const QImage &frame, qint64 timestamp) {
    if (timestamp < m_base)
        return;
    // The frame's pixels, held until the encoder is done with them.
    auto      *held   = new QImage(frame);
    GstBuffer *buffer = gst_buffer_new_wrapped_full(
        GST_MEMORY_FLAG_READONLY, const_cast<uchar *>(held->constBits()), held->sizeInBytes(), 0,
        held->sizeInBytes(), held, [](gpointer image) { delete static_cast<QImage *>(image); });
    GST_BUFFER_PTS(buffer) = GstClockTime(timestamp - m_base);
    gst_app_src_push_buffer(GST_APP_SRC(m_video), buffer);
}

void Recorder::push(const uchar *nv12, unsigned int stride, qint64 timestamp) {
    if (timestamp < m_base)
        return;
    if (m_hardware) {
        m_hardware->push(nv12, stride, timestamp - m_base);
        return;
    }
    const size_t width = size_t(m_size.width()), rows = size_t(m_size.height()) * 3 / 2;
    GstBuffer   *buffer = gst_buffer_new_allocate(nullptr, width * rows, nullptr);
    GstMapInfo   map;
    gst_buffer_map(buffer, &map, GST_MAP_WRITE);
    for (size_t y = 0; y < rows; ++y)
        memcpy(map.data + y * width, nv12 + y * stride, width);
    gst_buffer_unmap(buffer, &map);
    GST_BUFFER_PTS(buffer) = GstClockTime(timestamp - m_base);
    gst_app_src_push_buffer(GST_APP_SRC(m_video), buffer);
}

bool Recorder::finish(QString *error) {
    if (m_hardware)
        m_hardware->finish();
    gst_app_src_end_of_stream(GST_APP_SRC(m_video));
    gst_element_send_event(m_audio, gst_event_new_eos());
    GstBus     *bus     = gst_element_get_bus(m_pipeline);
    GstMessage *message = gst_bus_timed_pop_filtered(
        bus, 10 * GST_SECOND, GstMessageType(GST_MESSAGE_EOS | GST_MESSAGE_ERROR));
    gst_object_unref(bus);
    const bool saved = message && GST_MESSAGE_TYPE(message) == GST_MESSAGE_EOS;
    if (!message) {
        *error = QStringLiteral("The recording did not finish");
    } else if (!saved) {
        GError *gerror = nullptr;
        gst_message_parse_error(message, &gerror, nullptr);
        *error = QString::fromUtf8(gerror->message);
        g_error_free(gerror);
    }
    if (message)
        gst_message_unref(message);
    gst_element_set_state(m_pipeline, GST_STATE_NULL);
    return saved;
}
