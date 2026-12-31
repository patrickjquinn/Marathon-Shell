#ifndef BB_CASCADES_PANE_H
#define BB_CASCADES_PANE_H

#include <bb/cascades/action.h>
#include <bb/cascades/textcontrols.h>
#include <QQmlComponent>

namespace bb::cascades {

    class NavigationPane;
    class Page;
    class Tab;

    // What a pane says to the pane that holds it.
    class BB_EXPORT PaneProperties : public UIObject {
        Q_OBJECT
      public:
        explicit PaneProperties(QObject *parent = nullptr)
            : UIObject(parent) {}
    };

    class BB_EXPORT NavigationPaneProperties : public PaneProperties {
        Q_OBJECT
        BB_OBJECT_PROP(bb::cascades::ActionItem, backButton, BackButton);

      public:
        explicit NavigationPaneProperties(QObject *parent = nullptr)
            : PaneProperties(parent) {}

        BB_BUILDER(NavigationPaneProperties, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(backButton, ActionItem *, setBackButton)
        };
        BB_BUILDER_END(NavigationPaneProperties);
        BB_CREATE(NavigationPaneProperties)
    };

    // A screenful: a page, or panes of pages.
    class BB_EXPORT AbstractPane : public UIObject {
        Q_OBJECT
        Q_PROPERTY(QQmlListProperty<QObject> shortcuts READ shortcutsList CONSTANT)
        Q_PROPERTY(QQmlListProperty<QObject> keyListeners READ keyListenersList CONSTANT)

      public:
        // The control that shows the pane.
        Control *view() const {
            return m_view;
        }
        // The page the user sees.
        virtual Page *shownPage() = 0;
        // Goes back one step inside the pane; false when there is none.
        virtual bool goBack() {
            return false;
        }
        QList<AbstractShortcut *> shortcuts() const {
            return m_view->shortcuts();
        }
        void addShortcut(AbstractShortcut *shortcut) {
            m_view->addShortcut(shortcut);
        }
        QQmlListProperty<QObject> shortcutsList() {
            return m_view->shortcutsList();
        }
        void addKeyListener(KeyListener *listener) {
            m_view->addKeyListener(listener);
        }
        QQmlListProperty<QObject> keyListenersList() {
            return m_view->keyListenersList();
        }

      protected:
        AbstractPane(Control *view, QObject *parent);

      private:
        Control *m_view;
    };

    class BB_EXPORT AbstractTitleBarKindProperties : public UIObject {
        Q_OBJECT
      public:
        explicit AbstractTitleBarKindProperties(QObject *parent = nullptr)
            : UIObject(parent) {}
    };

    class BB_EXPORT TitleBarExpandableArea : public UIObject {
        Q_OBJECT
        BB_OBJECT_PROP(bb::cascades::Control, content, Content);
        BB_PROP(bool, expanded, Expanded, false);
        BB_PROP(bb::cascades::TitleBarExpandableAreaIndicatorVisibility::Type, indicatorVisibility,
                IndicatorVisibility, TitleBarExpandableAreaIndicatorVisibility::Default);
        BB_PROP(bb::cascades::TitleBarExpandableAreaToggleArea::Type, toggleArea, ToggleArea,
                TitleBarExpandableAreaToggleArea::Default);
        Q_CLASSINFO("DefaultProperty", "content")

      public:
        explicit TitleBarExpandableArea(QObject *parent = nullptr)
            : UIObject(parent) {}
        bool isExpanded() const {
            return expanded();
        }
    };

    class BB_EXPORT FreeFormTitleBarKindProperties : public AbstractTitleBarKindProperties {
        Q_OBJECT
        BB_OBJECT_PROP(bb::cascades::Control, content, Content);
        Q_PROPERTY(
            bb::cascades::TitleBarExpandableArea *expandableArea READ expandableArea CONSTANT)
        Q_CLASSINFO("DefaultProperty", "content")

      public:
        explicit FreeFormTitleBarKindProperties(QObject *parent = nullptr)
            : AbstractTitleBarKindProperties(parent)
            , m_area(new TitleBarExpandableArea(this)) {}
        TitleBarExpandableArea *expandableArea() const {
            return m_area;
        }

      private:
        TitleBarExpandableArea *m_area;

        BB_BUILDER(FreeFormTitleBarKindProperties, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(content, Control *, setContent)
        };
        BB_BUILDER_END(FreeFormTitleBarKindProperties);
        BB_CREATE(FreeFormTitleBarKindProperties)
    };

    class BB_EXPORT TextFieldTitleBarKindProperties : public AbstractTitleBarKindProperties {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::TextField *textField READ textField CONSTANT)

