#ifndef BB_CASCADES_CONTROL_H
#define BB_CASCADES_CONTROL_H

#include <bb/cascades/action.h>
#include <QQuickItem>
#include <QRectF>

class QKeyEvent;

namespace bb::cascades {

    class NodeItem;
    class Style;

    class BB_EXPORT VisualNode : public UIObject {
        Q_OBJECT
        Q_PROPERTY(
            bool visible READ isVisible WRITE setVisible RESET resetVisible NOTIFY visibleChanged)
        Q_PROPERTY(
            bool enabled READ isEnabled WRITE setEnabled RESET resetEnabled NOTIFY enabledChanged)
        Q_PROPERTY(
            float opacity READ opacity WRITE setOpacity RESET resetOpacity NOTIFY opacityChanged)
        Q_PROPERTY(float translationX READ translationX WRITE setTranslationX RESET
                       resetTranslationX NOTIFY translationXChanged)
        Q_PROPERTY(float translationY READ translationY WRITE setTranslationY RESET
                       resetTranslationY NOTIFY translationYChanged)
        Q_PROPERTY(float scaleX READ scaleX WRITE setScaleX RESET resetScaleX NOTIFY scaleXChanged)
        Q_PROPERTY(float scaleY READ scaleY WRITE setScaleY RESET resetScaleY NOTIFY scaleYChanged)
        Q_PROPERTY(float rotationZ READ rotationZ WRITE setRotationZ RESET resetRotationZ NOTIFY
                       rotationZChanged)
        Q_PROPERTY(float pivotX READ pivotX WRITE setPivotX NOTIFY pivotXChanged)
        Q_PROPERTY(float pivotY READ pivotY WRITE setPivotY NOTIFY pivotYChanged)
        Q_PROPERTY(
            bb::cascades::TouchPropagationMode::Type touchPropagationMode READ touchPropagationMode
                WRITE setTouchPropagationMode NOTIFY touchPropagationModeChanged)
        Q_PROPERTY(bb::cascades::OverlapTouchPolicy::Type overlapTouchPolicy READ overlapTouchPolicy
                       WRITE setOverlapTouchPolicy NOTIFY overlapTouchPolicyChanged)
        Q_PROPERTY(QQmlListProperty<QObject> gestureHandlers READ gestureHandlersList CONSTANT)
        Q_PROPERTY(QQmlListProperty<QObject> animations READ animationsList CONSTANT)

      public:
        explicit VisualNode(QObject *parent = nullptr);
        ~VisualNode() override;

        // The Qt Quick item that shows this node.
        QQuickItem *item() const;

        bool        isVisible() const;
        void        setVisible(bool visible);
        bool        isEnabled() const;
        void        setEnabled(bool enabled);

        float       opacity() const {
            return m_values[Opacity];
        }
        float translationX() const {
            return m_values[TranslationX];
        }
        float translationY() const {
            return m_values[TranslationY];
        }
        float scaleX() const {
            return m_values[ScaleX];
        }
        float scaleY() const {
            return m_values[ScaleY];
        }
        float rotationZ() const {
            return m_values[RotationZ];
        }
        float pivotX() const {
            return m_pivot.x();
        }
        void  setPivotX(float x);
        float pivotY() const {
            return m_pivot.y();
        }
        void                       setPivotY(float y);

        TouchPropagationMode::Type touchPropagationMode() const {
            return m_touchPropagation;
        }
        void                     setTouchPropagationMode(TouchPropagationMode::Type mode);
        OverlapTouchPolicy::Type overlapTouchPolicy() const {
            return m_overlap;
        }
        void                    setOverlapTouchPolicy(OverlapTouchPolicy::Type policy);

        QList<GestureHandler *> gestureHandlers() const {
            return m_gestureHandlers;
        }
        void                      addGestureHandler(GestureHandler *handler);
        QQmlListProperty<QObject> gestureHandlersList();

        QList<QObject *>          animations() const {
            return m_animations;
        }
        void                      addAnimation(QObject *animation);
        QQmlListProperty<QObject> animationsList();

