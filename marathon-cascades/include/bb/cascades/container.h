#ifndef BB_CASCADES_CONTAINER_H
#define BB_CASCADES_CONTAINER_H

#include <bb/cascades/control.h>
#include <QQmlComponent>

namespace bb::cascades {

    // Measures and places a container's children.
    class BB_EXPORT Layout : public UIObject {
        Q_OBJECT
      public:
        explicit Layout(QObject *parent = nullptr)
            : UIObject(parent) {}

        virtual QSizeF measure(const QList<Control *> &children, const QSizeF &available) const = 0;
        virtual void   arrange(const QList<Control *> &children, const QRectF &area) const      = 0;

      Q_SIGNALS:
        void changed();

      protected:
        void invalidateLayout() {
            Q_EMIT changed();
        }
    };

    class BB_EXPORT StackLayoutProperties : public LayoutProperties {
        Q_OBJECT
        // A share of the space left over, or -1 for the control's own size.
        BB_LAYOUT_PROP(float, spaceQuota, SpaceQuota, -1);

      public:
        explicit StackLayoutProperties(QObject *parent = nullptr)
            : LayoutProperties(parent) {}

        BB_BUILDER(StackLayoutProperties, LayoutProperties) {
            BB_BUILDER_BODY(LayoutProperties) BB_BUILD(spaceQuota, float, setSpaceQuota)
        };
        BB_BUILDER_END(StackLayoutProperties);
        BB_CREATE(StackLayoutProperties)
    };

    class BB_EXPORT StackLayout : public Layout {
        Q_OBJECT
        BB_LAYOUT_PROP(bb::cascades::LayoutOrientation::Type, orientation, Orientation,
                       LayoutOrientation::TopToBottom);

      public:
        explicit StackLayout(QObject *parent = nullptr)
            : Layout(parent) {}
        QSizeF measure(const QList<Control *> &children, const QSizeF &available) const override;
        void   arrange(const QList<Control *> &children, const QRectF &area) const override;

        BB_BUILDER(StackLayout, Layout) {
            BB_BUILDER_BODY(Layout) BB_BUILD(orientation, LayoutOrientation::Type, setOrientation)
        };
        BB_BUILDER_END(StackLayout);
        BB_CREATE(StackLayout)
    };

    class BB_EXPORT DockLayout : public Layout {
        Q_OBJECT
      public:
        explicit DockLayout(QObject *parent = nullptr)
            : Layout(parent) {}
        QSizeF measure(const QList<Control *> &children, const QSizeF &available) const override;
        void   arrange(const QList<Control *> &children, const QRectF &area) const override;

        BB_BUILDER(DockLayout, Layout) { BB_BUILDER_BODY(Layout) };
        BB_BUILDER_END(DockLayout);
        BB_CREATE(DockLayout)
    };

    class BB_EXPORT AbsoluteLayoutProperties : public LayoutProperties {
        Q_OBJECT
        BB_LAYOUT_PROP(float, positionX, PositionX, 0);
        BB_LAYOUT_PROP(float, positionY, PositionY, 0);

      public:
        explicit AbsoluteLayoutProperties(QObject *parent = nullptr)
            : LayoutProperties(parent) {}

        BB_BUILDER(AbsoluteLayoutProperties, LayoutProperties) {
            BB_BUILDER_BODY(LayoutProperties) BB_BUILD(x, float, setPositionX)
                BB_BUILD(y, float, setPositionY) BB_BUILD(positionX, float, setPositionX)
                    BB_BUILD(positionY, float, setPositionY)
        };
        BB_BUILDER_END(AbsoluteLayoutProperties);
        BB_CREATE(AbsoluteLayoutProperties)
    };

    class BB_EXPORT AbsoluteLayout : public Layout {
        Q_OBJECT
      public:
        explicit AbsoluteLayout(QObject *parent = nullptr)
            : Layout(parent) {}
        QSizeF measure(const QList<Control *> &children, const QSizeF &available) const override;
        void   arrange(const QList<Control *> &children, const QRectF &area) const override;

        BB_BUILDER(AbsoluteLayout, Layout) { BB_BUILDER_BODY(Layout) };
        BB_BUILDER_END(AbsoluteLayout);
        BB_CREATE(AbsoluteLayout)
    };

    class BB_EXPORT GridLayout : public Layout {
        Q_OBJECT
        BB_LAYOUT_PROP(int, columnCount, ColumnCount, 2);

      public:
        explicit GridLayout(QObject *parent = nullptr)
            : Layout(parent) {}
        QSizeF measure(const QList<Control *> &children, const QSizeF &available) const override;
        void   arrange(const QList<Control *> &children, const QRectF &area) const override;

        BB_BUILDER(GridLayout, Layout) {
            BB_BUILDER_BODY(Layout) BB_BUILD(columnCount, int, setColumnCount)
        };
        BB_BUILDER_END(GridLayout);
        BB_CREATE(GridLayout)

      private:
        QList<qreal> rowHeights(const QList<Control *> &children, qreal width) const;
    };

    class BB_EXPORT Container : public Control {
        Q_OBJECT
        Q_PROPERTY(QQmlListProperty<QObject> controls READ controlsList NOTIFY controlsChanged)
        Q_PROPERTY(bb::cascades::Layout *layout READ layout WRITE setLayout RESET resetLayout NOTIFY
                       layoutChanged)
        Q_PROPERTY(QVariant background READ backgroundVariant WRITE setBackgroundVariant RESET
                       resetBackground NOTIFY backgroundChanged)
        BB_LAYOUT_PROP(float, leftPadding, LeftPadding, 0);
        BB_LAYOUT_PROP(float, topPadding, TopPadding, 0);
        BB_LAYOUT_PROP(float, rightPadding, RightPadding, 0);
        BB_LAYOUT_PROP(float, bottomPadding, BottomPadding, 0);
        Q_PROPERTY(bool clipContentToBounds READ clipContentToBounds WRITE setClipContentToBounds
                       NOTIFY clipContentToBoundsChanged)
        Q_CLASSINFO("DefaultProperty", "controls")

