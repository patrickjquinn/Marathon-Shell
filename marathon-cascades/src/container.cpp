#include <bb/cascades/container.h>
#include <bb/cascades/pane.h>
#include "node.h"
#include "runtime.h"

namespace bb::cascades {

    namespace {
        // More than any screen: a scrolling direction, with no end to fill.
        bool endless(qreal length) {
            return length >= Control::Unlimited / 2;
        }

        float quota(const Control *control) {
            const auto *properties =
                qobject_cast<StackLayoutProperties *>(control->layoutProperties());
            return properties ? properties->spaceQuota() : -1;
        }

        // A stack along x or y, whichever way its orientation runs.
        class Stack {
          public:
            Stack(LayoutOrientation::Type orientation, const QList<Control *> &children,
                  const QSizeF &room)
                : m_row(orientation == LayoutOrientation::LeftToRight ||
                        orientation == LayoutOrientation::RightToLeft)
                , m_children(children)
                , m_across(m_row ? room.height() : room.width()) {
                if (orientation == LayoutOrientation::BottomToTop ||
                    orientation == LayoutOrientation::RightToLeft)
                    std::reverse(m_children.begin(), m_children.end());
                const qreal along = m_row ? room.width() : room.height();
                m_lengths.resize(m_children.size());
                m_gaps.resize(m_children.size());
                qreal shares = 0;
                for (int i = 0; i < m_children.size(); ++i) {
                    // Neighbours share the larger of their margins.
                    m_gaps[i] = i ? qMax(after(m_children[i - 1]), before(m_children[i])) : 0;
                    m_used += m_gaps[i];
                    if (quota(m_children[i]) > 0 && !endless(along))
                        shares += quota(m_children[i]);
                }
                for (int i = 0; i < m_children.size(); ++i) {
                    if (quota(m_children[i]) > 0 && !endless(along))
                        continue;
                    m_lengths[i] = length(m_children[i], qMax(0., along - m_used));
                    m_used += m_lengths[i];
                }
                const qreal left = qMax(0., along - m_used);
                for (int i = 0; shares > 0 && i < m_children.size(); ++i)
                    if (quota(m_children[i]) > 0) {
                        m_lengths[i] = left * quota(m_children[i]) / shares;
                        // Its size across depends on the length it gets.
                        length(m_children[i], m_lengths[i]);
                    }
                if (shares > 0)
                    m_used = along;
            }

            QSizeF size() const {
                return m_row ? QSizeF(m_used, m_wide) : QSizeF(m_wide, m_used);
            }

            void place(const QRectF &area) const {
                qreal at = m_row ? area.x() : area.y();
                for (int i = 0; i < m_children.size(); ++i) {
                    at += m_gaps[i];
                    Control        *child = m_children[i];
                    const QMarginsF inset = child->insets();
                    const QRectF    slot  = m_row ?
                        QRectF(at, area.y() + inset.top(), m_lengths[i],
                               area.height() - inset.top() - inset.bottom()) :
                        QRectF(area.x() + inset.left(), at,
                               area.width() - inset.left() - inset.right(), m_lengths[i]);
                    if (quota(child) > 0) {
                        // Its share, whole, whatever it would take itself.
                        const QSizeF own = child->measure(slot.size());
                        child->place(slot);
                        const QRectF frame = child->frame();
                        if (m_row && own.width() < slot.width())
                            child->setFrame({slot.x(), frame.y(), slot.width(), frame.height()});
                        else if (!m_row && own.height() < slot.height())
                            child->setFrame({frame.x(), slot.y(), frame.width(), slot.height()});
                    } else {
                        child->place(slot);
                    }
                    at += m_lengths[i];
                }
            }