        // The animatable values, by property name (AbstractTransition).
        enum Value {
            Opacity,
            TranslationX,
            TranslationY,
            ScaleX,
            ScaleY,
            RotationZ,
            ValueCount
        };
        void setValue(Value which, float value, bool animate);
        // Off while an ImplicitAnimationController says so; empty for all.
        void setImplicitAnimation(const QString &property, bool enabled);

        // Whether a touch on this node may also be a tap on what holds it.
        virtual bool takesTaps() const {
            return false;
        }

      public Q_SLOTS:
        void resetVisible() {
            setVisible(true);
        }
        void resetEnabled() {
            setEnabled(true);
        }
        void setOpacity(float opacity) {
            setValue(Opacity, opacity, true);
        }
        void resetOpacity() {
            setOpacity(1);
        }
        void setTranslationX(float x) {
            setValue(TranslationX, x, true);
        }
        void resetTranslationX() {
            setTranslationX(0);
        }
        void setTranslationY(float y) {
            setValue(TranslationY, y, true);
        }
        void resetTranslationY() {
            setTranslationY(0);
        }
        void setScaleX(float scale) {
            setValue(ScaleX, scale, true);
        }
        void resetScaleX() {
            setScaleX(1);
        }
        void setScaleY(float scale) {
            setValue(ScaleY, scale, true);
        }
        void resetScaleY() {
            setScaleY(1);
        }
        void setScale(float scale) {
            setScaleX(scale);
            setScaleY(scale);
        }
        void setScale(float x, float y) {
            setScaleX(x);
            setScaleY(y);
        }
        void setTranslation(float x, float y) {
            setTranslationX(x);
            setTranslationY(y);
        }
        void setRotationZ(float degrees) {
            setValue(RotationZ, degrees, true);
        }
        void resetRotationZ() {
            setRotationZ(0);
        }

      Q_SIGNALS:
        void visibleChanged(bool visible);
        void enabledChanged(bool enabled);
        void opacityChanged(float opacity);
        void translationXChanged(float translationX);
        void translationYChanged(float translationY);
        void scaleXChanged(float scaleX);
        void scaleYChanged(float scaleY);
        void rotationZChanged(float rotationZ);
        void pivotXChanged(float pivotX);
        void pivotYChanged(float pivotY);
        void
        touchPropagationModeChanged(bb::cascades::TouchPropagationMode::Type touchPropagationMode);
        void overlapTouchPolicyChanged(bb::cascades::OverlapTouchPolicy::Type overlapTouchPolicy);
        void touch(bb::cascades::TouchEvent *event);
        void touchCapture(bb::cascades::TouchEvent *event);
        void touchEnter(bb::cascades::TouchEnterEvent *event);
        void touchExit(bb::cascades::TouchExitEvent *event);

      private:
        friend class NodeItem;
        void                       show(Value which, float value);

        NodeItem                  *m_item;
        float                      m_values[ValueCount] = {1, 0, 0, 1, 1, 0};
        QPointer<QObject>          m_running[ValueCount];
        QPointF                    m_pivot;
        bool                       m_visible          = true;
        bool                       m_enabled          = true;
        TouchPropagationMode::Type m_touchPropagation = TouchPropagationMode::Default;
        OverlapTouchPolicy::Type   m_overlap          = OverlapTouchPolicy::Deny;
        QList<GestureHandler *>    m_gestureHandlers;
        QList<QObject *>           m_animations;
        QStringList                m_notAnimated;