      public:
        explicit Container(QObject *parent = nullptr);

        Q_INVOKABLE int count() const;
        Q_INVOKABLE bb::cascades::Control *at(int index) const;
        Q_INVOKABLE int                    indexOf(bb::cascades::Control *control) const;
        Q_INVOKABLE void                   add(bb::cascades::Control *control);
        Q_INVOKABLE void                   insert(int index, bb::cascades::Control *control);
        // Takes the control out and leaves it to the caller.
        Q_INVOKABLE bool          remove(bb::cascades::Control *control);
        Q_INVOKABLE void          removeAll();
        Q_INVOKABLE void          replace(int index, bb::cascades::Control *control);
        Q_INVOKABLE void          swap(int first, int second);
        QQmlListProperty<QObject> controlsList();

        Layout                   *layout() const {
            return m_layout;
        }
        Q_SLOT void setLayout(bb::cascades::Layout *layout);
        Q_SLOT void resetLayout();

        Paint       background() const {
            return m_background;
        }
        void     setBackground(const Paint &background);
        QVariant backgroundVariant() const {
            return m_backgroundVariant;
        }
        void        setBackgroundVariant(const QVariant &background);
        Q_SLOT void resetBackground() {
            setBackground(Paint());
        }

        bool clipContentToBounds() const;
        void setClipContentToBounds(bool clip);

        void setPadding(float left, float top, float right, float bottom) {
            setLeftPadding(left);
            setTopPadding(top);
            setRightPadding(right);
            setBottomPadding(bottom);
        }

      Q_SIGNALS:
        void controlAdded(bb::cascades::Control *control);
        void controlRemoved(bb::cascades::Control *control);
        void controlsChanged();
        void layoutChanged(bb::cascades::Layout *layout);
        void backgroundChanged(const QVariant &background);
        void clipContentToBoundsChanged(bool clipContentToBounds);

      protected:
        QSizeF contentSize(const QSizeF &available) override;
        void   arrange(const QSizeF &size) override;

        void   accessibilityWanted() override;

      private:
        QList<Control *> laidOut() const;
        void             restack();
        void             forget(QObject *control);

        QList<Control *> m_controls;
        QPointer<Layout> m_layout;
        Paint            m_background;
        QQuickItem      *m_spoken = nullptr;
        QVariant         m_backgroundVariant;

        BB_BUILDER(Container, Control) {
            BB_BUILDER_BODY(Control) BB_BUILD(add, Control *, add)
                BB_BUILD(layout, Layout *, setLayout)
                    BB_BUILD(background, const Paint &, setBackground)
                        BB_BUILD(left, float, setLeftPadding) BB_BUILD(top, float, setTopPadding)
                            BB_BUILD(right, float, setRightPadding)
                                BB_BUILD(bottom, float, setBottomPadding)
                                    BB_BUILD(clipContentToBounds, bool, setClipContentToBounds)
        };
        BB_BUILDER_END(Container);
        BB_CREATE(Container)
    };

    class BB_EXPORT CustomControl : public Control {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::Control *root READ root WRITE setRoot NOTIFY rootChanged)

      public:
        explicit CustomControl(QObject *parent = nullptr);
        Control *root() const {
            return m_root;
        }
        void setRoot(bb::cascades::Control *root);

      Q_SIGNALS:
        void rootChanged(bb::cascades::Control *root);

      protected:
        QSizeF contentSize(const QSizeF &available) override;
        void   arrange(const QSizeF &size) override;

      private:
        QPointer<Control> m_root;

        BB_BUILDER(CustomControl, Control) { BB_BUILDER_BODY(Control) };
        BB_BUILDER_END(CustomControl);
        BB_CREATE(CustomControl)
    };

    // A control made from a file while it is wanted.
    class BB_EXPORT ControlDelegate : public CustomControl {
        Q_OBJECT
        BB_PROP(QUrl, source, Source, {});
        BB_PROP(QQmlComponent *, sourceComponent, SourceComponent, nullptr);
        BB_PROP(bool, delegateActive, DelegateActive, true);
        Q_PROPERTY(bb::cascades::Control *control READ root NOTIFY controlChanged)
        Q_CLASSINFO("DefaultProperty", "sourceComponent")

      public:
        explicit ControlDelegate(QObject *parent = nullptr);
        void componentComplete() override;

      Q_SIGNALS:
        void controlChanged(bb::cascades::Control *control);

      private:
        void load();
        bool m_ready = false;
    };

    // Reports the frame its control is laid out in.
    class BB_EXPORT LayoutUpdateHandler : public BaseObject {
        Q_OBJECT
        Q_PROPERTY(QRectF layoutFrame READ layoutFrame NOTIFY layoutFrameChanged)

      public:
        explicit LayoutUpdateHandler(QObject *parent = nullptr)
            : BaseObject(parent) {}
        void   componentComplete() override;
        QRectF layoutFrame() const {
            return m_frame;
        }
      Q_SIGNALS:
        void layoutFrameChanged(const QRectF &layoutFrame);

      private:
        void   follow(Control *control);
        QRectF m_frame;

        BB_BUILDER(LayoutUpdateHandler, BaseObject) {
            BB_BUILDER_BODY(BaseObject)
                BB_BUILD_SIGNAL(onLayoutFrameChanged, layoutFrameChanged(QRectF))
        };
        BB_BUILDER_END(LayoutUpdateHandler);
        static Builder create(Control *control);
    };

}

#endif
