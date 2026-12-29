// Works an app the way a user does, from a script: a Qt generic plugin, so
// that apps need nothing for it.
//   QT_PLUGIN_PATH=<build>/tests/plugins QT_QPA_GENERIC_PLUGINS=cascadesdriver
//   CASCADES_DRIVER=<script> app
// One command a line; the app ends with status 3 at the first that fails.
//   tap TEXT | tapat X Y | hold TEXT | swipe X Y X Y | type TEXT | key SEQUENCE
//   wait MS | shot FILE | cover FILE | see TEXT | gone TEXT | tree
#include <QAccessible>
#include <QFile>
#include <QGenericPlugin>
#include <QGuiApplication>
#include <QImage>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>
#include <QTimer>

namespace {

    // The app's window, or its card in the task switcher.
    QQuickWindow *window(bool cover = false) {
        for (QWindow *top : QGuiApplication::topLevelWindows())
            if (auto *quick = qobject_cast<QQuickWindow *>(top);
                quick && quick->isVisible() && quick->title().startsWith(u"keel:cover") == cover)
                return quick;
        return nullptr;
    }

    // Its text, or what an accessibility tool would call it.
    QString textOf(QQuickItem *item) {
        const QString text = item->property("text").toString();
        if (!text.isEmpty())
            return text;
        const QAccessibleInterface *named = QAccessible::queryAccessibleInterface(item);
        return named && !named->state().invisible ? named->text(QAccessible::Name) : QString();
    }

    // The topmost item on screen that shows or is called a text; a trailing *
    // matches the rest of it.
    QQuickItem *find(QQuickItem *root, const QString &text) {
        if (!root->isVisible() || root->opacity() < 0.05)
            return nullptr;
        QList<QQuickItem *> children = root->childItems();
        std::stable_sort(children.begin(), children.end(),
                         [](auto *a, auto *b) { return a->z() < b->z(); });
        for (qsizetype i = children.size() - 1; i >= 0; --i)
            if (QQuickItem *found = find(children[i], text))
                return found;
        const QString own = textOf(root);
        const bool    match =
            text.endsWith(u'*') ? own.startsWith(QStringView(text).chopped(1)) : own == text;
        if (!match || own.isEmpty())
            return nullptr;
        const QRectF at = root->mapRectToScene(root->boundingRect());
        return root->window()->contentItem()->boundingRect().contains(at.center()) ? root : nullptr;
    }

    void print(QQuickItem *item, int depth) {
        if (!item->isVisible())
            return;
        const QRectF at = item->mapRectToScene(item->boundingRect());
        qInfo().noquote() << QString(depth, u' ') +
                QString::fromLatin1(item->metaObject()->className())
                          << at.toRect() << textOf(item);
        for (QQuickItem *child : item->childItems())
            print(child, depth + 1);
    }

    class Driver : public QObject {
      public:
        explicit Driver(const QString &script) {
            QFile file(script);
            if (!file.open(QIODevice::ReadOnly))
                qFatal("driver: %s: %s", qPrintable(script), qPrintable(file.errorString()));
            QAccessible::setActive(true);
            m_lines = QString::fromUtf8(file.readAll()).split(u'\n');
            QTimer::singleShot(400, this, &Driver::next);
        }

      private:
        void fail(const QString &why) {
            qWarning().noquote() << "driver:" << m_lines.value(m_at - 1) << "--" << why;
            if (QQuickWindow *top = window())
                top->grabWindow().save(qEnvironmentVariable("CASCADES_DRIVER") +
                                       QStringLiteral(".failed.png"));
            std::_Exit(3);
        }

        void touch(QPoint from, QPoint to, int holdMs) {
            static QPointingDevice *device = QTest::createTouchDevice();
            QTest::touchEvent(window(), device).press(0, from);
            QTest::qWait(holdMs);
            if (from != to)
                for (int i = 1; i <= 12; ++i) {
                    QTest::touchEvent(window(), device).move(0, from + (to - from) * i / 12);
                    QTest::qWait(12);
                }
            QTest::touchEvent(window(), device).release(0, to);
        }

        void next() {
            if (m_at == m_lines.size()) {
                qInfo("driver: done");
                std::_Exit(0);
            }
            const QString line    = m_lines[m_at++].trimmed();
            const QString command = line.section(u' ', 0, 0);
            const QString rest    = line.section(u' ', 1);
            const auto    numbers = rest.split(u' ');
            int           pause   = 60;
            if (!window())
                fail(QStringLiteral("no window"));
            // The offscreen platform gives the focus to whatever was shown last.
            if (!window()->isActive())
                window()->requestActivate();
            if (line.isEmpty() || line.startsWith(u'#')) {
                pause = 0;
            } else if (command == u"tap" || command == u"hold") {
                QQuickItem *item = find(window()->contentItem(), rest);
                if (!item)
                    fail(QStringLiteral("not on screen"));
                const QPoint at = item->mapRectToScene(item->boundingRect()).center().toPoint();
                touch(at, at, command == u"hold" ? 900 : 30);
                pause = 450;
            } else if (command == u"tapat") {
                const QPoint at(numbers[0].toInt(), numbers[1].toInt());
                touch(at, at, 30);
                pause = 450;
            } else if (command == u"swipe") {
                touch({numbers[0].toInt(), numbers[1].toInt()},
                      {numbers[2].toInt(), numbers[3].toInt()}, 10);
                pause = 600;
            } else if (command == u"type") {
                for (const QChar c : rest) {
                    QKeyEvent press(QEvent::KeyPress, 0, Qt::NoModifier, QString(c));
                    QCoreApplication::sendEvent(window(), &press);
                    QKeyEvent release(QEvent::KeyRelease, 0, Qt::NoModifier, QString(c));
                    QCoreApplication::sendEvent(window(), &release);
                }
            } else if (command == u"key") {
                const QKeyCombination key = QKeySequence(rest)[0];
                QTest::keyClick(window(), key.key(), key.keyboardModifiers());
                pause = 450;
            } else if (command == u"wait") {
                pause = rest.toInt();
            } else if (command == u"shot" || command == u"cover") {
                QQuickWindow *top = window(command == u"cover");
                if (!top || !top->grabWindow().save(rest))
                    fail(QStringLiteral("cannot save"));
            } else if (command == u"see") {
                if (!find(window()->contentItem(), rest))
                    fail(QStringLiteral("not on screen"));
            } else if (command == u"gone") {
                if (find(window()->contentItem(), rest))
                    fail(QStringLiteral("still on screen"));
            } else if (command == u"tree") {
                print(window()->contentItem(), 0);
            } else {
                fail(QStringLiteral("unknown command"));
            }
            QTimer::singleShot(pause, this, &Driver::next);
        }

        QStringList m_lines;
        qsizetype   m_at = 0;
    };

    class Plugin : public QGenericPlugin {
        Q_OBJECT
        Q_PLUGIN_METADATA(IID QGenericPluginFactoryInterface_iid FILE "driver.json")
      public:
        QObject *create(const QString &, const QString &) override {
            return new Driver(qEnvironmentVariable("CASCADES_DRIVER"));
        }
    };

}

#include "driver.moc"