      public:
        explicit TextFieldTitleBarKindProperties(QObject *parent = nullptr);
        TextField *textField() const {
            return m_field;
        }

      private:
        TextField *m_field;
    };

    class BB_EXPORT TitleBar : public UIObject {
        Q_OBJECT
        BB_PROP(QString, title, Title, {});
        BB_PROP(bb::cascades::TitleBarKind::Type, kind, Kind, TitleBarKind::Default);
        BB_OBJECT_PROP(bb::cascades::AbstractTitleBarKindProperties, kindProperties,
                       KindProperties);
        BB_OBJECT_PROP(bb::cascades::ActionItem, dismissAction, DismissAction);
        BB_OBJECT_PROP(bb::cascades::ActionItem, acceptAction, AcceptAction);
        BB_PROP(bb::cascades::ChromeVisibility::Type, visibility, Visibility,
                ChromeVisibility::Default);
        BB_PROP(bb::cascades::TitleBarAppearance::Type, appearance, Appearance,
                TitleBarAppearance::Default);
        BB_PROP(bb::cascades::TitleBarScrollBehavior::Type, scrollBehavior, ScrollBehavior,
                TitleBarScrollBehavior::Default);
        BB_PROP(QUrl, imageSource, ImageSource, {});
        BB_PROP(QUrl, backgroundImageSource, BackgroundImageSource, {});
        BB_PROP(QVariant, branding, Branding, {});
        Q_PROPERTY(QQmlListProperty<QObject> options READ optionsList CONSTANT)
        Q_PROPERTY(
            int selectedIndex READ selectedIndex WRITE setSelectedIndex NOTIFY selectedIndexChanged)
        Q_PROPERTY(bb::cascades::Option *selectedOption READ selectedOption WRITE setSelectedOption
                       NOTIFY selectedOptionChanged)
        Q_PROPERTY(QVariant selectedValue READ selectedValue NOTIFY selectedValueChanged)
        Q_CLASSINFO("DefaultProperty", "options")

      public:
        explicit TitleBar(TitleBarKind::Type kind   = TitleBarKind::Default,
                          QObject           *parent = nullptr);
        ~TitleBar() override;

        // The control that shows the bar.
        Control *view() const {
            return m_view;
        }
        SegmentedControl *segments() const {
            return m_segments;
        }
        QQmlListProperty<QObject> optionsList();
        Q_INVOKABLE void          addOption(bb::cascades::Option *option);
        Q_INVOKABLE void          removeOption(bb::cascades::Option *option);
        Q_INVOKABLE bb::cascades::Option *optionAt(int index) const;
        Q_INVOKABLE int                   optionCount() const;
        int                               selectedIndex() const;
        Q_INVOKABLE void                  setSelectedIndex(int index);
        Option                           *selectedOption() const;
        void                              setSelectedOption(bb::cascades::Option *option);
        QVariant                          selectedValue() const;
        void                              classBegin() override;
        void                              componentComplete() override;

      Q_SIGNALS:
        void selectedIndexChanged(int selectedIndex);
        void selectedOptionChanged(bb::cascades::Option *selectedOption);
        void selectedValueChanged(const QVariant &selectedValue);

      private:
        Control          *m_view;
        SegmentedControl *m_segments;

        BB_BUILDER(TitleBar, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(title, const QString &, setTitle)
                BB_BUILD(kindProperties, AbstractTitleBarKindProperties *, setKindProperties)
                    BB_BUILD(visibility, ChromeVisibility::Type, setVisibility)
                        BB_BUILD(appearance, TitleBarAppearance::Type, setAppearance)
                            BB_BUILD(scrollBehavior, TitleBarScrollBehavior::Type,
                                     setScrollBehavior)
                                BB_BUILD(acceptAction, ActionItem *, setAcceptAction)
                                    BB_BUILD(dismissAction, ActionItem *, setDismissAction)
                                        BB_BUILD(addOption, Option *, addOption)
        };
        BB_BUILDER_END(TitleBar);
        static Builder create(TitleBarKind::Type kind = TitleBarKind::Default) {
            return Builder(new TitleBar(kind));
        }
    };

    class BB_EXPORT Page : public AbstractPane {
        Q_OBJECT
        Q_PROPERTY(
            bb::cascades::Control *content READ content WRITE setContent NOTIFY contentChanged)
        BB_OBJECT_PROP(bb::cascades::TitleBar, titleBar, TitleBar);
        Q_PROPERTY(QQmlListProperty<QObject> actions READ actionsList CONSTANT)
        BB_OBJECT_PROP(bb::cascades::PaneProperties, paneProperties, PaneProperties);
        BB_PROP(bb::cascades::ChromeVisibility::Type, actionBarVisibility, ActionBarVisibility,
                ChromeVisibility::Default);
        BB_PROP(bb::cascades::ActionBarAutoHideBehavior::Type, actionBarAutoHideBehavior,
                ActionBarAutoHideBehavior, ActionBarAutoHideBehavior::Default);
        BB_PROP(bb::cascades::ActionBarFollowKeyboardPolicy::Type, actionBarFollowKeyboardPolicy,
                ActionBarFollowKeyboardPolicy, ActionBarFollowKeyboardPolicy::Default);
        BB_PROP(bb::cascades::PageResizeBehavior::Type, resizeBehavior, ResizeBehavior,
                PageResizeBehavior::Resize);
        Q_PROPERTY(bb::cascades::ActionMenuVisualState::Type actionMenuVisualState READ
                       actionMenuVisualState NOTIFY actionMenuVisualStateChanged)
        Q_CLASSINFO("DefaultProperty", "content")

      public:
        explicit Page(QObject *parent = nullptr);
        ~Page() override;

        Control *content() const {
            return m_content;
        }
        void                        setContent(bb::cascades::Control *content);
        QList<AbstractActionItem *> actions() const {
            return m_actions;
        }
        Q_INVOKABLE void addAction(bb::cascades::AbstractActionItem *action);
        void             addAction(AbstractActionItem *action, ActionBarPlacement::Type placement);
        Q_INVOKABLE void insertAction(int index, bb::cascades::AbstractActionItem *action);
        Q_INVOKABLE bool removeAction(bb::cascades::AbstractActionItem *action);
        Q_INVOKABLE void removeAllActions();
        Q_INVOKABLE int  actionCount() const {
            return m_actions.size();
        }
        Q_INVOKABLE bb::cascades::AbstractActionItem *actionAt(int index) const {
            return m_actions.value(index);
        }
        QQmlListProperty<QObject>   actionsList();
        ActionMenuVisualState::Type actionMenuVisualState() const {
            return m_menuState;
        }
        void  setActionMenuVisualState(ActionMenuVisualState::Type state);
        Page *shownPage() override {
            return this;
        }

      Q_SIGNALS:
        void contentChanged(bb::cascades::Control *content);
        void actionsChanged();
        void actionMenuVisualStateChanged(bb::cascades::ActionMenuVisualState::Type newVisualState);

      private:
        QPointer<Control>           m_content;
        QList<AbstractActionItem *> m_actions;
        ActionMenuVisualState::Type m_menuState = ActionMenuVisualState::Hidden;

        BB_BUILDER(Page, UIObject){
            BB_BUILDER_BODY(UIObject) BB_BUILD(content, Control *, setContent)
                BB_BUILD(titleBar, TitleBar *,
                         setTitleBar) BB_BUILD(paneProperties, PaneProperties *, setPaneProperties)
                    BB_BUILD(actionBarVisibility, ChromeVisibility::Type, setActionBarVisibility)
                        BB_BUILD(actionBarAutoHideBehavior, ActionBarAutoHideBehavior::Type,
                                 setActionBarAutoHideBehavior)
                            BB_BUILD(resizeBehavior, PageResizeBehavior::Type, setResizeBehavior)
                                BB_BUILD(addAction, AbstractActionItem *, addAction) BuilderType &
            addAction(AbstractActionItem * action, ActionBarPlacement::Type placement){
                this->instance().addAction(action, placement);
        return this->builder();
    } BB_BUILD(addShortcut, AbstractShortcut *, addShortcut)
};
BB_BUILDER_END(Page);
BB_CREATE(Page)
}
;