        BB_BUILDER(VisualNode, UIObject){
            BB_BUILDER_BODY(UIObject) BB_BUILD(visible, bool, setVisible) BB_BUILD(enabled, bool,
                                                                                   setEnabled)
                BB_BUILD(opacity, float, setOpacity) BB_BUILD(translationX, float, setTranslationX)
                    BB_BUILD(translationY, float, setTranslationY) BB_BUILD(rotationZ, float,
                                                                            setRotationZ)
                        BB_BUILD(scaleX, float, setScaleX) BB_BUILD(scaleY, float, setScaleY)
                            BB_BUILD(touchPropagationMode, TouchPropagationMode::Type,
                                     setTouchPropagationMode) BB_BUILD(overlapTouchPolicy,
                                                                       OverlapTouchPolicy::Type,
                                                                       setOverlapTouchPolicy)
                                BB_BUILD(gestureHandler, GestureHandler *, addGestureHandler)
                                    BB_BUILD(addGestureHandler, GestureHandler *, addGestureHandler)
                                        BB_BUILD(animation, QObject *, addAnimation) BuilderType &
            scale(float both){return scaleX(both).scaleY(both);
    } BuilderType &translate(float x, float y) {
        return translationX(x).translationY(y);
    }
    BB_BUILD_SIGNAL(onTouch, touch(bb::cascades::TouchEvent *))
    BB_BUILD_SIGNAL(onVisibleChanged, visibleChanged(bool))
};
}
;

// How a layout places a child: held by the child, read by its container.
class BB_EXPORT LayoutProperties : public UIObject {
    Q_OBJECT
  public:
    explicit LayoutProperties(QObject *parent = nullptr)
        : UIObject(parent) {}

  protected:
    void invalidateLayout();
};

class BB_EXPORT MarginOffsets : public BaseObject {
    Q_OBJECT
    Q_PROPERTY(float leftOffset READ leftOffset WRITE setLeftOffset NOTIFY changed)
    Q_PROPERTY(float topOffset READ topOffset WRITE setTopOffset NOTIFY changed)
    Q_PROPERTY(float rightOffset READ rightOffset WRITE setRightOffset NOTIFY changed)
    Q_PROPERTY(float bottomOffset READ bottomOffset WRITE setBottomOffset NOTIFY changed)

  public:
    explicit MarginOffsets(class Control *control);
    float leftOffset() const;
    void  setLeftOffset(float offset);
    float topOffset() const;
    void  setTopOffset(float offset);
    float rightOffset() const;
    void  setRightOffset(float offset);
    float bottomOffset() const;
    void  setBottomOffset(float offset);
  Q_SIGNALS:
    void changed();

  private:
    class Control *m_control;
};

class BB_EXPORT NavigationProperties : public BaseObject {
    Q_OBJECT
    BB_PROP(bb::cascades::NavigationFocusPolicy::Type, focusPolicy, FocusPolicy,
            NavigationFocusPolicy::Default);
    BB_PROP(bool, defaultHighlightEnabled, DefaultHighlightEnabled, true);
    Q_PROPERTY(bool wantsHighlight READ wantsHighlight NOTIFY wantsHighlightChanged)

  public:
    explicit NavigationProperties(QObject *parent)
        : BaseObject(parent) {}
    bool wantsHighlight() const {
        return m_wantsHighlight;
    }
    void setWantsHighlight(bool wants);
  Q_SIGNALS:
    void wantsHighlightChanged(bool wantsHighlight);

