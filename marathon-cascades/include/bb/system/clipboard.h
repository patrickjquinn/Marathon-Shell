#ifndef BB_SYSTEM_CLIPBOARD_H
#define BB_SYSTEM_CLIPBOARD_H

#include <bb/global.h>

namespace bb::system {

    class BB_EXPORT Clipboard : public QObject {
        Q_OBJECT
      public:
        explicit Clipboard(QObject *parent = nullptr)
            : QObject(parent) {}
        Q_INVOKABLE bool       insert(const QString &type, const QByteArray &data);
        Q_INVOKABLE QByteArray value(const QString &type = QStringLiteral("text/plain")) const;
        Q_INVOKABLE bool       contains(const QString &type) const;
        Q_INVOKABLE bool       clear();
        Q_INVOKABLE bool       remove(const QString &type);
    };

}

#endif
