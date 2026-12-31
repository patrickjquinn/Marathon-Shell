#ifndef BB_CASCADES_LISTVIEW_H
#define BB_CASCADES_LISTVIEW_H

#include <bb/cascades/action.h>
#include <bb/cascades/container.h>
#include <bb/cascades/datamodel.h>
#include <QQmlComponent>

namespace bb::cascades {

    class ListEngine;
    class ListView;
    class Scroller;

    class BB_EXPORT ScrollViewProperties : public BaseObject {
        Q_OBJECT
        BB_PROP(bb::cascades::ScrollMode::Type, scrollMode, ScrollMode, ScrollMode::Vertical);
        BB_PROP(bool, pinchToZoomEnabled, PinchToZoomEnabled, false);
        BB_PROP(float, minContentScale, MinContentScale, 1);
        BB_PROP(float, maxContentScale, MaxContentScale, 1);
        BB_PROP(float, initialScalingMethod, InitialScalingMethod, 0);
        BB_PROP(bb::cascades::OverScrollEffectMode::Type, overScrollEffectMode,
                OverScrollEffectMode, OverScrollEffectMode::Default);

      public:
        explicit ScrollViewProperties(QObject *parent = nullptr)
            : BaseObject(parent) {}
    };

    class BB_EXPORT ScrollView : public Control {
        Q_OBJECT
        Q_PROPERTY(
            bb::cascades::Control *content READ content WRITE setContent NOTIFY contentChanged)
        Q_PROPERTY(bb::cascades::ScrollViewProperties *scrollViewProperties READ
                       scrollViewProperties CONSTANT)
        Q_PROPERTY(QRectF viewableArea READ viewableArea NOTIFY viewableAreaChanged)
        Q_PROPERTY(float contentScale READ contentScale NOTIFY contentScaleChanged)
        BB_PROP(bb::cascades::ScrollRole::Type, scrollRole, ScrollRole, ScrollRole::Default);
        Q_CLASSINFO("DefaultProperty", "content")

      public:
        explicit ScrollView(QObject *parent = nullptr);
        Control *content() const {
            return m_content;
        }
        void                  setContent(bb::cascades::Control *content);
        ScrollViewProperties *scrollViewProperties() const {
            return m_properties;
        }
        QRectF viewableArea() const;
        float  contentScale() const {
            return m_scale;
        }
        Q_INVOKABLE void
        scrollToPoint(float x, float y,
                      bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);
        Q_INVOKABLE void
        scrollToPosition(bb::cascades::ScrollPosition::Type  position,
                         bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);
        Q_INVOKABLE void
        zoomToPoint(float x, float y, float scale,
                    bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);
        Q_INVOKABLE void
        resetViewableArea(bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);

      Q_SIGNALS:
        void contentChanged(bb::cascades::Control *content);
        void viewableAreaChanged(const QRectF &viewableArea);
        void viewableAreaChanging(const QRectF &viewableArea, float contentScale);
        void contentScaleChanged(float contentScale);

      protected:
        QSizeF contentSize(const QSizeF &available) override;
        void   arrange(const QSizeF &size) override;

      private:
        void                  setScale(float scale, QPointF about);

        Scroller             *m_scroller;
        ScrollViewProperties *m_properties;
        QPointer<Control>     m_content;
        float                 m_scale = 1, m_pinchedFrom = 1;

        BB_BUILDER(ScrollView, Control){
            BB_BUILDER_BODY(Control) BB_BUILD(content, Control *, setContent) BuilderType &
            scrollMode(ScrollMode::Type mode){
                this->instance().scrollViewProperties()->setScrollMode(mode);
        return this->builder();
    }
};
BB_BUILDER_END(ScrollView);
static Builder create(Control *content = nullptr) {
    return Builder(new ScrollView).content(content);
}
}
;

class BB_EXPORT ListLayout : public UIObject {
    Q_OBJECT
  public:
    explicit ListLayout(QObject *parent = nullptr)
        : UIObject(parent) {}
  Q_SIGNALS:
    void changed();

  protected:
    void invalidateLayout() {
        Q_EMIT changed();
    }
};

class BB_EXPORT StackListLayout : public ListLayout {
    Q_OBJECT
    BB_LAYOUT_PROP(bb::cascades::LayoutOrientation::Type, orientation, Orientation,
                   LayoutOrientation::TopToBottom);
    BB_LAYOUT_PROP(bb::cascades::ListHeaderMode::Type, headerMode, HeaderMode,
                   ListHeaderMode::Standard);

