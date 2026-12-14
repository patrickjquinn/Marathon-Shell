#include "trackpadinput.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QGuiApplication>
#include <QStandardPaths>
#include <QInputMethodQueryEvent>
#include <QPointingDevice>
#include <QSocketNotifier>
#include <QTimer>
#include <QWindow>
#include <qpa/qwindowsysteminterface.h>

#include <cmath>
#include <fcntl.h>
#include <linux/input.h>
#include <sys/ioctl.h>
#include <unistd.h>

namespace {
    // Mouse: px per count, from precise when slow to quick when fast. Speed
    // is in counts per 8 ms, about one report of the 129 Hz sensor.
    constexpr qreal kSlowGain  = 0.7;
    constexpr qreal kGainSlope = 0.35;
    constexpr qreal kMaxSpeed  = 10.0;
    // WaylandCompositor::TrackpadFocus.
    constexpr int kFocusShell   = 0;
    constexpr int kFocusAndroid = 1;
    // Gesture: counts per caret step (scrolling is TrackpadGesture's).
    constexpr qreal kCaretStep = 10.0;
    // A flick moves on with the display.
    constexpr int kFrameMs = 16;
    // How long after its last report the trackpad still counts as in use.
    constexpr int kActiveMs = 500;
    // Counts along one axis that make a stroke, and the pause that ends one:
    // a long swipe is one stroke; the same direction again needs a pause.
    constexpr qreal  kStrokeCounts  = 40.0;
    constexpr qint64 kStrokePauseMs = 200;

    bool             isTrackpad(int fd) {
        char name[128] = {};
        if (ioctl(fd, EVIOCGNAME(sizeof(name) - 1), name) < 0)
            return false;
        unsigned long rel = 0;
        if (ioctl(fd, EVIOCGBIT(EV_REL, sizeof(rel)), &rel) < 0)
            return false;
        return QByteArray(name).contains("trackpad") && (rel & (1UL << REL_X));
    }
} // namespace

TrackpadInput::TrackpadInput(QObject *parent)
    : QObject(parent) {
    m_clock.start();
    m_device =
        new QPointingDevice(QStringLiteral("BBQX0 trackpad"), 0x7470,
                            QInputDevice::DeviceType::Mouse, QPointingDevice::PointerType::Generic,
                            QInputDevice::Capability::Position | QInputDevice::Capability::Scroll,
                            1, 1, QString(), QPointingDeviceUniqueId(), this);
    QWindowSystemInterface::registerInputDevice(m_device);
    m_idle = new QTimer(this);
    m_idle->setSingleShot(true);
    m_idle->setInterval(kActiveMs);
    connect(m_idle, &QTimer::timeout, this, [this] {
        m_active = false;
        emit activeChanged();
    });
    m_frame = new QTimer(this);
    m_frame->setInterval(kFrameMs);
    m_frame->setTimerType(Qt::PreciseTimer);
    connect(m_frame, &QTimer::timeout, this, &TrackpadInput::frame);
    loadTuning();
    open();
}

