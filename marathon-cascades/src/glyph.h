#pragma once

#include <QColor>
#include <QQuickPaintedItem>
#include <QtQml/qqml.h>

namespace bb::cascades {

    // The few thin-line signs the controls need, drawn at their exact size.
    class Glyph : public QQuickPaintedItem {
        Q_OBJECT
        QML_ELEMENT
        Q_PROPERTY(QString name MEMBER m_name NOTIFY changed)
        Q_PROPERTY(QColor color MEMBER m_color NOTIFY changed)

      public:
        explicit Glyph(QQuickItem *parent = nullptr);
        void paint(QPainter *painter) override;

      Q_SIGNALS:
        void changed();

      private:
        QString m_name;
        QColor  m_color;
    };

}
