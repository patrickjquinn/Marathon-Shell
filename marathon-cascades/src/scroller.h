#pragma once

#include <QObject>
#include <QPointF>
#include <QSizeF>

class QQuickItem;

namespace bb::cascades {

    class Control;

    // A flickable area inside a control.
    class Scroller : public QObject {
        Q_OBJECT
      public:
        explicit Scroller(Control *control);

        QQuickItem *view() const {
            return m_view;
        }
        // What scrolls; children of it move with it.
        QQuickItem *content() const {
            return m_content;
        }
        void    setGeometry(const QSizeF &view, const QSizeF &content);
        void    setDirections(bool horizontal, bool vertical);
        void    setIndicator(bool shown);
        QPointF position() const;
        void    setPosition(QPointF position);
        void    scrollTo(QPointF position, bool animated);
        bool    isMoving() const;
        // How far it is pulled past its start.
        qreal pulled(bool horizontal) const;

      Q_SIGNALS:
        void moved();
        void movingChanged();
        void draggingChanged(bool dragging);

      private:
        Q_SLOT void tellMoved();
        Q_SLOT void tellMoving();
        Q_SLOT void tellDragging();

        QQuickItem *m_view, *m_content;
        Control    *m_control;
    };

}