// A file of `name = value` lines in the config folder overrides the swipe's
// tuning, read again when it changes, so the feel can be tried out on the
// phone itself. Without it the built-in values hold.
void TrackpadInput::loadTuning() {
    const QString path = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) +
                         QStringLiteral("/marathon/trackpad.conf");
    if (!m_watcher) {
        m_watcher = new QFileSystemWatcher(this);
        connect(m_watcher, &QFileSystemWatcher::fileChanged, this, &TrackpadInput::loadTuning);
        connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, &TrackpadInput::loadTuning);
        m_watcher->addPath(QFileInfo(path).absolutePath());
    }
    if (QFile::exists(path) && !m_watcher->files().contains(path))
        m_watcher->addPath(path);
    TrackpadGesture::Tuning tuning;
    QFile                   file(path);
    m_log.reset();
    if (file.open(QIODevice::ReadOnly)) {
        const QHash<QByteArray, double *> fields = {
            {"endMs", &tuning.endMs},
            {"lockCounts", &tuning.lockCounts},
            {"lockRatio", &tuning.lockRatio},
            {"backtrackCounts", &tuning.backtrackCounts},
            {"slowGain", &tuning.slowGain},
            {"gainSlope", &tuning.gainSlope},
            {"fastSpeed", &tuning.fastSpeed},
            {"flingMinVelocity", &tuning.flingMinVelocity},
            {"flingMinTravel", &tuning.flingMinTravel},
            {"flingBoost", &tuning.flingBoost},
            {"maxFling", &tuning.maxFling},
            {"flingTauMs", &tuning.flingTauMs},
            {"flingStop", &tuning.flingStop},
            {"velocityWindowMs", &tuning.velocityWindowMs},
            {"stepCounts", &tuning.stepCounts},
            {"fastStepCounts", &tuning.fastStepCounts},
            {"fastStepSpeed", &tuning.fastStepSpeed},
        };
        while (!file.atEnd()) {
            const QList<QByteArray> parts = file.readLine().split('=');
            if (parts.size() != 2)
                continue;
            bool         ok    = false;
            const double value = parts[1].trimmed().toDouble(&ok);
            // `record = 1`: each report, as "ms dx dy", into
            // $XDG_RUNTIME_DIR/trackpad.log, to tune from real swipes.
            if (parts[0].trimmed() == "record" && ok && value != 0) {
                m_log = std::make_unique<QFile>(
                    QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) +
                    QStringLiteral("/trackpad.log"));
                if (!m_log->open(QIODevice::Append | QIODevice::Text))
                    m_log.reset();
            }
            if (double *field = fields.value(parts[0].trimmed()); field && ok)
                *field = value;
        }
    }
    // Settings > Trackpad's speed scales how far a swipe goes and how soon a
    // selection steps, around the tuning above.
    static const double kSpeedScale[] = {0.6, 0.8, 1.0, 1.25, 1.55};
    const double        scale         = kSpeedScale[qBound(1, m_speed, 5) - 1];
    tuning.slowGain *= scale;
    tuning.gainSlope *= scale;
    tuning.stepCounts /= scale;
    tuning.fastStepCounts /= scale;
    m_gesture.tuning() = tuning;
    m_stepper.tuning() = tuning;
}

void TrackpadInput::setSpeed(int speed) {
    speed = qBound(1, speed, 5);
    if (m_speed == speed)
        return;
    m_speed = speed;
    loadTuning();
    emit speedChanged();
}

void TrackpadInput::setNavigation(bool on) {
    if (m_navigation == on)
        return;
    m_navigation = on;
    stopGestures();
    emit navigationChanged();
}

// A swipe under way ends where it is: its scroll stops, its steps reset.
void TrackpadInput::stopGestures() {
    scroll(m_gesture.stop());
    m_stepper.stop();
    m_frame->stop();
}

TrackpadInput::~TrackpadInput() {
    if (m_fd >= 0) {
        ioctl(m_fd, EVIOCGRAB, 0);
        ::close(m_fd);
    }
}

void TrackpadInput::setMode(const QString &mode) {
    if (m_mode == mode)
        return;
    m_mode  = mode;
    m_carry = m_steps = QPointF();
    stopGestures();
    emit modeChanged();
}

void TrackpadInput::setCompositor(QObject *compositor) {
    if (m_compositor == compositor)
        return;
    m_compositor = compositor;
    emit compositorChanged();
}