  public:
    explicit StackListLayout(QObject *parent = nullptr)
        : ListLayout(parent) {}

    BB_BUILDER(StackListLayout, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(orientation, LayoutOrientation::Type, setOrientation)
            BB_BUILD(headerMode, ListHeaderMode::Type, setHeaderMode)
    };
    BB_BUILDER_END(StackListLayout);
    BB_CREATE(StackListLayout)
};

class BB_EXPORT GridListLayout : public ListLayout {
    Q_OBJECT
    BB_LAYOUT_PROP(int, columnCount, ColumnCount, 3);
    BB_LAYOUT_PROP(float, cellAspectRatio, CellAspectRatio, 1);
    BB_LAYOUT_PROP(float, horizontalCellSpacing, HorizontalCellSpacing, 0);
    BB_LAYOUT_PROP(float, verticalCellSpacing, VerticalCellSpacing, 0);
    BB_LAYOUT_PROP(float, spacingBeforeHeader, SpacingBeforeHeader, 0);
    BB_LAYOUT_PROP(float, spacingAfterHeader, SpacingAfterHeader, 0);
    BB_LAYOUT_PROP(bb::cascades::ListHeaderMode::Type, headerMode, HeaderMode,
                   ListHeaderMode::Standard);
    BB_LAYOUT_PROP(bb::cascades::LayoutOrientation::Type, orientation, Orientation,
                   LayoutOrientation::TopToBottom);

  public:
    explicit GridListLayout(QObject *parent = nullptr)
        : ListLayout(parent) {}

    BB_BUILDER(GridListLayout, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(columnCount, int, setColumnCount)
            BB_BUILD(cellAspectRatio, float, setCellAspectRatio)
                BB_BUILD(horizontalCellSpacing, float, setHorizontalCellSpacing)
                    BB_BUILD(verticalCellSpacing, float, setVerticalCellSpacing)
                        BB_BUILD(headerMode, ListHeaderMode::Type, setHeaderMode)
    };
    BB_BUILDER_END(GridListLayout);
    BB_CREATE(GridListLayout)
};

// What an item of a type looks like: its content is made once per item
// on screen and used again for others as the list scrolls.
class BB_EXPORT ListItemComponent : public UIObject {
    Q_OBJECT
    BB_PROP(QString, type, Type, {});
    BB_PROP(QQmlComponent *, content, Content, nullptr);
    Q_CLASSINFO("DefaultProperty", "content")

  public:
    explicit ListItemComponent(QObject *parent = nullptr)
        : UIObject(parent) {}
};

// The attached ListItem of an item's root control.
class BB_EXPORT ListItemProperties : public QObject {
    Q_OBJECT
    Q_PROPERTY(bb::cascades::ListView *view READ view NOTIFY viewChanged)
    Q_PROPERTY(QVariantList indexPath READ indexPath NOTIFY indexPathChanged)
    Q_PROPERTY(int indexInSection READ indexInSection NOTIFY indexPathChanged)
    Q_PROPERTY(int sectionSize READ sectionSize NOTIFY indexPathChanged)
    Q_PROPERTY(QVariant data READ data NOTIFY dataChanged)
    Q_PROPERTY(bool selected READ isSelected NOTIFY selectionChanged)
    Q_PROPERTY(bool active READ isActive NOTIFY activationChanged)
    Q_PROPERTY(bool initialized READ isInitialized NOTIFY initializedChanged)
    Q_PROPERTY(bb::cascades::ListItemComponent *component READ component CONSTANT)

  public:
    explicit ListItemProperties(QObject *parent)
        : QObject(parent) {}
    ListView *view() const {
        return m_view;
    }
    QVariantList indexPath() const {
        return m_indexPath;
    }
    int indexInSection() const {
        return m_indexPath.isEmpty() ? -1 : m_indexPath.last().toInt();
    }
    int      sectionSize() const;
    QVariant data() const {
        return m_data;
    }
    bool isSelected() const {
        return m_selected;
    }
    bool isActive() const {
        return m_active;
    }
    bool isInitialized() const {
        return m_initialized;
    }
    ListItemComponent *component() const {
        return m_component;
    }

  Q_SIGNALS:
    void viewChanged();
    void indexPathChanged(const QVariantList &indexPath);
    void dataChanged(const QVariant &data);
    void selectionChanged(bool selected);
    void activationChanged(bool active);
    void initializedChanged(bool initialized);