  private:
    bool m_wantsHighlight = false;
};

class BB_EXPORT Control : public VisualNode {
    Q_OBJECT
    BB_LAYOUT_PROP(bb::cascades::HorizontalAlignment::Type, horizontalAlignment,
                   HorizontalAlignment, HorizontalAlignment::Left);
    BB_LAYOUT_PROP(bb::cascades::VerticalAlignment::Type, verticalAlignment, VerticalAlignment,
                   VerticalAlignment::Top);
    BB_LAYOUT_PROP(float, preferredWidth, PreferredWidth, 0);
    BB_LAYOUT_PROP(float, preferredHeight, PreferredHeight, 0);
    BB_LAYOUT_PROP(float, minWidth, MinWidth, 0);
    BB_LAYOUT_PROP(float, minHeight, MinHeight, 0);
    BB_LAYOUT_PROP(float, maxWidth, MaxWidth, Unlimited);
    BB_LAYOUT_PROP(float, maxHeight, MaxHeight, Unlimited);
    Q_PROPERTY(float leftMargin READ leftMargin WRITE setLeftMargin RESET resetLeftMargin NOTIFY
                   marginChanged)
    Q_PROPERTY(
        float topMargin READ topMargin WRITE setTopMargin RESET resetTopMargin NOTIFY marginChanged)
    Q_PROPERTY(float rightMargin READ rightMargin WRITE setRightMargin RESET resetRightMargin NOTIFY
                   marginChanged)
    Q_PROPERTY(float bottomMargin READ bottomMargin WRITE setBottomMargin RESET resetBottomMargin
                   NOTIFY marginChanged)
    Q_PROPERTY(bb::cascades::MarginOffsets *margin READ margin CONSTANT)
    Q_PROPERTY(bb::cascades::LayoutProperties *layoutProperties READ layoutProperties WRITE
                   setLayoutProperties NOTIFY layoutPropertiesChanged)
    Q_PROPERTY(QQmlListProperty<QObject> contextActions READ contextActionsList CONSTANT)
    Q_PROPERTY(QQmlListProperty<QObject> keyListeners READ keyListenersList CONSTANT)
    Q_PROPERTY(QQmlListProperty<QObject> shortcuts READ shortcutsList CONSTANT)
    BB_OBJECT_PROP(bb::cascades::ContextMenuHandler, contextMenuHandler, ContextMenuHandler);
    BB_PROP(bb::cascades::FocusPolicy::Type, focusPolicy, FocusPolicy, FocusPolicy::Default);
    BB_PROP(int, focusRetentionPolicyFlags, FocusRetentionPolicyFlags, 0);
    BB_PROP(bool, implicitLayoutAnimationsEnabled, ImplicitLayoutAnimationsEnabled, true);
    BB_PROP(bb::cascades::A11yMode::Type, accessibilityMode, AccessibilityMode, A11yMode::Default);
    Q_PROPERTY(bb::cascades::NavigationProperties *navigation READ navigation CONSTANT)
    Q_PROPERTY(bool focused READ isFocused NOTIFY focusedChanged)
    Q_PROPERTY(bool locallyFocused READ isFocused NOTIFY focusedChanged)

  public:
    static constexpr float Unlimited = 1e6;

    explicit Control(QObject *parent = nullptr);

    float leftMargin() const {
        return m_margins[0];
    }
    float topMargin() const {
        return m_margins[1];
    }
    float rightMargin() const {
        return m_margins[2];
    }
    float bottomMargin() const {
        return m_margins[3];
    }
    MarginOffsets    *margin();

    LayoutProperties *layoutProperties() const {
        return m_layoutProperties;
    }
    void               setLayoutProperties(LayoutProperties *properties);

    QList<ActionSet *> contextActions() const {
        return m_contextActions;
    }
    void                      addContextActionSet(ActionSet *actions);
    QQmlListProperty<QObject> contextActionsList();
    QList<KeyListener *>      keyListeners() const {
        return m_keyListeners;
    }
    void                      addKeyListener(KeyListener *listener);
    QQmlListProperty<QObject> keyListenersList();
    QList<AbstractShortcut *> shortcuts() const {
        return m_shortcuts;
    }
    void                      addShortcut(AbstractShortcut *shortcut);
    QQmlListProperty<QObject> shortcutsList();
    NavigationProperties     *navigation();

    bool                      isFocused() const {
        return m_focused;
    }

    // The margins it was given, without those it has by default: what a
    // layout keeps clear on the sides where nothing stands beside it.
    QMarginsF insets() const;

    // The size the control wants in the space it is offered, margins apart.
    QSizeF measure(const QSizeF &available);
    // Puts the control in a slot of its container, by its alignment.
    void place(const QRectF &slot);
    // Gives the control exactly this frame.
    void   setFrame(const QRectF &frame);
    QRectF frame() const {
        return m_frame;
    }
    // Asks for another layout pass over the control and what holds it.
    void invalidateLayout();

    // What a tap from outside the finger (Enter, an accessibility tool) does.
    Q_INVOKABLE virtual void activate() {}

  public Q_SLOTS:
    void requestFocus();
    void loseFocus();
    void setLeftMargin(float margin);
    void resetLeftMargin();
    void setTopMargin(float margin);
    void resetTopMargin();
    void setRightMargin(float margin);
    void resetRightMargin();
    void setBottomMargin(float margin);
    void resetBottomMargin();
    void setPreferredSize(float width, float height) {
        setPreferredWidth(width);
        setPreferredHeight(height);
    }

