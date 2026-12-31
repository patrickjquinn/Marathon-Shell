#include "scene.h"
#include "input.h"
#include "node.h"
#include "runtime.h"
#include "style.h"

#include <QGuiApplication>
#include <QInputMethod>
#include <QKeyEvent>
#include <QQuickWindow>
#include <QVariantAnimation>

namespace bb::cascades {

    namespace {
        Scene *scene = nullptr;

        // Moves a pane's own view, then says so.
        template <typename Done>
        void slide(Control *view, VisualNode::Value which, float from, float to, Done done) {
            auto *item      = static_cast<NodeItem *>(view->item());
            auto *animation = new QVariantAnimation(view);
            animation->setDuration(Style::instance()->ms(240));
            animation->setEasingCurve(QEasingCurve::OutCubic);
            animation->setStartValue(from);
            animation->setEndValue(to);
            item->show(which, from);
            QObject::connect(
                animation, &QVariantAnimation::valueChanged, view,
                [item, which](const QVariant &value) { item->show(which, value.toFloat()); });
            QObject::connect(animation, &QAbstractAnimation::finished, view, done);
            animation->start(QAbstractAnimation::DeleteWhenStopped);
        }

        // A shortcut as BlackBerry 10 writes it: "s", "Shift + S", "Enter".
        bool matches(const QString &key, const QKeyEvent *event) {
            const QString plain = QString(key).remove(u' ');
            if (plain.size() == 1)
                return event->text().compare(plain, Qt::CaseInsensitive) == 0 &&
                    !(event->modifiers() & (Qt::ControlModifier | Qt::AltModifier));
            return QKeySequence(plain)[0] == event->keyCombination();
        }

        void focusable(QQuickItem *item, QList<QQuickItem *> *found) {
            if (!item->isVisible() || !item->isEnabled())
                return;
            if (item->activeFocusOnTab())
                *found << item;
            for (QQuickItem *child : item->childItems())
                focusable(child, found);
        }

        // The nearest thing to focus in the direction of an arrow key; the
        // first on the page where nothing has the focus yet.
        QQuickItem *beside(QQuickItem *in, QQuickItem *from, int key) {
            QList<QQuickItem *> found;
            focusable(in, &found);
            const bool known = from && found.contains(from);
            const auto area  = [](QQuickItem *item) {
                return item->mapRectToScene(item->boundingRect());
            };
            const bool   tall  = key == Qt::Key_Up || key == Qt::Key_Down;
            const qreal  way   = key == Qt::Key_Down || key == Qt::Key_Right ? 1 : -1;
            const QRectF at    = known ? area(from) : QRectF(0, 0, in->width(), 1);
            QQuickItem  *best  = nullptr;
            qreal        least = 0;
            for (QQuickItem *item : std::as_const(found)) {
                if (item == from)
                    continue;
                const QRectF to = area(item);
                qreal        along, across;
                if (!known) {
                    along  = to.top();
                    across = to.left() / 1000;
                } else {
                    along = way *
                        (tall ? to.center().y() - at.center().y() :
                                to.center().x() - at.center().x());
                    across = tall ? qMax(0., qMax(to.left() - at.right(), at.left() - to.right())) :
                                    qMax(0., qMax(to.top() - at.bottom(), at.top() - to.bottom()));
                }
                if (along < 1 && known)
                    continue;
                if (const qreal far = along + 3 * across; !best || far < least) {
                    best  = item;
                    least = far;
                }
            }
            return best;
        }

