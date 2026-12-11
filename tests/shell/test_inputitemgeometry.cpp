#include <QGuiApplication>
#include <QInputMethod>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>

#include "services/inputitemgeometry.h"

// An app's surface takes focus while its launch zoom has it at a smaller
// scale; once the zoom ends, the input method must see it at full size.
class TestInputItemGeometry : public QObject {
    Q_OBJECT

  private slots:
    void test_focusItemSeenAtItsSizeAfterTheZoom() {
        QQuickWindow window;
        window.resize(400, 800);
        QQuickItem zoom(window.contentItem());
        zoom.setSize(QSizeF(400, 800));
        zoom.setScale(0.5);
        QQuickItem surface(&zoom);
        surface.setSize(QSizeF(400, 800));
        window.show();
        window.requestActivate();
        QVERIFY(QTest::qWaitForWindowActive(&window));

        surface.forceActiveFocus();
        QInputMethod *inputMethod = QGuiApplication::inputMethod();
        const auto    seen        = [inputMethod] {
            return inputMethod->inputItemTransform().mapRect(inputMethod->inputItemRectangle());
        };
        QCOMPARE(seen(), QRectF(100, 200, 200, 400));

        zoom.setScale(1);
        QTest::qWait(50);
        InputItemGeometry::refresh(&window);
        QCOMPARE(seen(), QRectF(0, 0, 400, 800));
    }
};

QTEST_MAIN(TestInputItemGeometry)
#include "test_inputitemgeometry.moc"