// The keyboard's driver can load after the shell: look again for a minute.
void TrackpadInput::open() {
    const QStringList nodes =
        QDir(QStringLiteral("/dev/input")).entryList({QStringLiteral("event*")}, QDir::System);
    for (const QString &node : nodes) {
        const QByteArray path = QByteArrayLiteral("/dev/input/") + node.toLocal8Bit();
        const int        fd   = ::open(path.constData(), O_RDONLY | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0)
            continue;
        // Grabbed, so libinput no longer moves Qt's pointer with it.
        if (isTrackpad(fd) && ioctl(fd, EVIOCGRAB, 1) == 0) {
            m_fd       = fd;
            m_notifier = new QSocketNotifier(fd, QSocketNotifier::Read, this);
            connect(m_notifier, &QSocketNotifier::activated, this, &TrackpadInput::readEvents);
            emit availableChanged();
            return;
        }
        ::close(fd);
    }
    static int tries = 0;
    if (++tries < 30)
        QTimer::singleShot(2000, this, &TrackpadInput::open);
}

void TrackpadInput::readEvents() {
    input_event   events[64];
    const ssize_t n = ::read(m_fd, events, sizeof(events));
    if (n < 0) {
        if (errno == EAGAIN)
            return;
        delete m_notifier;
        m_notifier = nullptr;
        ::close(m_fd);
        m_fd = -1;
        emit availableChanged();
        QTimer::singleShot(2000, this, &TrackpadInput::open);
        return;
    }
    for (ssize_t i = 0; i < n / ssize_t(sizeof(input_event)); ++i) {
        const input_event &e = events[i];
        // Movement, not the press: a press with nothing selected only shows
        // the selection.
        if (e.type == EV_REL) {
            m_idle->start();
            if (!m_active) {
                m_active = true;
                emit activeChanged();
            }
        }
        if (e.type == EV_REL && e.code == REL_X) {
            m_frameDx += e.value;
        } else if (e.type == EV_REL && e.code == REL_Y) {
            m_frameDy += e.value;
        } else if (e.type == EV_KEY && e.code == BTN_LEFT && e.value != 2) {
            button(e.value == 1);
        } else if (e.type == EV_SYN && e.code == SYN_REPORT && (m_frameDx || m_frameDy)) {
            const qint64 now = m_clock.elapsed();
            if (m_log) {
                m_log->write(QByteArray::number(now) + ' ' + QByteArray::number(m_frameDx) + ' ' +
                             QByteArray::number(m_frameDy) + '\n');
                m_log->flush();
            }
            motion(m_frameDx, m_frameDy, now - m_lastFrameMs);
            m_lastFrameMs = now;
            m_frameDx = m_frameDy = 0;
        }
    }
}

void TrackpadInput::setStrokes(bool on) {
    if (m_strokes == on)
        return;
    m_strokes      = on;
    m_strokeTravel = QPointF();
    m_lastStroke   = QChar();
    emit strokesChanged();
}

void TrackpadInput::strokeMotion(int dx, int dy, qint64 dtMs) {
    if (dtMs > kStrokePauseMs) {
        m_strokeTravel = QPointF();
        m_lastStroke   = QChar();
    }
    m_strokeTravel += QPointF(dx, dy);
    const qreal x = m_strokeTravel.x(), y = m_strokeTravel.y();
    if (qMax(std::abs(x), std::abs(y)) < kStrokeCounts)
        return;
    const QChar direction =
        std::abs(x) >= std::abs(y) ? QChar(x > 0 ? 'R' : 'L') : QChar(y > 0 ? 'D' : 'U');
    m_strokeTravel = QPointF();
    if (direction == m_lastStroke)
        return;
    m_lastStroke = direction;
    emit stroke(QString(direction));
}

void TrackpadInput::motion(int dx, int dy, qint64 dtMs) {
    if (m_strokes)
        strokeMotion(dx, dy, dtMs);
    else if (m_mode == QLatin1String("mouse"))
        moveMouse(dx, dy, dtMs);
    else
        gesture(dx, dy);
}

QWindow *TrackpadInput::window() const {
    if (QWindow *focus = QGuiApplication::focusWindow())
        return focus;
    const auto windows = QGuiApplication::topLevelWindows();
    return windows.isEmpty() ? nullptr : windows.first();
}