        QString keyOf(SystemShortcuts::Type type) {
            switch (type) {
                case SystemShortcuts::CreateNew: return QStringLiteral("c");
                case SystemShortcuts::Edit: return QStringLiteral("e");
                case SystemShortcuts::Search: return QStringLiteral("s");
                case SystemShortcuts::Reply: return QStringLiteral("r");
                case SystemShortcuts::ReplyAll: return QStringLiteral("l");
                case SystemShortcuts::Forward: return QStringLiteral("f");
                case SystemShortcuts::JumpToTop: return QStringLiteral("t");
                case SystemShortcuts::JumpToBottom: return QStringLiteral("b");
                case SystemShortcuts::NextSection: return QStringLiteral("n");
                case SystemShortcuts::PreviousSection: return QStringLiteral("p");
                case SystemShortcuts::MarkUnread: return QStringLiteral("u");
                case SystemShortcuts::ZoomIn: return QStringLiteral("i");
                case SystemShortcuts::ZoomOut: return QStringLiteral("o");
                case SystemShortcuts::Undo: return QStringLiteral("Ctrl+Z");
                case SystemShortcuts::Copy: return QStringLiteral("Ctrl+C");
                case SystemShortcuts::Cut: return QStringLiteral("Ctrl+X");
                case SystemShortcuts::Paste: return QStringLiteral("Ctrl+V");
                case SystemShortcuts::SelectAll: return QStringLiteral("Ctrl+A");
                case SystemShortcuts::Delete: return QStringLiteral("Backspace");
                case SystemShortcuts::ScrollDownOneScreen: return QStringLiteral("Space");
                case SystemShortcuts::ScrollUpOneScreen: return QStringLiteral("Shift+Space");
                case SystemShortcuts::PlayPause: return QStringLiteral("Media Play");
                case SystemShortcuts::BackButton: return QStringLiteral("Esc");
            }
            return {};
        }
    }

    void Drawer::pick(QObject *action) {
        Q_EMIT picked(action);
        Q_EMIT dismissed();
    }

    void Drawer::dismiss() {
        Q_EMIT dismissed();
    }

    // The layers, each as large as the window.
    class Scene::Layers : public Control {
      public:
        QList<Control *> views;

      protected:
        void arrange(const QSizeF &size) override {
            for (Control *view : std::as_const(views))
                view->setFrame({{0, 0}, size});
        }
    };

    // Keys nothing under it has taken end here.
    class Scene::KeySink : public QQuickItem {
      public:
        explicit KeySink(Scene *scene)
            : m_scene(scene) {
            setFlag(ItemIsFocusScope);
            setFocus(true);
        }

      protected:
        void keyPressEvent(QKeyEvent *event) override {
            event->setAccepted(m_scene->handleKey(event));
        }
        void geometryChange(const QRectF &now, const QRectF &before) override {
            QQuickItem::geometryChange(now, before);
            for (QQuickItem *child : childItems())
                child->setSize(now.size());
        }

      private:
        Scene *m_scene;
    };

    Scene::Scene(QQuickWindow *window)
        : QObject(window)
        , m_window(window)
        , m_sink(new KeySink(this))
        , m_layers(new Layers)
        , m_input(new Input(window)) {
        scene = this;
        m_layers->setParent(this);
        m_sink->setParentItem(window->contentItem());
        m_layers->item()->setParentItem(m_sink);
        // The on-screen keyboard takes its height off the bottom.
        QInputMethod *keyboard = QGuiApplication::inputMethod();
        const auto    resize   = [this, keyboard] {
            const qreal taken = keyboard->isVisible() ? keyboard->keyboardRectangle().height() : 0;
            m_sink->setSize({qreal(m_window->width()), qMax<qreal>(0, m_window->height() - taken)});
        };
        connect(window, &QWindow::widthChanged, this, resize);
        connect(window, &QWindow::heightChanged, this, resize);
        connect(keyboard, &QInputMethod::visibleChanged, this, resize);
        connect(keyboard, &QInputMethod::keyboardRectangleChanged, this, resize);
        resize();
        const auto recolour = [this] { m_window->setColor(Style::instance()->background()); };
        connect(Style::instance(), &Style::changed, this, recolour);
        recolour();
        connect(m_input, &Input::menuRequested, this, &Scene::openContextMenu);
    }

    Scene *Scene::instance() {
        return scene;
    }

    MenuDefinition *Scene::menu() const {
        if (!m_menuEnabled)
            return nullptr;
        if (m_menu)
            return m_menu;
        const auto *attached = m_pane ?
            qobject_cast<MenuProperties *>(qmlAttachedPropertiesObject<Menu>(m_pane, false)) :
            nullptr;
        return attached ? attached->definition() : nullptr;
    }

