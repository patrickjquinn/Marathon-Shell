#include <bb/cascades/pane.h>
#include "node.h"
#include "paneviews.h"
#include "runtime.h"
#include "scene.h"
#include "style.h"

#include <QVariantAnimation>

namespace bb::cascades {

    AbstractPane::AbstractPane(Control *view, QObject *parent)
        : UIObject(parent)
        , m_view(view) {
        view->setParent(this);
    }

    namespace {
        template <typename Pane>
        Pane *holdingPane(const QObject *object) {
            for (QObject *holder = object->parent(); holder; holder = holder->parent())
                if (auto *pane = qobject_cast<Pane *>(holder))
                    return pane;
            return nullptr;
        }
    }

    // --- The action bar ---

    ActionBarView::ActionBarView(Page *page)
        : SkinnedControl("ActionBarSkin", page)
        , m_page(page) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
    }

    void ActionBarView::rebuild(qreal width) {
        const qreal                 du     = Style::instance()->du();
        NavigationPane             *stack  = holdingPane<NavigationPane>(m_page);
        const bool                  below  = stack && stack->pages().indexOf(m_page) > 0;
        TabbedPane                 *tabbed = holdingPane<TabbedPane>(m_page);
        QVariantList                bar, overflow, last;
        QObject                    *signature = nullptr;
        QList<AbstractActionItem *> wanted;

        for (AbstractActionItem *action : m_page->actions()) {
            auto *placed = qobject_cast<ActionBarProperties *>(
                qmlAttachedPropertiesObject<ActionBar>(action, true));
            connect(placed, &ActionBarProperties::placementChanged, this,
                    &ActionBarView::invalidateLayout, Qt::UniqueConnection);
            const auto item = QVariant::fromValue<QObject *>(action);
            if (qobject_cast<DeleteActionItem *>(action))
                last << item;
            else if (placed->placement() == ActionBarPlacement::Signature && !signature)
                signature = action;
            else if (placed->placement() == ActionBarPlacement::OnBar ||
                     placed->placement() == ActionBarPlacement::Signature)
                wanted << action;
            else
                overflow << item;
        }
        m_navigation = below && stack->backButtonsVisible() ? stack : nullptr;
        m_tabbed     = !below && tabbed && tabbed->tabs().size() > 1 ? tabbed : nullptr;

        const bool  onBar = m_tabbed && m_tabbed->showTabsOnActionBar();
        const auto *menu  = Scene::instance() ? Scene::instance()->menu() : nullptr;
        m_appMenu         = menu && !below;
        qreal room        = width;
        if (m_navigation || (m_tabbed && !onBar))
            room -= 13 * du;
        if (signature)
            room -= 16 * du;
        if (!overflow.isEmpty() || !last.isEmpty() || m_appMenu)
            room -= 11 * du;
        // Tabs on the bar leave the rest of the actions to the menu.
        int slots_ = onBar ? 0 : qMax(0, int(room / (17 * du)));
        if (wanted.size() > slots_ && overflow.isEmpty() && last.isEmpty() && !m_appMenu)
            slots_ = qMax(0, int((room - 11 * du) / (17 * du)));
        QVariantList moved;
        for (qsizetype i = 0; i < wanted.size(); ++i)
            (i < slots_ ? bar : moved) << QVariant::fromValue<QObject *>(wanted[i]);
        overflow = moved + overflow + last;

        m_actions   = bar;
        m_overflow  = overflow;
        m_signature = signature;
        Q_EMIT rebuilt();
    }

    bool ActionBarView::isNeeded() const {
        return m_selecting || !m_actions.isEmpty() || m_signature || hasMenu() || m_navigation ||
            m_tabbed;
    }

    QObject *ActionBarView::backAction() const {
        const auto *properties = qobject_cast<NavigationPaneProperties *>(m_page->paneProperties());
        return properties ? properties->backButton() : nullptr;
    }

    QObject *ActionBarView::activeTab() const {
        return m_tabbed ? m_tabbed->activeTab() : nullptr;
    }

    QVariantList ActionBarView::tabs() const {
        QVariantList tabs;
        if (m_tabbed && m_tabbed->showTabsOnActionBar())
            for (Tab *tab : m_tabbed->tabs())
                tabs << QVariant::fromValue<QObject *>(tab);
        return tabs;
    }

    void ActionBarView::setSelecting(MultiSelectHandler *handler) {
        m_selecting = handler;
        invalidateLayout();
        Q_EMIT rebuilt();
    }

    void ActionBarView::trigger(QObject *action) {
        static_cast<AbstractActionItem *>(action)->trigger();
    }

    void ActionBarView::goBack() {
        Scene::instance()->goBack();
    }

    void ActionBarView::openMenu() {
        auto *drawer  = new Drawer;
        drawer->items = m_overflow;
        if (const MenuDefinition *menu = Scene::instance()->menu(); menu && m_appMenu) {
            for (AbstractActionItem *action : menu->actions())
                drawer->more << QVariant::fromValue<QObject *>(action);
            if (menu->settingsAction())
                drawer->more << QVariant::fromValue<QObject *>(menu->settingsAction());
            if (menu->helpAction())
                drawer->more << QVariant::fromValue<QObject *>(menu->helpAction());
        }
        m_page->setActionMenuVisualState(ActionMenuVisualState::VisibleFull);
        connect(drawer, &Drawer::dismissed, m_page,
                [page = m_page] { page->setActionMenuVisualState(ActionMenuVisualState::Hidden); });
        connect(drawer, &Drawer::picked, this, &ActionBarView::trigger);
        Scene::instance()->openDrawer(drawer);
    }

    void ActionBarView::openTabs() {
        auto *drawer    = new Drawer;
        drawer->left    = true;
        drawer->current = m_tabbed->activeTab();
        for (Tab *tab : m_tabbed->tabs())
            drawer->items << QVariant::fromValue<QObject *>(tab);
        TabbedPane *tabbed = m_tabbed;
        tabbed->setSidebarState(SidebarState::VisibleFull);
        connect(drawer, &Drawer::dismissed, tabbed,
                [tabbed] { tabbed->setSidebarState(SidebarState::Hidden); });
        connect(drawer, &Drawer::picked, this, &ActionBarView::pickTab);
        Scene::instance()->openDrawer(drawer);
    }

    void ActionBarView::pickTab(QObject *tab) {
        auto *picked = static_cast<Tab *>(tab);
        m_tabbed->setActiveTab(picked);
        picked->trigger();
    }

    void ActionBarView::stopSelecting() {
        if (m_selecting)
            m_selecting->cancel();
    }

    // --- The title bar ---

    TextFieldTitleBarKindProperties::TextFieldTitleBarKindProperties(QObject *parent)
        : AbstractTitleBarKindProperties(parent)
        , m_field(new TextField(this)) {}

    TitleBarView::TitleBarView(TitleBar *bar)
        : SkinnedControl("TitleBarSkin", bar)
        , m_bar(bar) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        connect(bar, &TitleBar::kindChanged, this, &TitleBarView::invalidateLayout);
        connect(bar, &TitleBar::kindPropertiesChanged, this, &TitleBarView::invalidateLayout);
        connect(bar, &TitleBar::visibilityChanged, this, &TitleBarView::invalidateLayout);
        connect(bar, &TitleBar::acceptActionChanged, this, &TitleBarView::invalidateLayout);
        connect(bar, &TitleBar::dismissActionChanged, this, &TitleBarView::invalidateLayout);
    }

    Control *TitleBarView::inner() const {
        if (m_bar->kind() == TitleBarKind::Segmented)
            return m_bar->segments();
        if (const auto *form =
                qobject_cast<FreeFormTitleBarKindProperties *>(m_bar->kindProperties()))
            return form->content();
        if (const auto *field =
                qobject_cast<TextFieldTitleBarKindProperties *>(m_bar->kindProperties()))
            return field->textField();
        return nullptr;
    }

    void TitleBarView::adopt() {
        m_bar->segments()->item()->setVisible(m_bar->kind() == TitleBarKind::Segmented);
        for (Control *control :
             {inner(), [this]() -> Control * {
                  const auto *form =
                      qobject_cast<FreeFormTitleBarKindProperties *>(m_bar->kindProperties());
                  return form ? form->expandableArea()->content() : nullptr;
              }()})
            if (control && control->item()->parentItem() != item()) {
                control->item()->setParentItem(item());
                control->item()->setZ(1);
                if (const auto *form =
                        qobject_cast<FreeFormTitleBarKindProperties *>(m_bar->kindProperties()))
                    connect(form->expandableArea(), &TitleBarExpandableArea::expandedChanged, this,
                            &TitleBarView::invalidateLayout, Qt::UniqueConnection);
            }
    }

    QSizeF TitleBarView::contentSize(const QSizeF &available) {
        adopt();
        const qreal bar    = 11 * Style::instance()->du();
        qreal       height = m_bar->acceptAction() || m_bar->dismissAction() || !inner() ? bar : 0;
        if (Control *control = inner())
            height += qMax(bar, control->measure({available.width(), Unlimited}).height());
        if (const auto *form =
                qobject_cast<FreeFormTitleBarKindProperties *>(m_bar->kindProperties()))
            if (Control *area = form->expandableArea()->content();
                area && form->expandableArea()->expanded())
                height += area->measure({available.width(), Unlimited}).height();
        return {available.width(), height};
    }

    void TitleBarView::arrange(const QSizeF &size) {
        adopt();
        SkinnedControl::arrange(size);
        const qreal du  = Style::instance()->du();
        const qreal bar = 11 * du;
        qreal       y   = m_bar->acceptAction() || m_bar->dismissAction() ? bar : 0;
        Control    *own = inner();
        if (own) {
            const qreal  height = qMax(bar, own->measure({size.width(), Unlimited}).height());
            const QRectF row(0, y, size.width(), height);
            if (m_bar->kind() == TitleBarKind::FreeForm || qobject_cast<Container *>(own))
                own->setFrame(row);
            else
                own->place(row.adjusted(1.5 * du, 0, -1.5 * du, 0) -
                           QMarginsF(0, (height - own->measure(row.size()).height()) / 2, 0, 0));
            y += height;
        }
        if (const auto *form =
                qobject_cast<FreeFormTitleBarKindProperties *>(m_bar->kindProperties()))
            if (Control *area = form->expandableArea()->content()) {
                area->item()->setVisible(form->expandableArea()->expanded());
                if (form->expandableArea()->expanded())
                    area->setFrame(
                        {0, y, size.width(), area->measure({size.width(), Unlimited}).height()});
            }
    }

    TitleBar::TitleBar(TitleBarKind::Type kind, QObject *parent)
        : UIObject(parent)
        , m_view(nullptr)
        , m_segments(new SegmentedControl(this)) {
        setKind(kind);
        m_view = new TitleBarView(this);
        connect(m_segments, &SegmentedControl::selectedIndexChanged, this,
                &TitleBar::selectedIndexChanged);
        connect(m_segments, &SegmentedControl::selectedOptionChanged, this,
                &TitleBar::selectedOptionChanged);
        connect(m_segments, &SegmentedControl::selectedValueChanged, this,
                &TitleBar::selectedValueChanged);
    }

    TitleBar::~TitleBar() {
        delete m_view;
    }

    QQmlListProperty<QObject> TitleBar::optionsList() {
        return m_segments->optionsList();
    }

    // The segments say what is chosen once the bar is whole.
    void TitleBar::classBegin() {
        static_cast<QQmlParserStatus *>(m_segments)->classBegin();
    }

    void TitleBar::componentComplete() {
        m_segments->componentComplete();
        UIObject::componentComplete();
    }

    void TitleBar::addOption(Option *option) {
        m_segments->add(option);
    }

    void TitleBar::removeOption(Option *option) {
        m_segments->remove(option);
    }

    Option *TitleBar::optionAt(int index) const {
        return m_segments->at(index);
    }

    int TitleBar::optionCount() const {
        return m_segments->count();
    }

    int TitleBar::selectedIndex() const {
        return m_segments->selectedIndex();
    }

    void TitleBar::setSelectedIndex(int index) {
        m_segments->setSelectedIndex(index);
    }

    Option *TitleBar::selectedOption() const {
        return m_segments->selectedOption();
    }

    void TitleBar::setSelectedOption(Option *option) {
        m_segments->setSelectedOption(option);
    }

    QVariant TitleBar::selectedValue() const {
        return m_segments->selectedValue();
    }

    // --- Page ---

    void PageView::setPage(Page *page) {
        m_page              = page;
        m_actionBar         = new ActionBarView(page);
        const auto recolour = [this] {
            static_cast<NodeItem *>(item())->setBackground(Color(Style::instance()->background()));
        };
        connect(Style::instance(), &Style::changed, this, recolour);
        recolour();
        m_actionBar->item()->setParentItem(item());
        m_actionBar->item()->setZ(2);
    }

    void PageView::arrange(const QSizeF &size) {
        QRectF area({0, 0}, size);

        if (TitleBar *bar = m_page->titleBar()) {
            Control   *view  = bar->view();
            const bool shown = bar->visibility() != ChromeVisibility::Hidden;
            if (view->item()->parentItem() != item()) {
                view->item()->setParentItem(item());
                view->item()->setZ(2);
            }
            view->item()->setVisible(shown);
            if (shown) {
                const qreal height = view->measure({size.width(), Unlimited}).height();
                view->setFrame({0, 0, size.width(), height});
                if (bar->visibility() != ChromeVisibility::Overlay)
                    area.setTop(height);
            }
        }

        m_actionBar->rebuild(size.width());
        const auto visibility = m_page->actionBarVisibility();
        const bool shown      = visibility != ChromeVisibility::Hidden && m_actionBar->isNeeded();
        m_actionBar->item()->setVisible(shown);
        if (shown) {
            const qreal height = m_actionBar->measure({size.width(), Unlimited}).height();
            m_actionBar->setFrame({0, size.height() - height, size.width(), height});
            if (visibility != ChromeVisibility::Overlay)
                area.setBottom(size.height() - height);
        }

        if (Control *content = m_page->content())
            content->setFrame(area);
    }

    Page::Page(QObject *parent)
        : AbstractPane(new PageView, parent) {
        static_cast<PageView *>(view())->setPage(this);
        const auto again = [this] { view()->invalidateLayout(); };
        connect(this, &Page::actionsChanged, this, again);
        connect(this, &Page::actionBarVisibilityChanged, this, again);
        connect(this, &Page::panePropertiesChanged, this, again);
        connect(this, &Page::titleBarChanged, this, again);
    }

    Page::~Page() {
        delete static_cast<PageView *>(view())->actionBar();
    }

    void Page::setContent(Control *content) {
        if (m_content == content)
            return;
        if (m_content) {
            m_content->item()->setParentItem(nullptr);
            m_content->deleteLater();
        }
        m_content = content;
        if (content) {
            content->setParent(this);
            content->item()->setParentItem(view()->item());
        }
        view()->invalidateLayout();
        Q_EMIT contentChanged(content);
    }

    void Page::addAction(AbstractActionItem *action) {
        insertAction(m_actions.size(), action);
    }

    void Page::addAction(AbstractActionItem *action, ActionBarPlacement::Type placement) {
        ActionBar::setPlacement(action, placement);
        addAction(action);
    }

    void Page::insertAction(int index, AbstractActionItem *action) {
        action->setParent(this);
        m_actions.insert(qBound(0, index, m_actions.size()), action);
        connect(action, &QObject::destroyed, this, [this](QObject *gone) {
            m_actions.removeIf([gone](QObject *a) { return a == gone; });
            Q_EMIT actionsChanged();
        });
        Q_EMIT actionsChanged();
    }

    bool Page::removeAction(AbstractActionItem *action) {
        if (!m_actions.removeOne(action))
            return false;
        disconnect(action, nullptr, this, nullptr);
        action->setParent(nullptr);
        Q_EMIT actionsChanged();
        return true;
    }

    void Page::removeAllActions() {
        for (AbstractActionItem *action : std::exchange(m_actions, {})) {
            disconnect(action, nullptr, this, nullptr);
            action->deleteLater();
        }
        Q_EMIT actionsChanged();
    }

    QQmlListProperty<QObject> Page::actionsList() {
        return listProperty<Page, AbstractActionItem, &Page::addAction, &Page::actions>(this);
    }

    void Page::setActionMenuVisualState(ActionMenuVisualState::Type state) {
        if (m_menuState == state)
            return;
        m_menuState = state;
        Q_EMIT actionMenuVisualStateChanged(state);
    }

    // --- NavigationPane ---

    NavigationView::NavigationView() {
        connect(this, &VisualNode::touch, this, &NavigationView::follow);
    }

    void NavigationView::arrange(const QSizeF &size) {
        for (Page *page : m_pane->pages())
            if (page == m_pane->top() || page == m_upper || page == m_lower)
                page->view()->setFrame({{0, 0}, size});
        for (const auto &page : {m_upper, m_lower})
            if (page)
                page->view()->setFrame({{0, 0}, size});
    }

    // 0 is the upper page in place, 1 is it off to the right.
    void NavigationView::progress(qreal amount) {
        const float width = frame().width();
        if (m_upper)
            static_cast<NodeItem *>(m_upper->view()->item())
                ->show(VisualNode::TranslationX, amount * width);
        if (m_lower)
            static_cast<NodeItem *>(m_lower->view()->item())
                ->show(VisualNode::TranslationX, (amount - 1) * 0.3 * width);
    }

    void NavigationView::settle() {
        if (m_running)
            m_running->setCurrentTime(m_running->duration());
    }

    void NavigationView::show(Page *from, Page *to, bool back, std::function<void()> ended) {
        settle();
        if (from != to)
            NodeItem::dropFocus(from->view()->item());
        m_upper = back ? from : to;
        m_lower = back ? to : from;
        m_ended = ended;
        for (Page *page : {from, to}) {
            page->view()->item()->setParentItem(item());
            page->view()->item()->setVisible(true);
        }
        m_upper->view()->item()->stackAfter(m_lower->view()->item());
        invalidateLayout();

        auto       *animation = new QVariantAnimation(this);
        const qreal start     = m_from >= 0 ? m_from : back ? 0 : 1;
        m_from                = -1;
        m_running             = animation;
        animation->setDuration(item()->window() ? Style::instance()->ms(220) : 0);
        animation->setEasingCurve(QEasingCurve::OutCubic);
        animation->setStartValue(start);
        animation->setEndValue(back ? 1. : 0.);
        progress(start);
        connect(animation, &QVariantAnimation::valueChanged, this,
                [this](const QVariant &value) { progress(value.toReal()); });
        connect(animation, &QAbstractAnimation::finished, this, [this, back, to = QPointer(to)] {
            if (Page *gone = back ? m_upper : m_lower; gone && gone != to)
                gone->view()->item()->setVisible(false);
            if (to)
                static_cast<NodeItem *>(to->view()->item())->show(VisualNode::TranslationX, 0);
            m_upper = m_lower = nullptr;
            if (const auto ended = std::exchange(m_ended, {}))
                ended();
        });
        animation->start(QAbstractAnimation::DeleteWhenStopped);
    }

    // A drag from the left edge uncovers the page below, and lets it take over.
    void NavigationView::follow(TouchEvent *event) {
        if (!m_pane->peekEnabled() || m_pane->count() < 2 || (m_running && !m_peeking) ||
            Style::instance()->reduceMotion())
            return;
        const qreal x = event->localX();
        if (event->isDown() && x < 2.5 * Style::instance()->du()) {
            m_peeking = true;
            m_upper   = m_pane->top();
            m_lower   = m_pane->at(m_pane->count() - 2);
            m_lower->view()->item()->setVisible(true);
            invalidateLayout();
            Q_EMIT m_pane->peekStarted();
        }
        if (!m_peeking)
            return;
        const qreal amount = qBound(0., x / frame().width(), 1.);
        if (event->isDown() || event->isMove()) {
            progress(amount);
            return;
        }
        m_peeking = false;
        Q_EMIT m_pane->peekEnded();
        m_from = amount;
        if (event->isUp() && amount > 0.35) {
            Scene::instance()->goBack();
            // A back button of the page's own may have kept the page.
            if (m_running)
                return;
        }
        m_from      = amount;
        Page *upper = m_upper, *lower = m_lower;
        show(lower, upper, false, {});
    }

    NavigationPane::NavigationPane(QObject *parent)
        : AbstractPane(new NavigationView, parent) {
        static_cast<NavigationView *>(view())->setPane(this);
    }

    void NavigationPane::append(QObject *object) {
        if (auto *page = qobject_cast<Page *>(object))
            push(page);
        else
            addAttachedObject(object);
    }

    QList<QObject *> NavigationPane::panes() const {
        return {m_pages.begin(), m_pages.end()};
    }

    QQmlListProperty<QObject> NavigationPane::pagesList() {
        return listProperty<NavigationPane, QObject, &NavigationPane::append,
                            &NavigationPane::panes>(this);
    }

    void NavigationPane::push(Page *page) {
        if (!page || m_pages.contains(page))
            return;
        auto *view = static_cast<NavigationView *>(this->view());
        view->settle();
        Page *below = top();
        page->setParent(this);
        m_pages << page;
        connect(page, &QObject::destroyed, this, [this](QObject *gone) {
            if (m_pages.removeIf([gone](QObject *p) { return p == gone; }) && top()) {
                top()->view()->item()->setVisible(true);
                Q_EMIT topChanged(top());
            }
        });
        page->view()->item()->setParentItem(view->item());
        view->invalidateLayout();
        Q_EMIT topChanged(page);
        const auto ended = [this, page = QPointer(page)] {
            if (page)
                Q_EMIT pushTransitionEnded(page);
        };
        if (below)
            view->show(below, page, false, ended);
        else
            ended();
    }

    Page *NavigationPane::pop() {
        if (m_pages.size() < 2)
            return nullptr;
        auto *view = static_cast<NavigationView *>(this->view());
        view->settle();
        Page *page = m_pages.takeLast();
        disconnect(page, &QObject::destroyed, this, nullptr);
        Q_EMIT topChanged(top());
        view->show(page, top(), true, [this, page = QPointer(page)] {
            if (page)
                Q_EMIT popTransitionEnded(page);
        });
        return page;
    }

    QVariantList NavigationPane::navigateTo(Page *page) {
        const qsizetype index = m_pages.indexOf(page);
        if (index < 0 || index == m_pages.size() - 1)
            return {};
        auto *view = static_cast<NavigationView *>(this->view());
        view->settle();
        const QList<Page *> gone = m_pages.mid(index + 1);
        m_pages.resize(index + 1);
        QVariantList pages;
        for (Page *off : gone) {
            disconnect(off, &QObject::destroyed, this, nullptr);
            pages << QVariant::fromValue<QObject *>(off);
        }
        Q_EMIT topChanged(page);
        view->show(gone.last(), page, true,
                   [this, pages] { Q_EMIT navigateToTransitionEnded(pages); });
        return pages;
    }

    void NavigationPane::insert(int index, Page *page) {
        if (index >= m_pages.size()) {
            push(page);
            return;
        }
        page->setParent(this);
        page->view()->item()->setParentItem(view()->item());
        page->view()->item()->setVisible(false);
        m_pages.insert(qMax(0, index), page);
        view()->invalidateLayout();
    }

    bool NavigationPane::remove(Page *page) {
        if (page == top() && m_pages.size() > 1) {
            pop();
            return true;
        }
        if (!m_pages.removeOne(page))
            return false;
        page->view()->item()->setParentItem(nullptr);
        view()->invalidateLayout();
        return true;
    }

    bool NavigationPane::goBack() {
        if (m_pages.size() < 2)
            return false;
        const auto *properties = qobject_cast<NavigationPaneProperties *>(top()->paneProperties());
        // The page's own back button decides whether to pop.
        if (properties && properties->backButton())
            properties->backButton()->trigger();
        else
            pop();
        return true;
    }

    // --- Tabs ---

    Delegate::Delegate(QObject *parent)
        : UIObject(parent) {
        connect(this, &Delegate::activeChanged, this, &Delegate::load);
        connect(this, &Delegate::sourceChanged, this, &Delegate::load);
        connect(this, &Delegate::sourceComponentChanged, this, &Delegate::load);
    }

    void Delegate::load() {
        if (!active()) {
            if (m_object) {
                m_object->deleteLater();
                m_object = nullptr;
                Q_EMIT objectChanged(nullptr);
            }
            return;
        }
        if (m_object || (source().isEmpty() && !sourceComponent()))
            return;
        ComponentDefinition definition;
        definition.setContent(sourceComponent());
        definition.setSource(source().isEmpty() ? source() : Runtime::resolve(source(), this));
        m_object = definition.createObject(this);
        Q_EMIT objectChanged(m_object);
    }

    AbstractPane *Tab::pane() const {
        return delegate() ? qobject_cast<AbstractPane *>(delegate()->object()) : content();
    }

    void TabbedView::arrange(const QSizeF &size) {
        if (shown)
            shown->setFrame({{0, 0}, size});
    }

    TabbedPane::TabbedPane(QObject *parent)
        : AbstractPane(new TabbedView, parent) {
        const auto again = [this] {
            if (Page *page = shownPage())
                page->view()->invalidateLayout();
        };
        connect(this, &TabbedPane::tabsChanged, this, again);
        connect(this, &TabbedPane::showTabsOnActionBarChanged, this, again);
    }

    void TabbedPane::add(Tab *tab) {
        insert(m_tabs.size(), tab);
    }

    void TabbedPane::insert(int index, Tab *tab) {
        if (!tab)
            return;
        tab->setParent(this);
        m_tabs.insert(qBound(0, index, m_tabs.size()), tab);
        connect(tab, &Tab::contentChanged, this, [this, tab] {
            if (tab == m_active)
                show();
        });
        Q_EMIT tabAdded(tab);
        Q_EMIT tabsChanged();
        if (tab->delegate() &&
            tab->delegateActivationPolicy() == TabDelegateActivationPolicy::ActivateImmediately)
            tab->delegate()->setActive(true);
        if (!m_active)
            setActiveTab(tab);
    }

    bool TabbedPane::remove(Tab *tab) {
        if (!m_tabs.removeOne(tab))
            return false;
        disconnect(tab, nullptr, this, nullptr);
        if (m_active == tab)
            setActiveTab(m_tabs.value(0));
        tab->setParent(nullptr);
        Q_EMIT tabRemoved(tab);
        Q_EMIT tabsChanged();
        return true;
    }

    QQmlListProperty<QObject> TabbedPane::tabsList() {
        return listProperty<TabbedPane, Tab, &TabbedPane::add, &TabbedPane::tabs>(this);
    }

    void TabbedPane::setActiveTab(Tab *tab) {
        if (m_active == tab)
            return;
        Tab *before = m_active;
        m_active    = tab;
        show();
        if (before && before->delegate() &&
            before->delegateActivationPolicy() ==
                TabDelegateActivationPolicy::ActivatedWhileSelected)
            before->delegate()->setActive(false);
        Q_EMIT activeTabChanged(tab);
        Q_EMIT activePaneChanged(activePane());
    }

    void TabbedPane::componentComplete() {
        for (Tab *tab : std::as_const(m_tabs))
            if (tab->delegate() &&
                tab->delegateActivationPolicy() == TabDelegateActivationPolicy::ActivateImmediately)
                tab->delegate()->setActive(true);
        show();
        AbstractPane::componentComplete();
    }

    void TabbedPane::show() {
        auto *view = static_cast<TabbedView *>(this->view());
        if (view->shown)
            view->shown->item()->setVisible(false);
        view->shown = nullptr;
        if (m_active && m_active->delegate() &&
            m_active->delegateActivationPolicy() != TabDelegateActivationPolicy::None)
            m_active->delegate()->setActive(true);
        if (AbstractPane *pane = activePane()) {
            view->shown = pane->view();
            view->shown->item()->setParentItem(view->item());
            view->shown->item()->setVisible(true);
        }
        view->invalidateLayout();
    }

    AbstractPane *TabbedPane::activePane() const {
        return m_active ? m_active->pane() : nullptr;
    }

    Page *TabbedPane::shownPage() {
        return activePane() ? activePane()->shownPage() : nullptr;
    }

    bool TabbedPane::goBack() {
        return activePane() && activePane()->goBack();
    }

    // --- Sheets and dialogs ---

    Sheet::~Sheet() {
        if (m_open && m_content && Scene::instance())
            Scene::instance()->close(this);
    }

    void Sheet::setContent(AbstractPane *content) {
        if (m_content == content)
            return;
        m_content = content;
        if (content)
            content->setParent(this);
        Q_EMIT contentChanged(content);
    }

    void Sheet::open() {
        if (m_open || !m_content)
            return;
        m_open = true;
        Runtime::keep(this);
        Scene::instance()->open(this);
    }

    void Sheet::close() {
        if (!m_open)
            return;
        m_open = false;
        Scene::instance()->close(this);
    }

    namespace {
        class DialogView : public Control {
          public:
            QPointer<Control> content;

          protected:
            void arrange(const QSizeF &size) override {
                if (content)
                    content->place({{0, 0}, size});
            }
        };
    }

    Dialog::~Dialog() {
        close();
    }

    void Dialog::setContent(Control *content) {
        if (m_content == content)
            return;
        m_content = content;
        if (content)
            content->setParent(this);
        Q_EMIT contentChanged(content);
    }

    void Dialog::open() {
        if (m_open || !m_content)
            return;
        m_open = true;
        Runtime::keep(this);
        auto *view = new DialogView;
        view->setParent(m_content);
        view->content = m_content;
        m_content->item()->setParentItem(view->item());
        static_cast<NodeItem *>(view->item())->setBackground(Color(Style::instance()->scrim()));
        Scene::instance()->addOverlay(view->item(), [this] { close(); });
        Q_EMIT opened();
    }

    void Dialog::close() {
        if (!m_open)
            return;
        m_open           = false;
        QQuickItem *view = m_content ? m_content->item()->parentItem() : nullptr;
        if (view) {
            m_content->item()->setParentItem(nullptr);
            Scene::instance()->removeOverlay(view);
        }
        Q_EMIT closed();
    }

    QObject *ComponentDefinition::createObject(QObject *parent) {
        QQmlComponent *component = content();
        if (!component) {
            if (!m_component)
                m_component = new QQmlComponent(Runtime::engine(), Runtime::resolve(source(), this),
                                                QQmlComponent::PreferSynchronous, this);
            component = m_component;
        }
        QObject *object = component->create(
            component->creationContext() ? component->creationContext() : qmlContext(this));
        if (!object) {
            qCWarning(lcCascades).noquote() << "createObject:" << component->errorString();
            return nullptr;
        }
        // The app's to destroy().
        QQmlEngine::setObjectOwnership(object, QQmlEngine::JavaScriptOwnership);
        if (parent)
            object->setParent(parent);
        return object;
    }

}