void TrackpadInput::moveMouse(int dx, int dy, qint64 dtMs) {
    QWindow *w = window();
    if (!w)
        return;
    if (m_pos.isNull())
        m_pos = QPointF(w->width() / 2.0, w->height() / 2.0);
    // A pause starts a new movement at the slow, precise gain.
    const qreal ms    = dtMs > 100 ? 8.0 : qMax<qreal>(dtMs, 4.0);
    const qreal speed = std::hypot(dx, dy) * 8.0 / ms;
    const qreal gain  = kSlowGain + kGainSlope * qBound<qreal>(0.0, speed - 1.0, kMaxSpeed);
    m_carry += QPointF(dx, dy) * gain;
    const QPointF step(std::trunc(m_carry.x()), std::trunc(m_carry.y()));
    m_carry -= step;
    if (step.isNull())
        return;
    m_pos.setX(qBound<qreal>(0, m_pos.x() + step.x(), w->width() - 1));
    m_pos.setY(qBound<qreal>(0, m_pos.y() + step.y(), w->height() - 1));
    QWindowSystemInterface::handleMouseEvent(w, ulong(m_clock.elapsed()), m_device, m_pos,
                                             w->mapToGlobal(m_pos), m_buttons, Qt::NoButton,
                                             QEvent::MouseMove);
}

bool TrackpadInput::typing() const {
    QObject *focus = QGuiApplication::focusObject();
    if (!focus)
        return false;
    QInputMethodQueryEvent query(Qt::ImEnabled);
    QCoreApplication::sendEvent(focus, &query);
    if (query.value(Qt::ImEnabled).toBool())
        return true;
    bool enabled = false;
    if (m_compositor)
        QMetaObject::invokeMethod(m_compositor, "focusedTextInputEnabled", Qt::DirectConnection,
                                  Q_RETURN_ARG(bool, enabled));
    return enabled;
}

// What has focus, as the compositor sees it (TrackpadFocus).
int TrackpadInput::focus() const {
    int focus = 0; // the shell's own screen
    if (m_compositor)
        QMetaObject::invokeMethod(m_compositor, "trackpadFocus", Qt::DirectConnection,
                                  Q_RETURN_ARG(int, focus));
    return focus;
}

// A step goes to what is in front, which decides what it moves: the
// shell's own screen, an Android window as its arrow pad, else the app in
// front (appStep, through Tasks to its runner).
void TrackpadInput::deliverStep(int focus, int dx, int dy) {
    if (focus == kFocusShell && m_navigation) {
        emit step(dx, dy);
    } else if (focus == kFocusAndroid && m_androidArrows) {
        if (dy)
            key(dy > 0 ? Qt::Key_Down : Qt::Key_Up, dy > 0 ? KEY_DOWN : KEY_UP);
        else
            key(dx > 0 ? Qt::Key_Right : Qt::Key_Left, dx > 0 ? KEY_RIGHT : KEY_LEFT);
    } else {
        emit appStep(dx, dy);
    }
}

void TrackpadInput::gesture(int dx, int dy) {
    QWindow *w = window();
    if (!w)
        return;
    const qint64 now = m_clock.elapsed();
    if (typing()) {
        stopGestures();
        m_steps += QPointF(dx, dy);
        while (qMax(std::abs(m_steps.x()), std::abs(m_steps.y())) >= kCaretStep) {
            if (std::abs(m_steps.x()) >= std::abs(m_steps.y())) {
                const bool right = m_steps.x() > 0;
                key(right ? Qt::Key_Right : Qt::Key_Left, right ? KEY_RIGHT : KEY_LEFT);
                m_steps.rx() -= right ? kCaretStep : -kCaretStep;
            } else {
                const bool down = m_steps.y() > 0;
                key(down ? Qt::Key_Down : Qt::Key_Up, down ? KEY_DOWN : KEY_UP);
                m_steps.ry() -= down ? kCaretStep : -kCaretStep;
            }
        }
        return;
    }
    m_steps = QPointF();
    // The same reports read twice: as steps, and as the distance, which
    // scrolls unless the steps alone move what has focus.
    const int focus = this->focus();
    for (const TrackpadGesture::Step &s : m_stepper.navigate(dx, dy, now))
        deliverStep(focus, s.dx, s.dy);
    const bool stepsOnly = (focus == kFocusShell && m_navigation) ||
        (focus == kFocusAndroid && m_androidArrows);
    if (!stepsOnly)
        scroll(m_gesture.scroll(dx, dy, now));
    if (!m_frame->isActive())
        m_frame->start();
}