class BB_EXPORT NavigationPane : public AbstractPane {
    Q_OBJECT
    Q_PROPERTY(QQmlListProperty<QObject> panes READ pagesList CONSTANT)
    Q_PROPERTY(bb::cascades::Page *top READ top NOTIFY topChanged)
    Q_PROPERTY(bb::cascades::Page *firstPage READ firstPage NOTIFY topChanged)
    BB_PROP(bool, backButtonsVisible, BackButtonsVisible, true);
    BB_PROP(bool, peekEnabled, PeekEnabled, true);
    Q_CLASSINFO("DefaultProperty", "panes")

  public:
    explicit NavigationPane(QObject *parent = nullptr);

    Q_INVOKABLE void push(bb::cascades::Page *page);
    Q_INVOKABLE bb::cascades::Page *pop();
    // Pops down to a page in one step; the pages taken off are the caller's.
    Q_INVOKABLE QVariantList navigateTo(bb::cascades::Page *page);
    Q_INVOKABLE void         insert(int index, bb::cascades::Page *page);
    Q_INVOKABLE bool         remove(bb::cascades::Page *page);
    Q_INVOKABLE int          count() const {
        return m_pages.size();
    }
    Q_INVOKABLE bb::cascades::Page *at(int index) const {
        return m_pages.value(index);
    }
    Q_INVOKABLE int indexOf(bb::cascades::Page *page) const {
        return m_pages.indexOf(page);
    }
    Page *top() const {
        return m_pages.isEmpty() ? nullptr : m_pages.last();
    }
    Page *firstPage() const {
        return m_pages.value(0);
    }
    QList<Page *> pages() const {
        return m_pages;
    }
    QQmlListProperty<QObject> pagesList();
    Page                     *shownPage() override {
        return top();
    }
    bool goBack() override;

