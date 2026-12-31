#ifndef BB_CASCADES_EVENT_H
#define BB_CASCADES_EVENT_H

#include <bb/cascades/object.h>
#include <QPointF>

namespace bb::cascades {

    class VisualNode;

    class BB_EXPORT Event : public QObject {
        Q_OBJECT
    };

    class BB_EXPORT TouchEvent : public Event {
        Q_OBJECT
        Q_PROPERTY(float localX READ localX CONSTANT)
        Q_PROPERTY(float localY READ localY CONSTANT)
        Q_PROPERTY(float windowX READ windowX CONSTANT)
        Q_PROPERTY(float windowY READ windowY CONSTANT)
        Q_PROPERTY(float screenX READ screenX CONSTANT)
        Q_PROPERTY(float screenY READ screenY CONSTANT)
        Q_PROPERTY(int pointerId READ pointerId CONSTANT)
        Q_PROPERTY(bb::cascades::TouchType::Type touchType READ touchType CONSTANT)
        Q_PROPERTY(bb::cascades::VisualNode *target READ target CONSTANT)

      public:
        TouchEvent(TouchType::Type type, QPointF local, QPointF window, int pointer,
                   VisualNode *target);

        float localX() const {
            return m_local.x();
        }
        float localY() const {
            return m_local.y();
        }
        float windowX() const {
            return m_window.x();
        }
        float windowY() const {
            return m_window.y();
        }
        float screenX() const {
            return m_window.x();
        }
        float screenY() const {
            return m_window.y();
        }
        int pointerId() const {
            return m_pointer;
        }
        TouchType::Type touchType() const {
            return m_type;
        }
        VisualNode *target() const {
            return m_target;
        }
        Q_INVOKABLE bool isDown() const {
            return m_type == TouchType::Down;
        }
        Q_INVOKABLE bool isMove() const {
            return m_type == TouchType::Move;
        }
        Q_INVOKABLE bool isUp() const {
            return m_type == TouchType::Up;
        }
        Q_INVOKABLE bool isCancel() const {
            return m_type == TouchType::Cancel;
        }

      private:
        TouchType::Type m_type;
        QPointF         m_local, m_window;
        int             m_pointer;
        VisualNode     *m_target;
    };

    class BB_EXPORT TouchEnterEvent : public TouchEvent {
        Q_OBJECT
      public:
        using TouchEvent::TouchEvent;
    };

    class BB_EXPORT TouchExitEvent : public TouchEvent {
        Q_OBJECT
      public:
        using TouchEvent::TouchEvent;
    };

    // A tap, a double tap or a long press, at a point of the control.
    class BB_EXPORT GestureEvent : public Event {
        Q_OBJECT
        Q_PROPERTY(float x READ x CONSTANT)
        Q_PROPERTY(float y READ y CONSTANT)

      public:
        explicit GestureEvent(QPointF at)
            : m_at(at) {}
        float x() const {
            return m_at.x();
        }
        float y() const {
            return m_at.y();
        }

      private:
        QPointF m_at;
    };

    class BB_EXPORT TapEvent : public GestureEvent {
        Q_OBJECT
      public:
        using GestureEvent::GestureEvent;
    };

    class BB_EXPORT DoubleTapEvent : public GestureEvent {
        Q_OBJECT
      public:
        using GestureEvent::GestureEvent;
    };

    class BB_EXPORT LongPressEvent : public GestureEvent {
        Q_OBJECT
      public:
        using GestureEvent::GestureEvent;
    };

    class BB_EXPORT PinchEvent : public Event {
        Q_OBJECT
        Q_PROPERTY(float midPointX READ midPointX CONSTANT)
        Q_PROPERTY(float midPointY READ midPointY CONSTANT)
        Q_PROPERTY(float distance READ distance CONSTANT)
        Q_PROPERTY(float pinchRatio READ pinchRatio CONSTANT)
        Q_PROPERTY(float rotation READ rotation CONSTANT)

      public:
        PinchEvent(QPointF mid, float distance, float ratio, float rotation)
            : m_mid(mid)
            , m_distance(distance)
            , m_ratio(ratio)
            , m_rotation(rotation) {}
        float midPointX() const {
            return m_mid.x();
        }
        float midPointY() const {
            return m_mid.y();
        }
        float distance() const {
            return m_distance;
        }
        float pinchRatio() const {
            return m_ratio;
        }
        float rotation() const {
            return m_rotation;
        }