// Between reports: a swipe's end, a flick's next move.
void TrackpadInput::frame() {
    const qint64 now = m_clock.elapsed();
    scroll(m_gesture.tick(now));
    m_stepper.tick(now);
    if (!m_gesture.busy() && !m_stepper.busy())
        m_frame->stop();
}

// As a touchpad scrolls, in phases, so a list follows the swipe exactly and
// settles where it ends; the flick's moves are more of the same swipe.
void TrackpadInput::scroll(const std::vector<TrackpadGesture::Scroll> &scrolls) {
    QWindow *w = window();
    if (!w)
        return;
    const QPointF centre(w->width() / 2.0, w->height() / 2.0);
    const qreal   sign = m_naturalScroll ? 1 : -1;
    for (const TrackpadGesture::Scroll &s : scrolls) {
        const QPoint    pixels(qRound(s.dx * sign), qRound(s.dy * sign));
        Qt::ScrollPhase phase = Qt::ScrollUpdate;
        if (s.phase == TrackpadGesture::Phase::Begin)
            phase = Qt::ScrollBegin;
        else if (s.phase == TrackpadGesture::Phase::End)
            phase = Qt::ScrollEnd;
        QWindowSystemInterface::handleWheelEvent(w, ulong(m_clock.elapsed()), m_device, centre,
                                                 w->mapToGlobal(centre), pixels, pixels * 12,
                                                 Qt::NoModifier, phase,
                                                 Qt::MouseEventSynthesizedBySystem);
    }
}

void TrackpadInput::button(bool pressed) {
    if (m_strokes) {
        if (pressed)
            emit strokeSubmit();
        return;
    }
    QWindow *w = window();
    if (!w)
        return;
    if (m_mode != QLatin1String("mouse")) {
        if (pressed) {
            stopGestures();
            if (m_navigation && focus() == kFocusShell)
                emit activated();
            else
                key(Qt::Key_Return, KEY_ENTER);
        }
        return;
    }
    m_buttons.setFlag(Qt::LeftButton, pressed);
    if (m_pos.isNull())
        m_pos = QPointF(w->width() / 2.0, w->height() / 2.0);
    QWindowSystemInterface::handleMouseEvent(
        w, ulong(m_clock.elapsed()), m_device, m_pos, w->mapToGlobal(m_pos), m_buttons,
        Qt::LeftButton, pressed ? QEvent::MouseButtonPress : QEvent::MouseButtonRelease);
}

// With the evdev code (+8, as xkb counts), which Wayland clients receive.
void TrackpadInput::key(int qtKey, int evdevCode) {
    QWindow *w = window();
    if (!w)
        return;
    const QString text = qtKey == Qt::Key_Return ? QStringLiteral("\r") : QString();
    QWindowSystemInterface::handleExtendedKeyEvent(w, QEvent::KeyPress, qtKey, Qt::NoModifier,
                                                   quint32(evdevCode + 8), 0, 0, text);
    QWindowSystemInterface::handleExtendedKeyEvent(w, QEvent::KeyRelease, qtKey, Qt::NoModifier,
                                                   quint32(evdevCode + 8), 0, 0, text);
}