  Q_SIGNALS:
    void topChanged(bb::cascades::Page *page);
    void pushTransitionEnded(bb::cascades::Page *page);
    void popTransitionEnded(bb::cascades::Page *page);
    void navigateToTransitionEnded(const QVariantList &pages);
    void peekStarted();
    void peekEnded();

  private:
    friend class NavigationView;
    void             append(QObject *page);
    QList<QObject *> panes() const;
    QList<Page *>    m_pages;

    BB_BUILDER(NavigationPane, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(add, Page *, push)
            BB_BUILD(backButtonsVisible, bool, setBackButtonsVisible)
                BB_BUILD(peekEnabled, bool, setPeekEnabled)
    };
    BB_BUILDER_END(NavigationPane);
    BB_CREATE(NavigationPane)
};

// Creates its object from a file while it is active.
class BB_EXPORT Delegate : public UIObject {
    Q_OBJECT
    BB_PROP(QUrl, source, Source, {});
    BB_PROP(QQmlComponent *, sourceComponent, SourceComponent, nullptr);
    BB_PROP(bool, active, Active, false);
    Q_PROPERTY(QObject *object READ object NOTIFY objectChanged)
    Q_CLASSINFO("DefaultProperty", "sourceComponent")

  public:
    explicit Delegate(QObject *parent = nullptr);
    QObject *object() const {
        return m_object;
    }

  Q_SIGNALS:
    void objectChanged(QObject *object);

  private:
    void              load();
    QPointer<QObject> m_object;
};

class BB_EXPORT Tab : public ActionItem {
    Q_OBJECT
    BB_PROP(QString, description, Description, {});
    BB_PROP(int, unreadContentCount, UnreadContentCount, 0);
    BB_PROP(bool, newContentAvailable, NewContentAvailable, false);
    BB_OBJECT_PROP(bb::cascades::AbstractPane, content, Content);
    BB_OBJECT_PROP(bb::cascades::Delegate, delegate, Delegate);
    BB_PROP(bb::cascades::TabDelegateActivationPolicy::Type, delegateActivationPolicy,
            DelegateActivationPolicy, TabDelegateActivationPolicy::Default);
    Q_CLASSINFO("DefaultProperty", "content")

  public:
    explicit Tab(QObject *parent = nullptr)
        : ActionItem(parent) {}
    // The tab's pane, whether its own or its delegate's.
    AbstractPane *pane() const;

    BB_BUILDER(Tab, ActionItem) {
        BB_BUILDER_BODY(ActionItem) BB_BUILD(description, const QString &, setDescription)
            BB_BUILD(content, AbstractPane *, setContent)
    };
    BB_BUILDER_END(Tab);
    static Builder create(AbstractPane *content = nullptr) {
        return Builder(new Tab).content(content);
    }
};

class BB_EXPORT TabbedPane : public AbstractPane {
    Q_OBJECT
    Q_PROPERTY(QQmlListProperty<QObject> tabs READ tabsList NOTIFY tabsChanged)
    Q_PROPERTY(
        bb::cascades::Tab *activeTab READ activeTab WRITE setActiveTab NOTIFY activeTabChanged)
    Q_PROPERTY(bb::cascades::AbstractPane *activePane READ activePane NOTIFY activePaneChanged)
    BB_PROP(bool, showTabsOnActionBar, ShowTabsOnActionBar, false);
    BB_PROP(bool, peekEnabled, PeekEnabled, true);
    BB_PROP(bb::cascades::SidebarState::Type, sidebarState, SidebarState, SidebarState::Hidden);
    BB_OBJECT_PROP(bb::cascades::PaneProperties, paneProperties, PaneProperties);
    Q_CLASSINFO("DefaultProperty", "tabs")

