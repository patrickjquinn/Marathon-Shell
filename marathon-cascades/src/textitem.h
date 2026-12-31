#pragma once

#include <bb/cascades/textstyle.h>
#include <QQuickItem>
#include <QTextLayout>

class QTextDocument;

namespace bb::cascades {

    // A run of text, plain or HTML, that can say how large it is in a width.
    class TextItem : public QQuickItem {
        Q_OBJECT
        Q_PROPERTY(QString text READ text CONSTANT)
      public:
        explicit TextItem(QQuickItem *parent = nullptr);
        ~TextItem() override;

        QString text() const {
            return m_text;
        }
        void setText(const QString &text, TextFormat::Type format);
        void setStyle(const TextStyle &style);
        // Lines wrap when there may be more than one; 0 is no limit.
        void   setMaximumLines(int lines);

        QSizeF sizeIn(qreal width);
        bool   isHtml() const;
        // The link at a point of an HTML text.
        QString linkAt(QPointF at) const;

      protected:
        QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
        void     geometryChange(const QRectF &now, const QRectF &before) override;

      private:
        void                           layOut(qreal width);
        void                           changed();

        QString                        m_text;
        TextFormat::Type               m_format = TextFormat::Auto;
        TextStyle                      m_style;
        int                            m_maximumLines = 1;
        QTextLayout                    m_layout;
        std::unique_ptr<QTextDocument> m_document;
        qreal                          m_width = -1;
        QSizeF                         m_size;
    };

}
