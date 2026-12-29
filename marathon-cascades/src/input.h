#pragma once

#include <bb/cascades/control.h>
#include <QElapsedTimer>
#include <QJSEngine>
#include <QPointF>
#include <QTimer>
#include <QTouchEvent>
#include <QtQml/qqml.h>

class QQuickWindow;

namespace bb::cascades {

    // Whether the user is finding their way with keys, so that the focus shows.
    class Keyboard : public QObject {
        Q_OBJECT
        QML_ELEMENT
        QML_SINGLETON
        Q_PROPERTY(bool navigating READ navigating NOTIFY navigatingChanged)

      public:
        static Keyboard *instance();
        static Keyboard *create(QQmlEngine *, QJSEngine *) {
            QJSEngine::setObjectOwnership(instance(), QJSEngine::CppOwnership);
            return instance();
        }
        bool navigating() const {
            return m_navigating;
        }
        void setNavigating(bool navigating);

      Q_SIGNALS:
        void navigatingChanged();

      private:
        bool m_navigating = false;
    };

    // Watches a window's touches and keys beside Qt Quick and turns them into
    // Cascades' own: touch events, gestures, key listeners.
    class Input : public QObject {
        Q_OBJECT
      public:
        explicit Input(QQuickWindow *window);

        // The BlackBerry 10 code of a key: its character where it has one.
        static int keyCode(const QKeyEvent *event);

      Q_SIGNALS:
        // A long press, or its keyboard and mouse equals, on a control.
        void menuRequested(bb::cascades::Control *control);

      protected:
        bool eventFilter(QObject *window, QEvent *event) override;

      private:
        void                        press(QPointF at, int pointer);
        void                        move(QPointF at);
        void                        release(QPointF at);
        void                        cancel();
        void                        held();
        void                        pinch(const QTouchEvent *event);
        void                        send(TouchType::Type type, QPointF at);
        void                        key(QKeyEvent *event);
        bool                        askForMenu();

        QQuickWindow               *m_window;
        QList<QPointer<VisualNode>> m_path;
        QList<bool>                 m_inside;
        QPointF                     m_pressed, m_at, m_lastTap;
        QElapsedTimer               m_sinceTap;
        QTimer                      m_hold;
        int                         m_pointer       = 0;
        bool                        m_down          = false;
        bool                        m_moved         = false;
        bool                        m_wasHeld       = false;
        bool                        m_pinching      = false;
        qreal                       m_pinchDistance = 0;
        qreal                       m_pinchAngle    = 0;
    };

    // The nodes under a point, the topmost and deepest first.
    QList<VisualNode *> nodesAt(QQuickItem *root, QPointF scene);

    // A tap on a node, for this library's own use.
    template <typename Tapped>
    void onTap(VisualNode *node, Tapped tapped) {
        auto *handler = new TapHandler(node);
        QObject::connect(handler, &TapHandler::tapped, node,
                         [tapped](TapEvent *event) { tapped(QPointF(event->x(), event->y())); });
        node->addGestureHandler(handler);
    }

}
