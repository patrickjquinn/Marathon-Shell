#include "services/sceneturn.h"

#include <QGuiApplication>
#include <QPointer>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>

class TestSceneTurn : public QObject {
    Q_OBJECT

  private slots:
    void turnsTheScene_data() {
        QTest::addColumn<int>("rotation");
        QTest::addColumn<QSizeF>("size");
        QTest::addColumn<QPointF>("position");
        QTest::newRow("0") << 0 << QSizeF(800, 600) << QPointF(0, 0);
        QTest::newRow("90") << 90 << QSizeF(600, 800) << QPointF(800, 0);
        QTest::newRow("180") << 180 << QSizeF(800, 600) << QPointF(800, 600);
        QTest::newRow("270") << 270 << QSizeF(600, 800) << QPointF(0, 600);
    }

    void turnsTheScene() {
        QFETCH(int, rotation);
        QFETCH(QSizeF, size);
        QFETCH(QPointF, position);
        QQuickWindow window;
        window.resize(800, 600);
        turnScene(&window, rotation);
        QQuickItem *content = window.contentItem();
        QCOMPARE(content->rotation(), rotation);
        QCOMPARE(content->size(), size);
        QCOMPARE(content->position(), position);
        // The scene's corners land on the window's.
        const QRectF onWindow = content->mapRectToScene(QRectF(QPointF(0, 0), size));
        QCOMPARE(onWindow, QRectF(0, 0, 800, 600));
    }

    // The MP01's e-paper keeps every frame it is sent, the first one too.
    void firstFrameIsTurned() {
        auto *turner = new FirstFrameTurner(270, qApp);
        qApp->installEventFilter(turner);
        QPointer<FirstFrameTurner> alive(turner);

        QQuickWindow               window;
        window.resize(800, 600);
        bool   framed = false;
        QSizeF firstSize;
        qreal  firstRotation = -1;
        connect(
            &window, &QQuickWindow::beforeSynchronizing, &window,
            [&] {
                if (framed)
                    return;
                framed        = true;
                firstSize     = window.contentItem()->size();
                firstRotation = window.contentItem()->rotation();
            },
            Qt::DirectConnection);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        QTRY_VERIFY(framed);
        QCOMPARE(firstRotation, 270);
        QCOMPARE(firstSize, QSizeF(600, 800));
        // One window only: the filter is gone.
        QTRY_VERIFY(alive.isNull());
    }
};

QTEST_MAIN(TestSceneTurn)
#include "test_sceneturn.moc"