      private:
        QPointF m_mid;
        float   m_distance, m_ratio, m_rotation;
    };

    class BB_EXPORT KeyEvent : public Event {
        Q_OBJECT
        // BlackBerry 10 key codes: the character for a printing key.
        Q_PROPERTY(int key READ key CONSTANT)
        Q_PROPERTY(int keycap READ key CONSTANT)
        Q_PROPERTY(QString unicode READ unicode CONSTANT)

      public:
        KeyEvent(int key, const QString &text, Qt::KeyboardModifiers modifiers, bool pressed)
            : m_key(key)
            , m_text(text)
            , m_modifiers(modifiers)
            , m_pressed(pressed) {}
        int key() const {
            return m_key;
        }
        int keycap() const {
            return m_key;
        }
        QString unicode() const {
            return m_text;
        }
        Q_INVOKABLE bool isPressed() const {
            return m_pressed;
        }
        Q_INVOKABLE bool isAltPressed() const {
            return m_modifiers & Qt::AltModifier;
        }
        Q_INVOKABLE bool isCtrlPressed() const {
            return m_modifiers & Qt::ControlModifier;
        }
        Q_INVOKABLE bool isShiftPressed() const {
            return m_modifiers & Qt::ShiftModifier;
        }

      private:
        int                   m_key;
        QString               m_text;
        Qt::KeyboardModifiers m_modifiers;
        bool                  m_pressed;
    };

    class BB_EXPORT GestureHandler : public BaseObject {
        Q_OBJECT
      public:
        explicit GestureHandler(QObject *parent = nullptr)
            : BaseObject(parent) {}
    };

    class BB_EXPORT TapHandler : public GestureHandler {
        Q_OBJECT
      public:
        explicit TapHandler(QObject *parent = nullptr)
            : GestureHandler(parent) {}
      Q_SIGNALS:
        void tapped(bb::cascades::TapEvent *event);

        BB_BUILDER(TapHandler, GestureHandler) {
            BB_BUILDER_BODY(GestureHandler)
                BB_BUILD_SIGNAL(onTapped, tapped(bb::cascades::TapEvent *))
        };
        BB_BUILDER_END(TapHandler);
        BB_CREATE(TapHandler)
    };

    class BB_EXPORT DoubleTapHandler : public GestureHandler {
        Q_OBJECT
      public:
        explicit DoubleTapHandler(QObject *parent = nullptr)
            : GestureHandler(parent) {}
      Q_SIGNALS:
        void doubleTapped(bb::cascades::DoubleTapEvent *event);

        BB_BUILDER(DoubleTapHandler, GestureHandler) {
            BB_BUILDER_BODY(GestureHandler)
                BB_BUILD_SIGNAL(onDoubleTapped, doubleTapped(bb::cascades::DoubleTapEvent *))
        };
        BB_BUILDER_END(DoubleTapHandler);
        BB_CREATE(DoubleTapHandler)
    };

    class BB_EXPORT LongPressHandler : public GestureHandler {
        Q_OBJECT
      public:
        explicit LongPressHandler(QObject *parent = nullptr)
            : GestureHandler(parent) {}
      Q_SIGNALS:
        void longPressed(bb::cascades::LongPressEvent *event);

        BB_BUILDER(LongPressHandler, GestureHandler) {
            BB_BUILDER_BODY(GestureHandler)
                BB_BUILD_SIGNAL(onLongPressed, longPressed(bb::cascades::LongPressEvent *))
        };
        BB_BUILDER_END(LongPressHandler);
        BB_CREATE(LongPressHandler)
    };

    class BB_EXPORT PinchHandler : public GestureHandler {
        Q_OBJECT
      public:
        explicit PinchHandler(QObject *parent = nullptr)
            : GestureHandler(parent) {}
      Q_SIGNALS:
        void pinchStarted(bb::cascades::PinchEvent *event);
        void pinchUpdated(bb::cascades::PinchEvent *event);
        void pinchEnded(bb::cascades::PinchEvent *event);
        void pinchCancelled();