          private:
            qreal before(const Control *control) const {
                return m_row ? control->leftMargin() : control->topMargin();
            }
            qreal after(const Control *control) const {
                return m_row ? control->rightMargin() : control->bottomMargin();
            }
            qreal length(Control *control, qreal along) {
                const QMarginsF inset = control->insets();
                const qreal     margins =
                    m_row ? inset.top() + inset.bottom() : inset.left() + inset.right();
                const QSizeF size = control->measure(m_row ? QSizeF(along, m_across - margins) :
                                                             QSizeF(m_across - margins, along));
                m_wide            = qMax(m_wide, (m_row ? size.height() : size.width()) + margins);
                return m_row ? size.width() : size.height();
            }

            bool             m_row;
            QList<Control *> m_children;
            qreal            m_across;
            QList<qreal>     m_lengths, m_gaps;
            qreal            m_used = 0, m_wide = 0;
        };

        QSizeF position(const Control *control) {
            const auto *at = qobject_cast<AbsoluteLayoutProperties *>(control->layoutProperties());
            return at ? QSizeF(at->positionX(), at->positionY()) : QSizeF(0, 0);
        }
    }

    QSizeF StackLayout::measure(const QList<Control *> &children, const QSizeF &available) const {
        return Stack(orientation(), children, available).size();
    }

    void StackLayout::arrange(const QList<Control *> &children, const QRectF &area) const {
        Stack(orientation(), children, area.size()).place(area);
    }

    QSizeF DockLayout::measure(const QList<Control *> &children, const QSizeF &available) const {
        QSizeF size(0, 0);
        for (Control *child : children) {
            const QSizeF around = QSizeF(0, 0).grownBy(child->insets());
            size                = size.expandedTo(child->measure(available - around) + around);
        }
        return size;
    }

    void DockLayout::arrange(const QList<Control *> &children, const QRectF &area) const {
        for (Control *child : children)
            child->place(area.marginsRemoved(child->insets()));
    }

    QSizeF AbsoluteLayout::measure(const QList<Control *> &children,
                                   const QSizeF           &available) const {
        QSizeF size(0, 0);
        for (Control *child : children)
            size = size.expandedTo(position(child) + child->measure(available));
        return size;
    }

    void AbsoluteLayout::arrange(const QList<Control *> &children, const QRectF &area) const {
        for (Control *child : children) {
            const QSizeF at = position(child);
            child->setFrame(
                {area.topLeft() + QPointF(at.width(), at.height()), child->measure(area.size())});
        }
    }

    QList<qreal> GridLayout::rowHeights(const QList<Control *> &children, qreal width) const {
        QList<qreal> rows;
        for (int i = 0; i < children.size(); ++i) {
            const QSizeF around = QSizeF(0, 0).grownBy(children[i]->insets());
            const qreal  height =
                children[i]
                    ->measure({width / columnCount() - around.width(), Control::Unlimited})
                    .height() +
                around.height();
            if (i % columnCount() == 0)
                rows << height;
            else
                rows.last() = qMax(rows.last(), height);
        }
        return rows;
    }

    QSizeF GridLayout::measure(const QList<Control *> &children, const QSizeF &available) const {
        const auto rows = rowHeights(children, available.width());
        return {available.width(), std::accumulate(rows.begin(), rows.end(), qreal(0))};
    }

    void GridLayout::arrange(const QList<Control *> &children, const QRectF &area) const {
        const auto  rows  = rowHeights(children, area.width());
        const qreal width = area.width() / columnCount();
        qreal       y     = area.y();
        for (int i = 0; i < children.size(); ++i) {
            const int column = i % columnCount(), row = i / columnCount();
            children[i]->place(QRectF(area.x() + column * width, y, width, rows[row])
                                   .marginsRemoved(children[i]->insets()));
            if (column == columnCount() - 1)
                y += rows[row];
        }
    }

    Container::Container(QObject *parent)
        : Control(parent) {
        if (auto *holder = qobject_cast<Container *>(parent))
            holder->add(this);
    }

    int Container::count() const {
        return m_controls.size();
    }

    Control *Container::at(int index) const {
        return m_controls.value(index);
    }

    int Container::indexOf(Control *control) const {
        return m_controls.indexOf(control);
    }

    void Container::add(Control *control) {
        insert(m_controls.size(), control);
    }

