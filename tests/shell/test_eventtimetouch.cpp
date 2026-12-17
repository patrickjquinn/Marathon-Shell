#include <QTest>
#include <QGuiApplication>
#include <QPointingDevice>
#include <QTemporaryDir>
#include <QWaylandCompositor>
#include <QWaylandSeat>
#include <QWaylandSurface>

#include <cstring>

#include "src/wayland/eventtimetouch.h"
#include "waylandtestclient.h"

namespace {

    class Compositor : public QWaylandCompositor {
      protected:
        QWaylandTouch *createTouchDevice(QWaylandSeat *seat) override {
            return new EventTimeTouch(seat);
        }
    };

    struct Client {
        wl_display     *display    = nullptr;
        wl_compositor  *compositor = nullptr;
        wl_seat        *seat       = nullptr;
        QList<uint32_t> downs, motions, ups;

        bool            connect(const QByteArray &socket) {
            display = wl_display_connect(socket.constData());
            if (!display)
                return false;
            static const wl_registry_listener listener = {
                [](void *data, wl_registry *registry, uint32_t name, const char *interface,
                   uint32_t) {
                    auto *self = static_cast<Client *>(data);
                    if (std::strcmp(interface, wl_compositor_interface.name) == 0)
                        self->compositor = static_cast<wl_compositor *>(
                            wl_registry_bind(registry, name, &wl_compositor_interface, 4));
                    else if (std::strcmp(interface, wl_seat_interface.name) == 0)
                        self->seat = static_cast<wl_seat *>(
                            wl_registry_bind(registry, name, &wl_seat_interface, 4));
                },
                [](void *, wl_registry *, uint32_t) {},
            };
            wl_registry_add_listener(wl_display_get_registry(display), &listener, this);
            if (!roundtrip(display) || !compositor || !seat)
                return false;
            static const wl_touch_listener touch = {
                [](void *data, wl_touch *, uint32_t, uint32_t time, wl_surface *, int32_t,
                   wl_fixed_t, wl_fixed_t) { static_cast<Client *>(data)->downs << time; },
                [](void *data, wl_touch *, uint32_t, uint32_t time, int32_t) {
                    static_cast<Client *>(data)->ups << time;
                },
                [](void *data, wl_touch *, uint32_t time, int32_t, wl_fixed_t, wl_fixed_t) {
                    static_cast<Client *>(data)->motions << time;
                },
                [](void *, wl_touch *) {},
                [](void *, wl_touch *) {},
                [](void *, wl_touch *, int32_t, wl_fixed_t, wl_fixed_t) {},
                [](void *, wl_touch *, int32_t, wl_fixed_t) {},
            };
            wl_touch_add_listener(wl_seat_get_touch(seat), &touch, this);
            return roundtrip(display);
        }

        ~Client() {
            if (display)
                wl_display_disconnect(display);
        }
    };

    struct Fixture {
        QTemporaryDir    runtime;
        Compositor       compositor;
        QWaylandSurface *surface = nullptr;
        Client           client;

        bool             start(const QByteArray &socket) {
            qputenv("XDG_RUNTIME_DIR", runtime.path().toLocal8Bit());
            compositor.setSocketName(socket);
            compositor.create();
            QObject::connect(&compositor, &QWaylandCompositor::surfaceCreated, &compositor,
                             [this](QWaylandSurface *created) { surface = created; });
            if (!client.connect(socket))
                return false;
            wl_compositor_create_surface(client.compositor);
            return roundtrip(client.display) && surface;
        }

        void send(QEvent::Type type, QEventPoint::State state, quint64 timestamp) {
            static const QPointingDevice device(
                QStringLiteral("touchscreen"), 1, QInputDevice::DeviceType::TouchScreen,
                QPointingDevice::PointerType::Finger, QInputDevice::Capability::Position, 10, 0);
            QTouchEvent event(type, &device, Qt::NoModifier,
                              {QEventPoint(1, state, QPointF(10, 20), QPointF(10, 20))});
            event.setTimestamp(timestamp);
            compositor.defaultSeat()->sendFullTouchEvent(surface, &event);
            roundtrip(client.display);
        }
    };

    uint32_t monotonicMs() {
        timespec ts{};
        clock_gettime(CLOCK_MONOTONIC, &ts);
        return uint32_t(qint64(ts.tv_sec) * 1000 + ts.tv_nsec / 1000000);
    }

} // namespace

class TestEventTimeTouch : public QObject {
    Q_OBJECT

  private slots:
    // A touch's down, motions and up carry its events' times, on the
    // monotonic clock, however late the compositor forwards them.
    void eventsKeepTheirOwnTimes() {
        Fixture fixture;
        QVERIFY(fixture.start("marathon-test-event-time-touch-1"));
        // The events below are 30 ms old, and a time of 0 is no time.
        QTRY_VERIFY(QWindowSystemInterfacePrivate::eventTime.elapsed() > 30);
        const qint64  start = QWindowSystemInterfacePrivate::eventTime.msecsSinceReference();
        const quint64 made  = QWindowSystemInterfacePrivate::eventTime.elapsed() - 30;
        fixture.send(QEvent::TouchBegin, QEventPoint::State::Pressed, made);
        fixture.send(QEvent::TouchUpdate, QEventPoint::State::Updated, made + 8);
        fixture.send(QEvent::TouchEnd, QEventPoint::State::Released, made + 16);

        QCOMPARE(fixture.client.downs, QList<uint32_t>{uint32_t(start + made)});
        QCOMPARE(fixture.client.motions, QList<uint32_t>{uint32_t(start + made + 8)});
        QCOMPARE(fixture.client.ups, QList<uint32_t>{uint32_t(start + made + 16)});
        const int32_t age = int32_t(monotonicMs() - fixture.client.downs.first());
        QVERIFY2(age >= 30 && age < 1000, QByteArray::number(age));
    }

    // Touches sent without an event (the shell's drag fallback) are now.
    void untimedTouchesAreNow() {
        Fixture fixture;
        QVERIFY(fixture.start("marathon-test-event-time-touch-2"));
        const uint32_t before = monotonicMs();
        fixture.compositor.defaultSeat()->sendTouchPointEvent(fixture.surface, 0, QPointF(1, 1),
                                                              Qt::TouchPointPressed);
        fixture.compositor.defaultSeat()->sendTouchFrameEvent(fixture.surface->client());
        roundtrip(fixture.client.display);
        const uint32_t after = monotonicMs();
        QCOMPARE(fixture.client.downs.size(), 1);
        QVERIFY(fixture.client.downs.first() >= before && fixture.client.downs.first() <= after);

        // Nor does an event without a time keep one.
        fixture.send(QEvent::TouchUpdate, QEventPoint::State::Updated, 0);
        QCOMPARE(fixture.client.motions.size(), 1);
        QVERIFY(fixture.client.motions.first() >= after);
    }
};

QTEST_MAIN(TestEventTimeTouch)
#include "test_eventtimetouch.moc"