        BB_BUILDER(PinchHandler, GestureHandler) {
            BB_BUILDER_BODY(GestureHandler)
                BB_BUILD_SIGNAL(onPinchStarted, pinchStarted(bb::cascades::PinchEvent *))
                    BB_BUILD_SIGNAL(onPinchUpdated, pinchUpdated(bb::cascades::PinchEvent *))
                        BB_BUILD_SIGNAL(onPinchEnded, pinchEnded(bb::cascades::PinchEvent *))
        };
        BB_BUILDER_END(PinchHandler);
        BB_CREATE(PinchHandler)
    };

    class BB_EXPORT KeyListener : public BaseObject {
        Q_OBJECT
      public:
        explicit KeyListener(QObject *parent = nullptr)
            : BaseObject(parent) {}
      Q_SIGNALS:
        void keyPressed(bb::cascades::KeyEvent *event);
        void keyReleased(bb::cascades::KeyEvent *event);
        void keyLongPressed(bb::cascades::KeyEvent *event);
        void keyEvent(bb::cascades::KeyEvent *event);

        BB_BUILDER(KeyListener, BaseObject) {
            BB_BUILDER_BODY(BaseObject)
                BB_BUILD_SIGNAL(onKeyPressed, keyPressed(bb::cascades::KeyEvent *))
                    BB_BUILD_SIGNAL(onKeyReleased, keyReleased(bb::cascades::KeyEvent *))
                        BB_BUILD_SIGNAL(onKeyLongPressed, keyLongPressed(bb::cascades::KeyEvent *))
                            BB_BUILD_SIGNAL(onKeyEvent, keyEvent(bb::cascades::KeyEvent *))
        };
        BB_BUILDER_END(KeyListener);
        BB_CREATE(KeyListener)
    };

    class BB_EXPORT AbstractShortcut : public BaseObject {
        Q_OBJECT
        BB_PROP(bool, enabled, Enabled, true);

      public:
        explicit AbstractShortcut(QObject *parent = nullptr)
            : BaseObject(parent) {}
      Q_SIGNALS:
        void triggered();

        BB_BUILDER(AbstractShortcut, BaseObject) {
            BB_BUILDER_BODY(BaseObject) BB_BUILD(enabled, bool, setEnabled)
                BB_BUILD_SIGNAL(onTriggered, triggered())
        };
    };

    class BB_EXPORT Shortcut : public AbstractShortcut {
        Q_OBJECT
        BB_PROP(QString, key, Key, {});

      public:
        explicit Shortcut(QObject *parent = nullptr)
            : AbstractShortcut(parent) {}

        BB_BUILDER(Shortcut, AbstractShortcut) {
            BB_BUILDER_BODY(AbstractShortcut) BB_BUILD(key, const QString &, setKey)
        };
        BB_BUILDER_END(Shortcut);
        BB_CREATE(Shortcut)
    };

    class BB_EXPORT SystemShortcut : public AbstractShortcut {
        Q_OBJECT
        BB_PROP(bb::cascades::SystemShortcuts::Type, type, Type, SystemShortcuts::BackButton);

      public:
        explicit SystemShortcut(QObject *parent = nullptr)
            : AbstractShortcut(parent) {}

        BB_BUILDER(SystemShortcut, AbstractShortcut) {
            BB_BUILDER_BODY(AbstractShortcut) BB_BUILD(type, SystemShortcuts::Type, setType)
        };
        BB_BUILDER_END(SystemShortcut);
        BB_CREATE(SystemShortcut)
    };

    class BB_EXPORT DeviceShortcut : public AbstractShortcut {
        Q_OBJECT
        BB_PROP(bb::cascades::DeviceShortcuts::Type, type, Type, DeviceShortcuts::BackTap);

      public:
        explicit DeviceShortcut(QObject *parent = nullptr)
            : AbstractShortcut(parent) {}

        BB_BUILDER(DeviceShortcut, AbstractShortcut) {
            BB_BUILDER_BODY(AbstractShortcut) BB_BUILD(type, DeviceShortcuts::Type, setType)
        };
        BB_BUILDER_END(DeviceShortcut);
        BB_CREATE(DeviceShortcut)
    };

}

#endif
