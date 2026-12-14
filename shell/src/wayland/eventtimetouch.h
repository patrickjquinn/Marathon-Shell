#pragma once

#include <QGuiApplication>
#include <QTouchEvent>
#include <QWaylandSurface>
#include <QWaylandTouch>
#include <QtWaylandCompositor/private/qwaylandtouch_p.h>
#include <qpa/qwindowsysteminterface_p.h>

#include <optional>
#include <time.h>

// wl_touch times in CLOCK_MONOTONIC milliseconds, and a forwarded touch
// event's at its own time: the panel's report time under eglfs and linuxfb
// (qt6-qtbase 0101), so a client such as Deckard's input HAL can place each
// touch on its own clock. Qt's sends the time it forwards the event, counted
// from the compositor's start.
class EventTimeTouch : public QWaylandTouch {
  public:
    using QWaylandTouch::QWaylandTouch;

    uint sendTouchPointEvent(QWaylandSurface *surface, int id, const QPointF &position,
                             Qt::TouchPointState state) override {
        const uint32_t time = m_eventTime ? *m_eventTime : nowMs();
        auto          *d    = static_cast<QWaylandTouchPrivate *>(QObjectPrivate::get(this));
        switch (state) {
            case Qt::TouchPointPressed: return d->sendDown(surface, time, id, position);
            case Qt::TouchPointMoved:
                d->sendMotion(surface->client(), time, id, position);
                return 0;
            case Qt::TouchPointReleased: return d->sendUp(surface->client(), time, id);
            default: return 0;
        }
    }

    void sendFullTouchEvent(QWaylandSurface *surface, QTouchEvent *event) override {
        if (event->timestamp() && eventClockIsMonotonic())
            m_eventTime = uint32_t(event->timestamp() +
                                   QWindowSystemInterfacePrivate::eventTime.msecsSinceReference());
        QWaylandTouch::sendFullTouchEvent(surface, event);
        m_eventTime.reset();
    }

  private:
    static uint32_t nowMs() {
        timespec ts{};
        clock_gettime(CLOCK_MONOTONIC, &ts);
        return uint32_t(qint64(ts.tv_sec) * 1000 + ts.tv_nsec / 1000000);
    }

    // Under X11 or a Wayland host, events carry that server's times instead.
    static bool eventClockIsMonotonic() {
        const QString platform = QGuiApplication::platformName();
        return !platform.startsWith(QLatin1String("wayland")) && platform != QLatin1String("xcb");
    }

    std::optional<uint32_t> m_eventTime;
};
