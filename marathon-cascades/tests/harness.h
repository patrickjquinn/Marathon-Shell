// Runs a test inside a Cascades application of 720x1280 pixels, where a
// design unit is 8.
#pragma once

#include <bb/cascades/Application>
#include <bb/cascades/QmlDocument>
#include <QDir>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QTest>

using namespace bb::cascades;

// The root of a QML document, shown as the app's scene when it is a pane.
template <typename T>
T *load(QByteArray qml, QObject *context = nullptr) {
    // moc takes "//" and "#" in a raw string for its own.
    qml.replace("ASSETS", "asset:///");
    static int           count = 0;
    static QTemporaryDir dir;
    // A directory each: the engine remembers what a directory holds.
    const QString place = dir.filePath(QString::number(++count));
    QDir().mkpath(place);
    const QString path = place + QStringLiteral("/test.qml");
    QFile         file(path);
    if (!file.open(QIODevice::WriteOnly))
        qFatal("cannot write %s", qPrintable(path));
    file.write("import bb.cascades 1.4\nimport bb.system 1.2\nimport bb.data 1.0\n" + qml);
    file.close();
    QmlDocument *document = QmlDocument::create(QUrl::fromLocalFile(path).toString()).parent(qApp);
    if (context)
        document->setContextProperty("_test", context);
    T *root = document->createRootObject<T>();
    if (!root)
        qFatal("the QML does not load");
    if (auto *pane = qobject_cast<AbstractPane *>(root)) {
        Application::instance()->setScene(pane);
        QTest::qWait(30);
    }
    return root;
}

inline QQuickWindow *window() {
    return Application::instance()->mainWindow()->quickWindow();
}

inline QPoint centre(const Control *control) {
    return control->item()->mapRectToScene(control->item()->boundingRect()).center().toPoint();
}

inline QPointingDevice *finger() {
    static QPointingDevice *device = QTest::createTouchDevice();
    return device;
}

inline void tap(QPoint at) {
    QTest::touchEvent(window(), finger()).press(0, at);
    QTest::qWait(20);
    QTest::touchEvent(window(), finger()).release(0, at);
    QTest::qWait(20);
}

inline void tap(const Control *control) {
    tap(centre(control));
}

inline void drag(QPoint from, QPoint to) {
    QTest::touchEvent(window(), finger()).press(0, from);
    for (int i = 1; i <= 15; ++i) {
        QTest::touchEvent(window(), finger()).move(0, from + (to - from) * i / 15);
        QTest::qWait(10);
    }
    QTest::touchEvent(window(), finger()).release(0, to);
}

#define CASCADES_TEST_MAIN(Test)                                                                   \
    int main(int argc, char **argv) {                                                              \
        QTemporaryDir home;                                                                        \
        qputenv("CASCADES_HOME", home.path().toUtf8());                                            \
        qputenv("HOME", home.path().toUtf8());                                                     \
        qputenv("XDG_CONFIG_HOME", home.filePath("config").toUtf8());                              \
        qputenv("CASCADES_APP_DIR", TEST_DATA);                                                    \
        qputenv("CASCADES_SIZE", "720x1280");                                                      \
        qputenv("CASCADES_THEME", "dark");                                                         \
        qputenv("MARATHON_DPI", "320");                                                            \
        bb::cascades::Application app(argc, argv);                                                 \
        Test                      test;                                                            \
        return QTest::qExec(&test, argc, argv);                                                    \
    }