  Q_SIGNALS:
    void marginChanged();
    void layoutPropertiesChanged(bb::cascades::LayoutProperties *layoutProperties);
    void focusedChanged(bool focused);
    void layoutFrameChanged(const QRectF &layoutFrame);

  protected:
    // The size of the content in the space offered.
    virtual QSizeF contentSize(const QSizeF &available);
    // Lays out the content in the control's own size.
    virtual void arrange(const QSizeF &size);
    // A key while the control has the focus; true when it was of use.
    virtual bool handleKey(QKeyEvent *event);
    void         setDefaultMargins(float horizontal, float vertical);
    void         setFocused(bool focused);
    void         setFocusItem(QQuickItem *item);

  private:
    friend class NodeItem;
    void                       setMargin(int side, float margin);

    float                      m_margins[4]        = {0, 0, 0, 0};
    float                      m_defaultMargins[4] = {0, 0, 0, 0};
    bool                       m_marginGiven[4]    = {false, false, false, false};
    MarginOffsets             *m_marginOffsets     = nullptr;
    NavigationProperties      *m_navigation        = nullptr;
    QPointer<LayoutProperties> m_layoutProperties;
    QList<ActionSet *>         m_contextActions;
    QList<KeyListener *>       m_keyListeners;
    QList<AbstractShortcut *>  m_shortcuts;
    QPointer<QQuickItem>       m_focusItem;
    QRectF                     m_frame;
    QSizeF                     m_measuredIn{-1, -1}, m_measured;
    bool                       m_arranged = false;
    bool                       m_focused  = false;

    BB_BUILDER(Control, VisualNode){
        BB_BUILDER_BODY(VisualNode) BB_BUILD(horizontal, HorizontalAlignment::Type,
                                             setHorizontalAlignment)
            BB_BUILD(vertical, VerticalAlignment::Type,
                     setVerticalAlignment) BB_BUILD(preferredWidth, float, setPreferredWidth)
                BB_BUILD(preferredHeight, float, setPreferredHeight) BB_BUILD(
                    minWidth, float, setMinWidth) BB_BUILD(minHeight, float, setMinHeight)
                    BB_BUILD(maxWidth, float, setMaxWidth) BB_BUILD(maxHeight, float, setMaxHeight)
                        BB_BUILD(leftMargin, float, setLeftMargin) BB_BUILD(topMargin, float,
                                                                            setTopMargin)
                            BB_BUILD(rightMargin, float,
                                     setRightMargin) BB_BUILD(bottomMargin, float, setBottomMargin)
                                BB_BUILD(layoutProperties, LayoutProperties *, setLayoutProperties)
                                    BB_BUILD(contextActionSet, ActionSet *, addContextActionSet)
                                        BB_BUILD(addKeyListener, KeyListener *, addKeyListener)
                                            BB_BUILD(addShortcut, AbstractShortcut *, addShortcut)
                                                BB_BUILD(focusPolicy, FocusPolicy::Type,
                                                         setFocusPolicy)
                                                    BB_BUILD(implicitLayoutAnimations, bool,
                                                             setImplicitLayoutAnimationsEnabled)
                                                        BuilderType &
        preferredSize(float width,
                      float height){return preferredWidth(width).preferredHeight(height);
} BuilderType &margins(float left, float top, float right, float bottom) {
    return leftMargin(left).topMargin(top).rightMargin(right).bottomMargin(bottom);
}
}
;
}
;

// A control drawn by one of this library's QML files.
class BB_EXPORT SkinnedControl : public Control {
    Q_OBJECT
  public:
    ~SkinnedControl() override;
    QQuickItem *skin();

  protected:
    explicit SkinnedControl(const char *skin, QObject *parent = nullptr);
    QSizeF contentSize(const QSizeF &available) override;
    void   arrange(const QSizeF &size) override;

  private:
    const char *m_name;
    QQuickItem *m_skin = nullptr;
    // While the skin is asked for its size.
    bool m_asking = false;
};
}

#endif