    void Container::insert(int index, Control *control) {
        if (!control)
            return;
        if (auto *holder = qobject_cast<Container *>(control->parent()); holder && holder != this)
            holder->remove(control);
        m_controls.removeOne(control);
        m_controls.insert(qBound(0, index, m_controls.size()), control);
        control->setParent(this);
        control->item()->setParentItem(item());
        connect(control, &QObject::destroyed, this, &Container::forget, Qt::UniqueConnection);
        restack();
        Q_EMIT controlAdded(control);
        Q_EMIT controlsChanged();
    }

    bool Container::remove(Control *control) {
        if (!m_controls.removeOne(control))
            return false;
        disconnect(control, &QObject::destroyed, this, &Container::forget);
        control->setParent(nullptr);
        control->item()->setParentItem(nullptr);
        invalidateLayout();
        Q_EMIT controlRemoved(control);
        Q_EMIT controlsChanged();
        return true;
    }

    void Container::removeAll() {
        for (Control *control : std::exchange(m_controls, {})) {
            disconnect(control, &QObject::destroyed, this, &Container::forget);
            control->item()->setParentItem(nullptr);
            control->deleteLater();
        }
        invalidateLayout();
        Q_EMIT controlsChanged();
    }

    void Container::replace(int index, Control *control) {
        if (Control *old = at(index)) {
            remove(old);
            old->deleteLater();
        }
        insert(index, control);
    }

    void Container::swap(int first, int second) {
        m_controls.swapItemsAt(first, second);
        restack();
        Q_EMIT controlsChanged();
    }

    void Container::forget(QObject *control) {
        m_controls.removeIf([control](QObject *c) { return c == control; });
        invalidateLayout();
        Q_EMIT controlsChanged();
    }

    void Container::restack() {
        for (int i = 1; i < m_controls.size(); ++i)
            m_controls[i]->item()->stackAfter(m_controls[i - 1]->item());
        invalidateLayout();
    }

    QQmlListProperty<QObject> Container::controlsList() {
        return QQmlListProperty<QObject>(
            this, nullptr,
            [](QQmlListProperty<QObject> *list, QObject *object) {
                auto *container = static_cast<Container *>(list->object);
                if (auto *control = qobject_cast<Control *>(object))
                    container->add(control);
                else if (auto *plain = qobject_cast<UIObject *>(object))
                    container->addAttachedObject(plain);
                else
                    qCWarning(lcCascades) << object << "is not a control";
            },
            [](QQmlListProperty<QObject> *list) -> qsizetype {
                return static_cast<Container *>(list->object)->count();
            },
            [](QQmlListProperty<QObject> *list, qsizetype i) -> QObject * {
                return static_cast<Container *>(list->object)->at(i);
            },
            [](QQmlListProperty<QObject> *list) {
                static_cast<Container *>(list->object)->removeAll();
            });
    }

    void Container::setLayout(Layout *layout) {
        if (m_layout == layout)
            return;
        if (m_layout)
            disconnect(m_layout, nullptr, this, nullptr);
        m_layout = layout;
        if (layout) {
            if (!layout->parent())
                layout->setParent(this);
            connect(layout, &Layout::changed, this, &Container::invalidateLayout);
        }
        invalidateLayout();
        Q_EMIT layoutChanged(layout);
    }

    void Container::resetLayout() {
        setLayout(nullptr);
    }

    void Container::setBackground(const Paint &background) {
        if (background == m_background)
            return;
        m_background        = background;
        m_backgroundVariant = background.imagePaint().image().isNull() ?
            QVariant::fromValue(background.color()) :
            QVariant::fromValue(background);
        static_cast<NodeItem *>(item())->setBackground(background);
        Q_EMIT backgroundChanged(m_backgroundVariant);
    }

    void Container::setBackgroundVariant(const QVariant &background) {
        setBackground(Paint::fromVariant(background));
        if (auto *definition = background.value<QObject *>())
            m_backgroundVariant = QVariant::fromValue(definition);
    }

