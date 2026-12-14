// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// The app side of tst_displayblanking_wayland: a Wayland client with a
// DisplayBlanking and windows, driven by commands on stdin:
//   hold | release | open | hide <n> | show <n>

#include <QGuiApplication>
#include <QPainter>
#include <QQmlComponent>
#include <QQmlEngine>
#include <QRasterWindow>
#include <QSocketNotifier>

#include <unistd.h>

namespace {

class Window : public QRasterWindow
{
protected:
    void paintEvent(QPaintEvent *) override { QPainter(this).fillRect(QRect(QPoint(), size()), Qt::darkCyan); }
};

} // namespace

int main(int argc, char **argv)
{
    QGuiApplication app(argc, argv);
    QQmlEngine engine;
    engine.addImportPath(QStringLiteral(KEEL_QML_DIR));
    QQmlComponent component(&engine);
    component.setData("import Nemo.KeepAlive 1.2\nDisplayBlanking { }", QUrl());
    QObject *blanking = component.create();
    if (!blanking) {
        qCritical() << component.errors();
        return 1;
    }

    QList<Window *> windows;
    QByteArray pending;
    QSocketNotifier input(STDIN_FILENO, QSocketNotifier::Read);
    QObject::connect(&input, &QSocketNotifier::activated, &app, [&] {
        char buffer[256];
        const ssize_t n = ::read(STDIN_FILENO, buffer, sizeof buffer);
        if (n <= 0) {
            app.quit();
            return;
        }
        pending.append(buffer, n);
        for (qsizetype end; (end = pending.indexOf('\n')) >= 0; pending.remove(0, end + 1)) {
            const QList<QByteArray> words = pending.left(end).trimmed().split(' ');
            const QByteArray &command = words.first();
            if (command == "hold" || command == "release") {
                blanking->setProperty("preventBlanking", command == "hold");
            } else if (command == "open") {
                windows << new Window;
                windows.last()->resize(64, 64);
                windows.last()->show();
            } else if (command == "hide" || command == "show") {
                windows.at(words.value(1).toInt())->setVisible(command == "show");
            }
        }
    });
    return app.exec();
}
