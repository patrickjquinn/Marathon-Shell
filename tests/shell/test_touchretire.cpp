#include <memory>

#include <QPointingDevice>
#include <QPointer>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>
#include <qpa/qwindowsysteminterface.h>

#include "services/touchretire.h"

namespace {
    QPointingDevice *touchscreen(const QString &name, qint64 id) {
        auto *device = new QPointingDevice(name, id, QInputDevice::DeviceType::TouchScreen,
                                           QPointingDevice::PointerType::Finger,
                                           QInputDevice::Capability::Position, 10, 0);
        QWindowSystemInterface::registerInputDevice(device);
        return device;
    }

    void touch(QWindow *window, const QPointingDevice *device, QEventPoint::State state) {
        QWindowSystemInterface::TouchPoint point;
        point.id    = 1;
        point.state = state;
        point.area  = QRectF(95, 95, 10, 10);
        QWindowSystemInterface::handleTouchEvent<QWindowSystemInterface::SynchronousDelivery>(
            window, device, {point});
    }
} // namespace

class TestTouchRetire : public QObject {
    Q_OBJECT

  private slots:
    // A MouseArea pressed by touch: Qt Quick keeps the touchscreen as the
    // source of its synthesised mouse until the release. A touchscreen gone
    // before its release must not be read at the next press.
    void deviceGoneMidTouch() {
        QQmlEngine    engine;
        QQmlComponent component(&engine);
        component.setData("import QtQuick\n"
                          "Window { width: 200; height: 200; visible: true\n"
                          "  property alias pressed: area.pressed\n"
                          "  MouseArea { id: area; anchors.fill: parent } }",
                          QUrl());
        std::unique_ptr<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.get());
        QVERIFY(QTest::qWaitForWindowExposed(window));

        QPointingDevice *gone = touchscreen(QStringLiteral("gone"), 9001);
        touch(window, gone, QEventPoint::State::Pressed);
        QVERIFY(root->property("pressed").toBool());

        retireTouchDevices({QPointer<const QPointingDevice>(gone)});
        QVERIFY(!root->property("pressed").toBool());
        delete gone;

        QPointingDevice *next = touchscreen(QStringLiteral("next"), 9002);
        touch(window, next, QEventPoint::State::Pressed);
        QVERIFY(root->property("pressed").toBool());
        touch(window, next, QEventPoint::State::Released);
        QVERIFY(!root->property("pressed").toBool());
        delete next;
    }

    void deviceWithNoTouchIsLeftAlone() {
        QQuickWindow window;
        window.resize(100, 100);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        QPointingDevice *idle = touchscreen(QStringLiteral("idle"), 9003);
        retireTouchDevices({QPointer<const QPointingDevice>(idle), {}});
        delete idle;
    }
};

QTEST_MAIN(TestTouchRetire)
#include "test_touchretire.moc"