    void Scene::setPane(AbstractPane *pane) {
        if (m_pane) {
            m_pane->view()->item()->setParentItem(nullptr);
            m_layers->views.removeOne(m_pane->view());
        }
        m_pane = pane;
        if (!pane)
            return;
        pane->view()->item()->setParentItem(m_layers->item());
        m_layers->views.prepend(pane->view());
        connect(pane, &QObject::destroyed, m_layers,
                [this, view = pane->view()] { m_layers->views.removeOne(view); });
        m_layers->invalidateLayout();
    }

    AbstractPane *Scene::front() const {
        for (auto sheet = m_sheets.crbegin(); sheet != m_sheets.crend(); ++sheet)
            if (*sheet && (*sheet)->content())
                return (*sheet)->content();
        return m_pane;
    }

    void Scene::open(Sheet *sheet) {
        Control *view = sheet->content()->view();
        m_sheets << sheet;
        view->item()->setParentItem(m_layers->item());
        view->item()->setZ(1);
        m_layers->views << view;
        connect(view, &QObject::destroyed, m_layers,
                [this, view] { m_layers->views.removeOne(view); });
        m_layers->invalidateLayout();
        slide(view, VisualNode::TranslationY, m_window->height(), 0, [sheet = QPointer(sheet)] {
            if (sheet)
                Q_EMIT sheet->opened();
        });
    }

    void Scene::close(Sheet *sheet) {
        m_sheets.removeAll(sheet);
        Control *view = sheet->content()->view();
        slide(view, VisualNode::TranslationY, 0, m_window->height(),
              [this, view, sheet = QPointer(sheet)] {
                  view->item()->setParentItem(nullptr);
                  m_layers->views.removeOne(view);
                  if (sheet)
                      Q_EMIT sheet->closed();
              });
    }

    void Scene::addOverlay(QQuickItem *item, std::function<void()> dismiss) {
        item->setParentItem(m_sink);
        item->setZ(10 + m_overlays.size());
        item->setSize(m_sink->size());
        QQuickItem *focused = m_window->activeFocusItem();
        m_overlays << Overlay{item, dismiss, focused};
        if (dismiss) {
            item->setFlag(QQuickItem::ItemIsFocusScope);
            item->forceActiveFocus(Qt::PopupFocusReason);
        }
    }

    void Scene::removeOverlay(QQuickItem *item) {
        for (qsizetype i = 0; i < m_overlays.size(); ++i) {
            if (m_overlays[i].item != item)
                continue;
            const Overlay gone = m_overlays.takeAt(i);
            if (gone.dismiss && gone.focus)
                gone.focus->forceActiveFocus(Qt::PopupFocusReason);
            break;
        }
        item->setParentItem(nullptr);
        item->deleteLater();
    }

    void Scene::openDrawer(Drawer *drawer) {
        QQuickItem *skin = Runtime::createSkin("DrawerSkin", drawer, m_sink);
        drawer->setParent(skin);
        connect(drawer, &Drawer::dismissed, this, [this, skin] { removeOverlay(skin); });
        addOverlay(skin, [drawer] { drawer->dismiss(); });
    }

    void Scene::openContextMenu(Control *control) {
        ContextMenuHandler *handler = control->contextMenuHandler();
        if (handler)
            Q_EMIT handler->populating(handler);
        const auto sets = control->contextActions();
        if (sets.isEmpty())
            return;
        auto *drawer     = new Drawer;
        drawer->title    = sets.first()->title();
        drawer->subtitle = sets.first()->subtitle();
        for (const ActionSet *set : sets)
            for (AbstractActionItem *action : set->actions())
                drawer->items << QVariant::fromValue<QObject *>(action);
        if (handler) {
            handler->setVisualState(ContextMenuVisualState::VisibleFull);
            connect(drawer, &Drawer::dismissed, handler,
                    [handler] { handler->setVisualState(ContextMenuVisualState::Hidden); });
        }
        connect(drawer, &Drawer::picked, this, [](QObject *action) {
            // The action may delete the item it belongs to: let the menu go first.
            QMetaObject::invokeMethod(
                action, [action] { static_cast<AbstractActionItem *>(action)->trigger(); },
                Qt::QueuedConnection);
        });
        openDrawer(drawer);
    }

