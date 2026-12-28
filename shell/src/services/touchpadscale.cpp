#include "touchpadscale.h"

#include <QCoreApplication>
#include <QGuiApplication>
#include <QInputMethodQueryEvent>
#include <QPointingDevice>
#include <QLineF>
#include <QTouchEvent>
#include <QWindow>
#include <qpa/qwindowsysteminterface.h>

#include <cmath>

namespace {
    // The P26 keyboard touchpad's sensor range (rmi4 f12: touchscreen-size-x/y
    // in the board DT: 3232 x 906 counts over the 80 x 22 mm strip).
    // evdevtouch maps that range onto the whole 1440 x 1440 panel, stretching
    // Y 3.6x more than X; travel is converted back to counts so both axes
    // move the pointer at the same speed (isotropic).
    constexpr qreal kCountsX = 3232.0;
    constexpr qreal kCountsY = 906.0;
    // Pointer pixels per raw count (same on both axes). The first version
    // used 20% of the stretched scene delta, i.e. ~0.09 px/count on X and
    // ~0.32 on Y; halved and made isotropic again.
    constexpr qreal kPixelsPerCount = 0.05;
    // The keyboard-face touchpad is off; set true to bring the relative
    // pointer back.
    constexpr bool kTouchpadEnabled = false;
    // EVIOCGNAME of the keyboard-face touchpad (Passport: Synaptics DSX on
    // i2c6 @ 0x20, rmi4 f12). evdevtouch names its QPointingDevice after the
    // device, plus " (Finger)" for a type-B (MT slot) sensor.
    constexpr char kKeyboardTouchpad[] = "Synaptics 57782-013";
    // A touch that stayed this close to where it landed and lifted quickly is
    // a tap (a click); farther or slower is a drag (pointer only).
    constexpr qreal kTapSlop   = 24.0;
    constexpr qint64 kTapMaxMs = 350;
} // namespace

KeyboardTouchpad::KeyboardTouchpad(QWindow *window, std::function<bool()> typingProbe)
    : QObject(window)
    , m_window(window)
    , m_typingProbe(std::move(typingProbe)) {
    m_clock.start();
    // The pointer this touchpad moves: a Mouse device of its own, so the
    // shell's CursorManager shows the cursor and Wayland clients see
    // wl_pointer motion (the same device shape TrackpadInput uses for the
    // Q25's trackpad).
    m_device = new QPointingDevice(QStringLiteral("P26 keyboard touchpad"), 0x7470,
                                   QInputDevice::DeviceType::Mouse,
                                   QPointingDevice::PointerType::Generic,
                                   QInputDevice::Capability::Position, 1, 1, QString(),
                                   QPointingDeviceUniqueId(), this);
    QWindowSystemInterface::registerInputDevice(m_device);
    window->installEventFilter(this);
}

bool KeyboardTouchpad::isKeyboardTouchpad(const QPointingDevice *device) {
    return device && device->name().startsWith(QLatin1String(kKeyboardTouchpad));
}

bool KeyboardTouchpad::typing() const {
    QObject *focus = QGuiApplication::focusObject();
    if (!focus)
        return false;
    QInputMethodQueryEvent query(Qt::ImEnabled);
    QCoreApplication::sendEvent(focus, &query);
    if (query.value(Qt::ImEnabled).toBool())
        return true;
    // A native app's surface item doesn't say ImEnabled itself; the
    // compositor knows whether the focused surface enabled text-input.
    return m_typingProbe && m_typingProbe();
}

void KeyboardTouchpad::movePointer(QPointF step) {
    if (!m_window)
        return;
    m_pos.setX(qBound<qreal>(0, m_pos.x() + step.x(), m_window->width() - 1));
    m_pos.setY(qBound<qreal>(0, m_pos.y() + step.y(), m_window->height() - 1));
    QWindowSystemInterface::handleMouseEvent(m_window, ulong(m_clock.elapsed()), m_device, m_pos,
                                             m_window->mapToGlobal(m_pos), Qt::NoButton,
                                             Qt::NoButton, QEvent::MouseMove);
}

void KeyboardTouchpad::click() {
    if (!m_window)
        return;
    QWindowSystemInterface::handleMouseEvent(m_window, ulong(m_clock.elapsed()), m_device, m_pos,
                                             m_window->mapToGlobal(m_pos), Qt::LeftButton,
                                             Qt::LeftButton, QEvent::MouseButtonPress);
    QWindowSystemInterface::handleMouseEvent(m_window, ulong(m_clock.elapsed()), m_device, m_pos,
                                             m_window->mapToGlobal(m_pos), Qt::NoButton,
                                             Qt::LeftButton, QEvent::MouseButtonRelease);
}

void KeyboardTouchpad::reset() {
    m_active = false;
    m_moved  = false;
    m_carry  = QPointF();
}

bool KeyboardTouchpad::eventFilter(QObject *watched, QEvent *event) {
    // Raw (window-system) touches only, from the keyboard-face touchpad.
    if (watched != m_window || !event->spontaneous())
        return false;
    const QEvent::Type type = event->type();
    if (type != QEvent::TouchBegin && type != QEvent::TouchUpdate && type != QEvent::TouchEnd &&
        type != QEvent::TouchCancel)
        return false;
    auto *touch = static_cast<QTouchEvent *>(event);
    if (!isKeyboardTouchpad(touch->pointingDevice()))
        return false;
    // The keyboard-face touchpad is off (user request 2026-12-27): swallow
    // its touches, so they neither reach QML/apps nor move the pointer.
    if (!kTouchpadEnabled) {
        reset();
        return true;
    }
    if (touch->pointCount() == 0)
        return true;

    if (type == QEvent::TouchCancel) {
        reset();
        return true;
    }

    // The first finger drives the pointer; any other finger is ignored.
    QEventPoint &p = touch->point(0);
    if (type == QEvent::TouchBegin) {
        if (m_pos.isNull() && m_window)
            m_pos = QPointF(m_window->width() / 2.0, m_window->height() / 2.0);
        m_pressRaw = p.scenePosition();
        m_lastRaw  = m_pressRaw;
        m_pressAt  = m_clock.elapsed();
        m_carry    = QPointF();
        m_active   = true;
        m_moved    = false;
        return true;
    }

    if (!m_active)
        return true;

    if (type == QEvent::TouchUpdate) {
        const QPointF raw = p.scenePosition();
        const qreal   winW = m_window ? qreal(m_window->width()) : 1440.0;
        const qreal   winH = m_window ? qreal(m_window->height()) : 1440.0;
        if (winW <= 0 || winH <= 0)
            return true;
        const QPointF counts((raw.x() - m_lastRaw.x()) * kCountsX / winW,
                             (raw.y() - m_lastRaw.y()) * kCountsY / winH);
        m_lastRaw = raw;
        m_carry += counts * kPixelsPerCount;
        const QPointF step(std::trunc(m_carry.x()), std::trunc(m_carry.y()));
        m_carry -= step;
        if (!step.isNull())
            movePointer(step);
        if (QLineF(m_pressRaw, raw).length() > kTapSlop)
            m_moved = true;
        return true;
    }

    // TouchEnd: a short, still touch clicks - unless a text field is taking
    // input, where a brushing finger must not press anything.
    if (type == QEvent::TouchEnd) {
        const bool tap = !m_moved && (m_clock.elapsed() - m_pressAt) <= kTapMaxMs;
        const bool wasActive = m_active;
        reset();
        if (wasActive && tap && !typing())
            click();
        return true;
    }
    return true;
}