    bool Container::clipContentToBounds() const {
        return item()->clip();
    }

    void Container::setClipContentToBounds(bool clip) {
        if (item()->clip() == clip)
            return;
        item()->setClip(clip);
        Q_EMIT clipContentToBoundsChanged(clip);
    }

    QList<Control *> Container::laidOut() const {
        QList<Control *> visible;
        for (Control *control : m_controls)
            if (control->isVisible())
                visible << control;
        return visible;
    }

    QSizeF Container::contentSize(const QSizeF &available) {
        static const StackLayout stack;
        const Layout            &layout = m_layout ? *m_layout : static_cast<const Layout &>(stack);
        const QSizeF padding(leftPadding() + rightPadding(), topPadding() + bottomPadding());
        return layout.measure(laidOut(), (available - padding).expandedTo({0, 0})) + padding;
    }

    void Container::arrange(const QSizeF &size) {
        static const StackLayout stack;
        const Layout            &layout = m_layout ? *m_layout : static_cast<const Layout &>(stack);
        layout.arrange(
            laidOut(),
            QRectF({0, 0}, size)
                .marginsRemoved({leftPadding(), topPadding(), rightPadding(), bottomPadding()}));
    }

    void Container::accessibilityWanted() {
        if (!m_spoken)
            m_spoken = Runtime::createSkin("SpokenSkin", this, item());
    }

    CustomControl::CustomControl(QObject *parent)
        : Control(parent) {
        if (auto *holder = qobject_cast<Container *>(parent))
            holder->add(this);
    }

    void CustomControl::setRoot(Control *root) {
        if (m_root == root)
            return;
        if (m_root) {
            m_root->item()->setParentItem(nullptr);
            m_root->deleteLater();
        }
        m_root = root;
        if (root) {
            root->setParent(this);
            root->item()->setParentItem(item());
        }
        invalidateLayout();
        Q_EMIT rootChanged(root);
    }

    QSizeF CustomControl::contentSize(const QSizeF &available) {
        return m_root ? m_root->measure(available) : QSizeF(0, 0);
    }

    void CustomControl::arrange(const QSizeF &size) {
        if (m_root)
            m_root->place({{0, 0}, size});
    }

    ControlDelegate::ControlDelegate(QObject *parent)
        : CustomControl(parent) {
        connect(this, &ControlDelegate::sourceChanged, this, [this] {
            setRoot(nullptr);
            load();
        });
        connect(this, &ControlDelegate::delegateActiveChanged, this, &ControlDelegate::load);
        connect(this, &ControlDelegate::rootChanged, this, &ControlDelegate::controlChanged);
    }

    void ControlDelegate::componentComplete() {
        m_ready = true;
        load();
        CustomControl::componentComplete();
    }

    void ControlDelegate::load() {
        if (!m_ready)
            return;
        if (!delegateActive()) {
            setRoot(nullptr);
            return;
        }
        if (root() || (source().isEmpty() && !sourceComponent()))
            return;
        ComponentDefinition definition;
        definition.setContent(sourceComponent());
        definition.setSource(source().isEmpty() ? source() : Runtime::resolve(source(), this));
        setRoot(qobject_cast<Control *>(definition.createObject(this)));
    }

    LayoutUpdateHandler::Builder LayoutUpdateHandler::create(Control *control) {
        auto *handler = new LayoutUpdateHandler(control);
        handler->follow(control);
        return Builder(handler);
    }

    void LayoutUpdateHandler::componentComplete() {
        if (auto *control = qobject_cast<Control *>(parent()))
            follow(control);
        else
            qCWarning(lcCascades) << "a LayoutUpdateHandler belongs in a control's attachedObjects";
        BaseObject::componentComplete();
    }

    void LayoutUpdateHandler::follow(Control *control) {
        connect(control, &Control::layoutFrameChanged, this, [this](const QRectF &frame) {
            m_frame = frame;
            Q_EMIT layoutFrameChanged(frame);
        });
    }

}