    bool Scene::goBack() {
        for (qsizetype i = m_overlays.size() - 1; i >= 0; --i)
            if (m_overlays[i].dismiss) {
                const auto dismiss = m_overlays[i].dismiss;
                dismiss();
                return true;
            }
        AbstractPane *pane = front();
        if (pane && pane->goBack())
            return true;
        if (!m_sheets.isEmpty()) {
            Sheet *sheet = m_sheets.last();
            Page  *page  = sheet->content()->shownPage();
            // A sheet that asks is dismissed by its own Cancel.
            if (page && page->titleBar() && page->titleBar()->dismissAction())
                page->titleBar()->dismissAction()->trigger();
            else if (sheet->peekEnabled())
                sheet->close();
            return true;
        }
        return false;
    }

    QList<AbstractShortcut *> Scene::activeShortcuts() const {
        QList<AbstractShortcut *> active;
        const auto                add = [&active](const QList<AbstractActionItem *> &actions) {
            for (const AbstractActionItem *action : actions)
                if (action->isEnabled())
                    active << action->shortcuts();
        };
        for (QQuickItem *item = m_window->activeFocusItem(); item; item = item->parentItem())
            if (auto *node = dynamic_cast<NodeItem *>(item); node && node->control())
                active << node->control()->shortcuts();
        AbstractPane *pane = front();
        if (!pane)
            return active;
        if (Page *page = pane->shownPage()) {
            active << page->shortcuts();
            add(page->actions());
            // Those of anything on the page.
            QList<QQuickItem *> items{page->view()->item()};
            while (!items.isEmpty()) {
                QQuickItem *item = items.takeLast();
                if (!item->isVisible())
                    continue;
                if (auto *node = dynamic_cast<NodeItem *>(item); node && node->control())
                    active << node->control()->shortcuts();
                items << item->childItems();
            }
        }
        for (auto *tabbed = qobject_cast<TabbedPane *>(pane); tabbed;
             tabbed       = qobject_cast<TabbedPane *>(tabbed->activePane())) {
            active << tabbed->shortcuts();
            if (tabbed->activePane())
                active << tabbed->activePane()->shortcuts();
        }
        active << pane->shortcuts();
        return active;
    }

    bool Scene::handleKey(QKeyEvent *event) {
        if (event->key() == Qt::Key_Escape || event->key() == Qt::Key_Back) {
            if (!goBack())
                m_window->showMinimized();
            return true;
        }
        const bool modal =
            std::any_of(m_overlays.begin(), m_overlays.end(),
                        [](const Overlay &overlay) { return bool(overlay.dismiss); });
        if (!modal) {
            for (AbstractShortcut *shortcut : activeShortcuts()) {
                QString key;
                if (const auto *own = qobject_cast<Shortcut *>(shortcut))
                    key = own->key();
                else if (const auto *system = qobject_cast<SystemShortcut *>(shortcut))
                    key = keyOf(system->type());
                if (key.isEmpty() || !shortcut->enabled() || !matches(key, event))
                    continue;
                auto *action = qobject_cast<AbstractActionItem *>(shortcut->parent());
                Q_EMIT shortcut->triggered();
                if (action)
                    action->trigger();
                return true;
            }
        }
        QQuickItem *focused = m_window->activeFocusItem();
        switch (event->key()) {
            case Qt::Key_Down:
            case Qt::Key_Right:
            case Qt::Key_Up:
            case Qt::Key_Left: {
                QQuickItem *in = modal ? m_overlays.last().item.data() : nullptr;
                if (Page *page = front() ? front()->shownPage() : nullptr; page && !in)
                    in = page->view()->item();
                QQuickItem *next =
                    in ? beside(in, focused != m_sink ? focused : nullptr, event->key()) : nullptr;
                if (!next)
                    return false;
                next->forceActiveFocus(Qt::TabFocusReason);
                return true;
            }
            case Qt::Key_Return:
            case Qt::Key_Enter:
            case Qt::Key_Select:
                if (Control *control = NodeItem::controlHolding(focused);
                    control && control->isEnabled()) {
                    control->activate();
                    return true;
                }
                return false;
            default: return false;
        }
    }

}