  private:
    friend class ListEngine;
    ListView          *m_view      = nullptr;
    ListItemComponent *m_component = nullptr;
    QVariantList       m_indexPath;
    QVariant           m_data;
    bool               m_selected = false, m_active = false, m_initialized = false;
};

class BB_EXPORT ListItem : public QObject {
    Q_OBJECT
    QML_ATTACHED(ListItemProperties)
  public:
    static ListItemProperties *qmlAttachedProperties(QObject *object) {
        return new ListItemProperties(object);
    }
};

// A C++ item that wants to know its state.
class BB_EXPORT ListItemListener {
  public:
    virtual ~ListItemListener()                       = default;
    virtual void select(bool select)                  = 0;
    virtual void reset(bool selected, bool activated) = 0;
    virtual void activate(bool activate)              = 0;
};

// Makes a list's items in C++ instead of ListItemComponents.
class BB_EXPORT ListItemProvider : public BaseObject {
    Q_OBJECT
  public:
    explicit ListItemProvider(QObject *parent = nullptr)
        : BaseObject(parent) {}
    virtual VisualNode *createItem(ListView *list, const QString &type)                 = 0;
    virtual void        updateItem(ListView *list, VisualNode *listItem, const QString &type,
                                   const QVariantList &indexPath, const QVariant &data) = 0;
};

// Says where a list is and whether it moves.
class BB_EXPORT ListScrollStateHandler : public BaseObject {
    Q_OBJECT
    Q_PROPERTY(bool atBeginning READ isAtBeginning NOTIFY atBeginningChanged)
    Q_PROPERTY(bool atEnd READ isAtEnd NOTIFY atEndChanged)
    Q_PROPERTY(bool scrolling READ isScrolling NOTIFY scrollingChanged)
    Q_PROPERTY(QVariantList firstVisibleItem READ firstVisibleItem NOTIFY firstVisibleItemChanged)

  public:
    explicit ListScrollStateHandler(QObject *parent = nullptr)
        : BaseObject(parent) {}
    bool isAtBeginning() const {
        return m_atBeginning;
    }
    bool isAtEnd() const {
        return m_atEnd;
    }
    bool isScrolling() const {
        return m_scrolling;
    }
    QVariantList firstVisibleItem() const {
        return m_first;
    }
    void update(bool atBeginning, bool atEnd, bool scrolling, const QVariantList &first);

  Q_SIGNALS:
    void atBeginningChanged(bool atBeginning);
    void atEndChanged(bool atEnd);
    void scrollingChanged(bool scrolling);
    void firstVisibleItemChanged(const QVariantList &firstVisibleItem);

  private:
    bool         m_atBeginning = true, m_atEnd = false, m_scrolling = false;
    QVariantList m_first;
};

class BB_EXPORT ListView : public Control {
    Q_OBJECT
    Q_PROPERTY(bb::cascades::DataModel *dataModel READ dataModel WRITE setDataModel RESET
                   resetDataModel NOTIFY dataModelChanged)
    Q_PROPERTY(bb::cascades::ListLayout *layout READ layout WRITE setLayout NOTIFY layoutChanged)
    Q_PROPERTY(QQmlListProperty<QObject> listItemComponents READ listItemComponentsList CONSTANT)
    BB_OBJECT_PROP(bb::cascades::ListItemProvider, listItemProvider, ListItemProvider);
    BB_OBJECT_PROP(bb::cascades::MultiSelectHandler, multiSelectHandler, MultiSelectHandler);
    BB_OBJECT_PROP(bb::cascades::MultiSelectActionItem, multiSelectAction, MultiSelectActionItem);
    BB_PROP(bb::cascades::ScrollIndicatorMode::Type, scrollIndicatorMode, ScrollIndicatorMode,
            ScrollIndicatorMode::Default);
    BB_PROP(bb::cascades::ScrollRole::Type, scrollRole, ScrollRole, ScrollRole::Default);
    BB_PROP(bb::cascades::SnapMode::Type, snapMode, SnapMode, SnapMode::Default);
    BB_PROP(bb::cascades::FlickMode::Type, flickMode, FlickMode, FlickMode::Default);
    BB_PROP(bb::cascades::ListViewStickToEdgePolicy::Type, stickToEdgePolicy, StickToEdgePolicy,
            ListViewStickToEdgePolicy::Default);
    BB_PROP(bool, bufferedScrollingEnabled, BufferedScrollingEnabled, true);
    BB_LAYOUT_PROP(float, leftPadding, LeftPadding, 0);
    BB_LAYOUT_PROP(float, topPadding, TopPadding, 0);
    BB_LAYOUT_PROP(float, rightPadding, RightPadding, 0);
    BB_LAYOUT_PROP(float, bottomPadding, BottomPadding, 0);
    Q_PROPERTY(bb::cascades::Control *leadingVisual READ leadingVisual WRITE setLeadingVisual NOTIFY
                   leadingVisualChanged)
    BB_PROP(float, leadingVisualSnapThreshold, LeadingVisualSnapThreshold, 0);

