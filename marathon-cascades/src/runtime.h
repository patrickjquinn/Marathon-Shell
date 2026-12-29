#pragma once

#include <QLoggingCategory>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QUrl>

Q_DECLARE_LOGGING_CATEGORY(lcCascades)

namespace bb::cascades {

    class UIConfig;

    // The app's one QML engine and where its files are.
    namespace Runtime {
        QQmlEngine *engine();
        UIConfig   *ui();
        // The directory holding the app's assets/ (app/native on BlackBerry 10).
        QString appDir();
        // A file for what an app calls an asset: asset:/// and relative URLs,
        // with the screen's and the theme's own variants first.
        QUrl resolve(const QUrl &url, const QObject *from = nullptr);
        // One of this library's QML files, for the object named `control` in it.
        QQuickItem *createSkin(const char *name, QObject *control, QQuickItem *parent);
        // Gives an object on screen a parent, so that it is not collected while
        // the app holds no reference to it.
        void keep(QObject *object);
        // Says once that something is not supported.
        void unsupported(const char *what);
        void registerTypes();
    }

    // Reads a list property whose items this C++ side adds.
    template <typename Owner, typename Item, void (Owner::*Add)(Item *),
              QList<Item *> (Owner::*Items)() const>
    QQmlListProperty<QObject> listProperty(Owner *owner) {
        return QQmlListProperty<QObject>(
            owner, nullptr,
            [](QQmlListProperty<QObject> *list, QObject *object) {
                if (auto *item = qobject_cast<Item *>(object))
                    (static_cast<Owner *>(list->object)->*Add)(item);
                else
                    qCWarning(lcCascades) << object << "does not belong in" << list->object;
            },
            [](QQmlListProperty<QObject> *list) {
                return (static_cast<Owner *>(list->object)->*Items)().size();
            },
            [](QQmlListProperty<QObject> *list, qsizetype i) -> QObject * {
                return (static_cast<Owner *>(list->object)->*Items)().value(i);
            },
            nullptr);
    }

}