  public:
    explicit TabbedPane(QObject *parent = nullptr);

    Q_INVOKABLE void add(bb::cascades::Tab *tab);
    Q_INVOKABLE void insert(int index, bb::cascades::Tab *tab);
    Q_INVOKABLE bool remove(bb::cascades::Tab *tab);
    Q_INVOKABLE int  count() const {
        return m_tabs.size();
    }
    Q_INVOKABLE bb::cascades::Tab *at(int index) const {
        return m_tabs.value(index);
    }
    Q_INVOKABLE int indexOf(bb::cascades::Tab *tab) const {
        return m_tabs.indexOf(tab);
    }
    QList<Tab *> tabs() const {
        return m_tabs;
    }
    QQmlListProperty<QObject> tabsList();
    Tab                      *activeTab() const {
        return m_active;
    }
    Q_INVOKABLE void setActiveTab(bb::cascades::Tab *tab);
    AbstractPane    *activePane() const;
    Page            *shownPage() override;
    bool             goBack() override;
    void             componentComplete() override;

  Q_SIGNALS:
    void tabsChanged();
    void tabAdded(bb::cascades::Tab *tab);
    void tabRemoved(bb::cascades::Tab *tab);
    void activeTabChanged(bb::cascades::Tab *activeTab);
    void activePaneChanged(bb::cascades::AbstractPane *activePane);

  private:
    void          show();

    QList<Tab *>  m_tabs;
    QPointer<Tab> m_active;

    BB_BUILDER(TabbedPane, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(add, Tab *, add)
            BB_BUILD(showTabsOnActionBar, bool, setShowTabsOnActionBar)
    };
    BB_BUILDER_END(TabbedPane);
    BB_CREATE(TabbedPane)
};

// A pane over the whole app, until it is closed.
class BB_EXPORT Sheet : public UIObject {
    Q_OBJECT
    Q_PROPERTY(
        bb::cascades::AbstractPane *content READ content WRITE setContent NOTIFY contentChanged)
    BB_PROP(bool, peekEnabled, PeekEnabled, true);
    Q_CLASSINFO("DefaultProperty", "content")

  public:
    explicit Sheet(QObject *parent = nullptr)
        : UIObject(parent) {}
    ~Sheet() override;
    AbstractPane *content() const {
        return m_content;
    }
    void             setContent(bb::cascades::AbstractPane *content);
    Q_INVOKABLE bool isOpened() const {
        return m_open;
    }

  public Q_SLOTS:
    void open();
    void close();

  Q_SIGNALS:
    void contentChanged(bb::cascades::AbstractPane *content);
    void opened();
    void closed();

  private:
    QPointer<AbstractPane> m_content;
    bool                   m_open = false;

    BB_BUILDER(Sheet, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(content, AbstractPane *, setContent)
            BB_BUILD_SIGNAL(onOpened, opened()) BB_BUILD_SIGNAL(onClosed, closed())
    };
    BB_BUILDER_END(Sheet);
    BB_CREATE(Sheet)
};

// The app's own dialog: its content over a dimmed app.
class BB_EXPORT Dialog : public UIObject {
    Q_OBJECT
    Q_PROPERTY(bb::cascades::Control *content READ content WRITE setContent NOTIFY contentChanged)
    Q_CLASSINFO("DefaultProperty", "content")

  public:
    explicit Dialog(QObject *parent = nullptr)
        : UIObject(parent) {}
    ~Dialog() override;
    Control *content() const {
        return m_content;
    }
    void setContent(bb::cascades::Control *content);
    bool isOpened() const {
        return m_open;
    }

  public Q_SLOTS:
    void open();
    void close();

  Q_SIGNALS:
    void contentChanged(bb::cascades::Control *content);
    void opened();
    void closed();

  private:
    QPointer<Control> m_content;
    bool              m_open = false;

    BB_BUILDER(Dialog, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(content, Control *, setContent)
    };
    BB_BUILDER_END(Dialog);
    BB_CREATE(Dialog)
};

// A QML component to make objects from when the app wants them.
class BB_EXPORT ComponentDefinition : public UIObject {
    Q_OBJECT
    BB_PROP(QUrl, source, Source, {});
    BB_PROP(QQmlComponent *, content, Content, nullptr);
    Q_CLASSINFO("DefaultProperty", "content")

  public:
    explicit ComponentDefinition(QObject *parent = nullptr)
        : UIObject(parent) {}
    Q_INVOKABLE QObject *createObject(QObject *parent = nullptr);

  private:
    QPointer<QQmlComponent> m_component;
};
}

#endif