  public:
    explicit ListView(QObject *parent = nullptr);
    ~ListView() override;

    DataModel *dataModel() const {
        return m_model;
    }
    void setDataModel(bb::cascades::DataModel *model);
    void resetDataModel() {
        setDataModel(nullptr);
    }
    ListLayout *layout() const {
        return m_layout;
    }
    void                       setLayout(bb::cascades::ListLayout *layout);
    QList<ListItemComponent *> listItemComponents() const {
        return m_components;
    }
    void                      addListItemComponent(ListItemComponent *component);
    QQmlListProperty<QObject> listItemComponentsList();
    Control                  *leadingVisual() const {
        return m_leading;
    }
    void setLeadingVisual(bb::cascades::Control *leading);

    // The type of an item: itemType() of the QML list or of a subclass, or
    // the model's.
    QString typeOf(const QVariantList &indexPath, const QVariant &data);

    Q_INVOKABLE void
    scrollToPosition(bb::cascades::ScrollPosition::Type  position,
                     bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);
    Q_INVOKABLE void
    scrollToItem(const QVariantList                 &indexPath,
                 bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);
    Q_INVOKABLE void
    scroll(float offset, bb::cascades::ScrollAnimation::Type animation = ScrollAnimation::Default);

    Q_INVOKABLE void select(const QVariantList &indexPath, bool select = true);
    Q_INVOKABLE void selectAll();
    Q_INVOKABLE void toggleSelection(const QVariantList &indexPath);
    Q_INVOKABLE void clearSelection();
    Q_INVOKABLE bool isSelected(const QVariantList &indexPath) const {
        return m_selection.contains(QVariant(indexPath));
    }
    // The first item selected, or an empty path.
    Q_INVOKABLE QVariantList selected() const {
        return m_selection.value(0).toList();
    }
    Q_INVOKABLE QVariantList selectionList() const {
        return m_selection;
    }
    // How many items exist as controls now: for tests.
    int  liveItems() const;

    void activate() override;

  Q_SIGNALS:
    void dataModelChanged(bb::cascades::DataModel *dataModel);
    void layoutChanged(bb::cascades::ListLayout *layout);
    void leadingVisualChanged(bb::cascades::Control *leadingVisual);
    // An item was tapped, or chosen with the Enter key.
    void triggered(QVariantList indexPath);
    void selectionChanged(QVariantList indexPath, bool selected);
    void selectionChangeStarted();
    void selectionChangeEnded();
    void activationChanged(QVariantList indexPath, bool active);

  protected:
    QSizeF contentSize(const QSizeF &available) override;
    void   arrange(const QSizeF &size) override;
    bool   handleKey(QKeyEvent *event) override;

  private:
    friend class ListEngine;
    ListEngine                *m_engine;
    QPointer<DataModel>        m_model;
    QPointer<ListLayout>       m_layout;
    QPointer<Control>          m_leading;
    QList<ListItemComponent *> m_components;
    QVariantList               m_selection;

    BB_BUILDER(ListView, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(dataModel, DataModel *, setDataModel)
            BB_BUILD(layout, ListLayout *, setLayout) BB_BUILD(listItemProvider, ListItemProvider *,
                                                               setListItemProvider)
                BB_BUILD(multiSelectHandler, MultiSelectHandler *, setMultiSelectHandler)
                    BB_BUILD(scrollIndicatorMode, ScrollIndicatorMode::Type, setScrollIndicatorMode)
                        BB_BUILD_SIGNAL(onTriggered, triggered(QVariantList))
    };
    BB_BUILDER_END(ListView);
    BB_CREATE(ListView)
};
}

QML_DECLARE_TYPEINFO(bb::cascades::ListItem, QML_HAS_ATTACHED_PROPERTIES)

#endif
