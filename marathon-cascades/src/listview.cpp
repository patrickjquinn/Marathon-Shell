#include <bb/cascades/listview.h>
#include <bb/cascades/controls.h>
#include "input.h"
#include "node.h"
#include "paneviews.h"
#include "runtime.h"
#include "scroller.h"
#include "style.h"

#include <QKeyEvent>
#include <QQmlContext>
#include <QQuickWindow>
#include <QSGRectangleNode>
#include <QTimer>

namespace bb::cascades {

    // --- ScrollView ---

    ScrollView::ScrollView(QObject *parent)
        : Control(parent)
        , m_scroller(new Scroller(this))
        , m_properties(new ScrollViewProperties(this)) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setVerticalAlignment(VerticalAlignment::Fill);
        connect(m_properties, &ScrollViewProperties::scrollModeChanged, this,
                &ScrollView::invalidateLayout);
        connect(m_scroller, &Scroller::moved, this,
                [this] { Q_EMIT viewableAreaChanging(viewableArea(), m_scale); });
        connect(m_scroller, &Scroller::movingChanged, this, [this] {
            if (!m_scroller->isMoving())
                Q_EMIT viewableAreaChanged(viewableArea());
        });
        auto *pinch = new PinchHandler(this);
        connect(pinch, &PinchHandler::pinchStarted, this, [this] { m_pinchedFrom = m_scale; });
        connect(pinch, &PinchHandler::pinchUpdated, this, [this](PinchEvent *event) {
            if (m_properties->pinchToZoomEnabled())
                setScale(m_pinchedFrom * event->pinchRatio(),
                         {event->midPointX(), event->midPointY()});
        });
        addGestureHandler(pinch);
    }

    void ScrollView::setContent(Control *content) {
        if (m_content == content)
            return;
        if (m_content) {
            m_content->item()->setParentItem(nullptr);
            m_content->deleteLater();
        }
        m_content = content;
        if (content) {
            content->setParent(this);
            content->item()->setParentItem(m_scroller->content());
            content->item()->setTransformOrigin(QQuickItem::TopLeft);
        }
        invalidateLayout();
        Q_EMIT contentChanged(content);
    }

    QRectF ScrollView::viewableArea() const {
        return {m_scroller->position() / m_scale, frame().size() / m_scale};
    }

    QSizeF ScrollView::contentSize(const QSizeF &available) {
        const auto   mode   = m_properties->scrollMode();
        const bool   wide   = mode == ScrollMode::Horizontal || mode == ScrollMode::Both;
        const bool   tall   = mode == ScrollMode::Vertical || mode == ScrollMode::Both;
        const QSizeF inside = m_content ?
            m_content->measure(
                {wide ? Unlimited : available.width(), tall ? Unlimited : available.height()}) :
            QSizeF(0, 0);
        return {qMin(inside.width(), available.width()), qMin(inside.height(), available.height())};
    }

    void ScrollView::arrange(const QSizeF &size) {
        const auto mode = m_properties->scrollMode();
        const bool zoom = m_properties->pinchToZoomEnabled();
        const bool wide = mode == ScrollMode::Horizontal || mode == ScrollMode::Both;
        const bool tall = mode == ScrollMode::Vertical || mode == ScrollMode::Both;
        QSizeF     inside(0, 0);
        if (m_content) {
            // A picture to zoom starts as large as the view.
            inside = m_content->measure(
                {wide ? Unlimited : size.width(), tall && !zoom ? Unlimited : size.height()});
            inside = {wide && !zoom ? inside.width() : size.width(),
                      qMax(inside.height(), zoom ? size.height() : 0.)};
            if (m_content->verticalAlignment() == VerticalAlignment::Fill)
                inside.setHeight(qMax(inside.height(), size.height()));
            if (zoom || m_content->horizontalAlignment() != HorizontalAlignment::Left)
                m_content->place({{0, 0}, inside});
            else
                m_content->setFrame({{0, 0}, inside});
        }
        m_scroller->setDirections(wide || (zoom && m_scale > 1), tall || (zoom && m_scale > 1));
        m_scroller->setGeometry(size, inside * m_scale);
    }

    void ScrollView::setScale(float scale, QPointF about) {
        scale = qBound(m_properties->minContentScale(), scale,
                       qMax(1.f, m_properties->maxContentScale()));
        if (scale == m_scale || !m_content)
            return;
        const QPointF at = (m_scroller->position() + about) / m_scale;
        m_scale          = scale;
        m_content->item()->setScale(scale);
        invalidateLayout();
        m_scroller->setDirections(true, true);
        m_scroller->setGeometry(frame().size(), m_content->frame().size() * scale);
        m_scroller->scrollTo(at * scale - about, false);
        Q_EMIT contentScaleChanged(scale);
    }

    void ScrollView::scrollToPoint(float x, float y, ScrollAnimation::Type animation) {
        m_scroller->scrollTo(QPointF(x, y) * m_scale, animation != ScrollAnimation::None);
    }

    void ScrollView::scrollToPosition(ScrollPosition::Type  position,
                                      ScrollAnimation::Type animation) {
        if (position != ScrollPosition::None)
            m_scroller->scrollTo(position == ScrollPosition::End ? QPointF(Unlimited, Unlimited) :
                                                                   QPointF(),
                                 animation != ScrollAnimation::None);
    }

    void ScrollView::zoomToPoint(float x, float y, float scale, ScrollAnimation::Type) {
        setScale(scale, QPointF(x, y) * m_scale - m_scroller->position());
    }

    void ScrollView::resetViewableArea(ScrollAnimation::Type animation) {
        setScale(1, {});
        scrollToPoint(0, 0, animation);
    }

    // --- ListView ---

    int ListItemProperties::sectionSize() const {
        DataModel *model = m_view ? m_view->dataModel() : nullptr;
        return model && !m_indexPath.isEmpty() ?
            model->childCount(m_indexPath.first(m_indexPath.size() - 1)) :
            0;
    }

    void ListScrollStateHandler::update(bool atBeginning, bool atEnd, bool scrolling,
                                        const QVariantList &first) {
        if (std::exchange(m_atBeginning, atBeginning) != atBeginning)
            Q_EMIT atBeginningChanged(atBeginning);
        if (std::exchange(m_atEnd, atEnd) != atEnd)
            Q_EMIT atEndChanged(atEnd);
        if (std::exchange(m_scrolling, scrolling) != scrolling)
            Q_EMIT scrollingChanged(scrolling);
        if (std::exchange(m_first, first) != first)
            Q_EMIT firstVisibleItemChanged(first);
    }

    namespace {
        // The tint of a pressed, chosen or current item, under its content's
        // own touches.
        class Shade : public QQuickItem {
          public:
            explicit Shade(QQuickItem *parent)
                : QQuickItem(parent) {
                setFlag(ItemHasContents);
                setZ(1);
            }
            void show(const QColor &color) {
                m_color = color;
                setVisible(color.isValid());
                update();
            }

          protected:
            QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override {
                auto *node = static_cast<QSGRectangleNode *>(old);
                if (!node)
                    node = window()->createRectangleNode();
                node->setRect(boundingRect());
                node->setColor(m_color);
                return node;
            }

          private:
            QColor m_color;
        };
    }

    // Lays out the rows of a list and keeps controls for those on screen.
    class ListEngine : public QObject {
      public:
        explicit ListEngine(ListView *view)
            : QObject(view)
            , m_view(view)
            , scroller(new Scroller(view)) {
            m_pressDelay.setSingleShot(true);
            m_pressDelay.setInterval(60);
            connect(&m_pressDelay, &QTimer::timeout, this, [this] { setActive(m_pressedRow); });
            connect(scroller, &Scroller::moved, this, &ListEngine::fill);
            connect(scroller, &Scroller::movingChanged, this, &ListEngine::tellHandlers);
        }

        struct Row {
            // The second is -1 for a row of the top level.
            int  top, child;
            bool header;
            // Along and across the list; along is a guess until measured.
            qreal at = 0, size = -1, across = 0, breadth = 0;
        };

        struct Cell {
            QPointer<Control>   root;
            QQmlContext        *context    = nullptr;
            ListItemProperties *properties = nullptr;
            Shade              *shade      = nullptr;
            QString             type;
            int                 row = -1;
        };

        QVariantList pathOf(const Row &row) const {
            return row.child < 0 ? QVariantList{row.top} : QVariantList{row.top, row.child};
        }

        int rowOf(const QVariantList &path) const {
            const int top = path.value(0, -1).toInt(), child = path.value(1, -1).toInt();
            for (qsizetype i = 0; i < rows.size(); ++i)
                if (rows[i].top == top && rows[i].child == child)
                    return i;
            return -1;
        }

        // Reads the model anew. Known sizes are kept for rows that stay.
        void reset(bool keepSizes) {
            QHash<std::pair<int, int>, qreal> known;
            if (keepSizes)
                for (const Row &row : std::as_const(rows))
                    if (row.size >= 0)
                        known.insert({row.top, row.child}, row.size);
            rows.clear();
            ++m_generation;
            m_active = -1;
            if (DataModel *model = m_view->dataModel()) {
                const int tops = model->childCount({});
                for (int top = 0; top < tops; ++top) {
                    const int children = model->childCount({top});
                    if (headerMode() != ListHeaderMode::None || !children)
                        rows << Row{top, -1, children > 0};
                    for (int child = 0; child < children; ++child)
                        rows << Row{top, child, false};
                }
            }
            if (keepSizes)
                for (Row &row : rows)
                    row.size = known.value({row.top, row.child}, -1);
            // The controls stay, for whatever rows come to use them.
            for (Cell *cell : std::as_const(live))
                park(cell);
            live.clear();
            m_positioned = false;
            m_view->invalidateLayout();
        }

        bool horizontal() const {
            const auto *stack = qobject_cast<StackListLayout *>(m_view->layout());
            const auto *grid  = qobject_cast<GridListLayout *>(m_view->layout());
            const auto  way   = stack ? stack->orientation() :
                grid                  ? grid->orientation() :
                                        LayoutOrientation::TopToBottom;
            return way == LayoutOrientation::LeftToRight || way == LayoutOrientation::RightToLeft;
        }

        ListHeaderMode::Type headerMode() const {
            if (const auto *stack = qobject_cast<StackListLayout *>(m_view->layout()))
                return stack->headerMode();
            if (const auto *grid = qobject_cast<GridListLayout *>(m_view->layout()))
                return grid->headerMode();
            return ListHeaderMode::Standard;
        }

        qreal along(const QSizeF &size) const {
            return horizontal() ? size.width() : size.height();
        }

        void position() {
            if (m_positioned)
                return;
            m_positioned      = true;
            const QSizeF size = m_view->frame().size() -
                QSizeF(m_view->leftPadding() + m_view->rightPadding(),
                       m_view->topPadding() + m_view->bottomPadding());
            const bool  wide    = horizontal();
            const qreal breadth = wide ? size.height() : size.width();
            const auto *grid    = qobject_cast<GridListLayout *>(m_view->layout());
            const int   columns = grid ? qMax(1, grid->columnCount()) : 1;
            const qreal between =
                grid ? (wide ? grid->verticalCellSpacing() : grid->horizontalCellSpacing()) : 0;
            const qreal spacing =
                grid ? (wide ? grid->horizontalCellSpacing() : grid->verticalCellSpacing()) : 0;
            const qreal cell   = (breadth - (columns - 1) * between) / columns;
            const qreal ratio  = grid && grid->cellAspectRatio() > 0 ? grid->cellAspectRatio() : 1;
            const qreal length = wide ? cell * ratio : cell / ratio;

            qreal       guess = 0;
            int         seen  = 0;
            for (const Row &row : std::as_const(rows))
                if (row.size >= 0 && !row.header) {
                    guess += row.size;
                    ++seen;
                }
            guess        = seen ? guess / seen : 11 * Style::instance()->du();
            qreal at     = 0;
            int   column = 0;
            for (Row &row : rows) {
                if (!grid || row.header) {
                    if (column) {
                        at += length + spacing;
                        column = 0;
                    }
                    if (grid && at > 0)
                        at += grid->spacingBeforeHeader();
                    row.at      = at;
                    row.across  = 0;
                    row.breadth = breadth;
                    at += row.size >= 0 ? row.size : guess;
                    if (grid)
                        at += grid->spacingAfterHeader();
                } else {
                    row.at      = at;
                    row.across  = column * (cell + between);
                    row.breadth = cell;
                    row.size    = length;
                    if (++column == columns) {
                        at += length + spacing;
                        column = 0;
                    }
                }
            }
            m_length = column ? at + length : qMax(0., at - spacing);
        }

        qreal offset() const {
            return horizontal() ? scroller->position().x() : scroller->position().y();
        }

        void setOffset(qreal offset) {
            scroller->setPosition(horizontal() ? QPointF(offset, 0) : QPointF(0, offset));
        }

        qreal before() const {
            return (horizontal() ? m_view->leftPadding() : m_view->topPadding());
        }

        qreal viewLength() const {
            return along(m_view->frame().size());
        }

        void resize() {
            const bool   wide   = horizontal();
            const QSizeF size   = m_view->frame().size();
            const qreal  length = m_length +
                (wide ? m_view->leftPadding() + m_view->rightPadding() :
                        m_view->topPadding() + m_view->bottomPadding());
            scroller->setDirections(wide, !wide);
            scroller->setGeometry(
                size, wide ? QSizeF(length, size.height()) : QSizeF(size.width(), length));
            if (Control *leading = m_view->leadingVisual()) {
                const qreal tall = leading->measure({size.width(), Control::Unlimited}).height();
                leading->setFrame({0, -tall, size.width(), tall});
            }
        }

        void reposition() {
            m_positioned = false;
            position();
            resize();
            fill();
        }

        // Makes, moves and gives back controls so that those there are cover
        // what is on screen, and half a screen on each side of it.
        void fill() {
            if (m_filling || m_view->frame().isEmpty())
                return;
            m_filling = true;
            // Making an item may run code of the app that changes the model;
            // the rows are others then, and the next pass starts over.
            const int generation = m_generation;
            position();
            const qreal height = viewLength();
            const qreal margin = m_view->bufferedScrollingEnabled() ? height / 2 : 0;
            for (int pass = 0; pass < 12; ++pass) {
                const qreal top = offset() - before();
                const auto  first =
                    std::partition_point(rows.begin(), rows.end(),
                                         [&](const Row &row) {
                                             return row.at + qMax(0., row.size) < top - margin;
                                         }) -
                    rows.begin();
                qreal shift   = 0;
                bool  changed = false;
                int   last    = first;
                for (; last < rows.size() && rows[last].at < top + height + margin; ++last) {
                    Cell *cell = live.value(last);
                    if (cell && !cell->root) {
                        // The app has destroyed it.
                        delete live.take(last);
                        cell = nullptr;
                    }
                    if (!cell)
                        cell = take(last);
                    if (generation != m_generation) {
                        m_filling = false;
                        return;
                    }
                    if (!cell ||
                        (qobject_cast<GridListLayout *>(m_view->layout()) && !rows[last].header))
                        continue;
                    const bool  wide = horizontal();
                    const qreal size = along(
                        cell->root->measure(wide ? QSizeF(Control::Unlimited, rows[last].breadth) :
                                                   QSizeF(rows[last].breadth, Control::Unlimited)));
                    if (qAbs(size - rows[last].size) < 0.5)
                        continue;
                    // What is on screen stays where it is when rows above it
                    // turn out larger or smaller than guessed.
                    if (rows[last].at < top && rows[last].size >= 0)
                        shift += size - rows[last].size;
                    rows[last].size = size;
                    changed         = true;
                }
                if (m_first != int(first) || m_last != last) {
                    m_first = first;
                    m_last  = last;
                }
                if (!changed)
                    break;
                m_positioned = false;
                position();
                resize();
                if (shift)
                    setOffset(offset() + shift);
            }
            for (auto cell = live.begin(); cell != live.end();) {
                if (cell.key() >= m_first && cell.key() < m_last) {
                    ++cell;
                    continue;
                }
                park(cell.value());
                cell = live.erase(cell);
            }
            placeAll();
            m_filling = false;
            tellHandlers();
        }

        void placeAll() {
            const bool wide = horizontal();
            const auto mode = headerMode();
            const bool sticky =
                mode == ListHeaderMode::Sticky || mode == ListHeaderMode::StickyOverlay;
            const qreal top = offset() - before();
            for (auto cell = live.cbegin(); cell != live.cend(); ++cell) {
                const Row &row = rows[cell.key()];
                if (!cell.value()->root)
                    continue;
                qreal at = row.at;
                if (sticky && row.header && at < top) {
                    // The header of what is at the top holds on until the next
                    // one pushes it off.
                    qreal next = m_length;
                    for (int i = cell.key() + 1; i < rows.size(); ++i)
                        if (rows[i].header) {
                            next = rows[i].at;
                            break;
                        }
                    at = qMin(top, next - row.size);
                }
                const QRectF frame = wide ?
                    QRectF(at + m_view->leftPadding(), row.across + m_view->topPadding(),
                           qMax(0., row.size), row.breadth) :
                    QRectF(row.across + m_view->leftPadding(), at + m_view->topPadding(),
                           row.breadth, qMax(0., row.size));
                cell.value()->root->setFrame(frame);
                cell.value()->root->item()->setZ(row.header ? 1 : 0);
                cell.value()->shade->setSize(frame.size());
            }
            // The sticky header may be far above what is kept.
            if (sticky && top > 0) {
                int header = -1;
                for (int i = qMin<int>(m_last, rows.size()) - 1; i >= 0; --i)
                    if (rows[i].header && rows[i].at <= top) {
                        header = i;
                        break;
                    }
                if (header >= 0 && !live.contains(header) && take(header)) {
                    Cell       *cell = live.value(header);
                    const qreal size =
                        along(cell->root->measure({rows[header].breadth, Control::Unlimited}));
                    rows[header].size = size;
                    qreal next        = m_length;
                    for (int i = header + 1; i < rows.size(); ++i)
                        if (rows[i].header) {
                            next = rows[i].at;
                            break;
                        }
                    cell->root->setFrame({m_view->leftPadding(),
                                          qMin(top, next - size) + m_view->topPadding(),
                                          rows[header].breadth, size});
                    cell->root->item()->setZ(1);
                }
            }
        }

        Cell *make(const QString &type) {
            auto *cell = new Cell;
            cell->type = type;
            if (ListItemProvider *provider = m_view->listItemProvider()) {
                cell->root = qobject_cast<Control *>(provider->createItem(m_view, type));
            } else {
                ListItemComponent *match = nullptr;
                for (ListItemComponent *component : m_view->listItemComponents())
                    if (component->type() == type || (!match && component->type().isEmpty()))
                        match = component;
                if (match && match->content()) {
                    QQmlComponent *content = match->content();
                    cell->context          = new QQmlContext(content->creationContext());
                    cell->context->setContextProperty(QStringLiteral("ListItemData"), QVariant());
                    QObject *top = content->beginCreate(cell->context);
                    cell->root   = qobject_cast<Control *>(top);
                    if (!cell->root) {
                        qCWarning(lcCascades).noquote()
                            << "cannot make a list item:" << content->errorString();
                        delete top;
                    } else {
                        cell->context->setParent(cell->root);
                        cell->properties              = attached(cell->root);
                        cell->properties->m_view      = m_view;
                        cell->properties->m_component = match;
                        bindData(cell, m_making);
                        content->completeCreate();
                    }
                } else if (type == u"header") {
                    cell->root = new Header;
                } else {
                    cell->root = new StandardListItem;
                }
            }
            if (!cell->root) {
                delete cell;
                return nullptr;
            }
            if (!cell->properties) {
                cell->properties         = attached(cell->root);
                cell->properties->m_view = m_view;
            }
            cell->root->setParent(m_view);
            cell->root->item()->setParentItem(scroller->content());
            cell->shade = new Shade(cell->root->item());
            return cell;
        }

        static ListItemProperties *attached(Control *root) {
            return qobject_cast<ListItemProperties *>(
                qmlAttachedPropertiesObject<ListItem>(root, true));
        }

        // A control for a row: one that is free, or a new one.
        Cell *take(int index) {
            const QVariantList path = pathOf(rows[index]);
            const QVariant     data = m_view->dataModel()->data(path);
            const QString      type = m_view->typeOf(path, data);
            QList<Cell *>     &free = m_free[type];
            Cell              *cell = nullptr;
            while (!cell && !free.isEmpty()) {
                cell = free.takeLast();
                if (!cell->root) {
                    delete cell;
                    cell = nullptr;
                }
            }
            const int  generation = m_generation;
            const bool fresh      = !cell;
            m_making              = index;
            if (!cell)
                cell = make(type);
            if (!cell)
                return nullptr;
            if (generation != m_generation) {
                park(cell);
                return nullptr;
            }
            cell->row = index;
            live.insert(index, cell);
            if (!fresh || !cell->context)
                bindData(cell, index);
            cell->root->item()->setVisible(true);
            if (!std::exchange(cell->properties->m_initialized, true))
                Q_EMIT cell->properties->initializedChanged(true);
            shade(cell);
            return cell;
        }

        void bindData(Cell *cell, int index) {
            const QVariantList  path = pathOf(rows[index]);
            const QVariant      data = m_view->dataModel()->data(path);
            ListItemProperties *item = cell->properties;
            // The path first: the data's bindings may read it.
            const bool moved       = std::exchange(item->m_indexPath, path) != path;
            item->m_data           = data;
            const bool selected    = m_view->isSelected(path);
            const bool reselected  = std::exchange(item->m_selected, selected) != selected;
            const bool deactivated = std::exchange(item->m_active, false);
            if (moved)
                Q_EMIT item->indexPathChanged(path);
            if (cell->context)
                cell->context->setContextProperty(QStringLiteral("ListItemData"), data);
            Q_EMIT item->dataChanged(data);
            if (reselected)
                Q_EMIT item->selectionChanged(selected);
            if (deactivated)
                Q_EMIT item->activationChanged(false);
            if (ListItemProvider *provider = m_view->listItemProvider()) {
                if (auto *listener = dynamic_cast<ListItemListener *>(cell->root.data()))
                    listener->reset(selected, false);
                provider->updateItem(m_view, cell->root, cell->type, path, data);
            } else if (!cell->context) {
                showPlain(cell, data);
            }
        }

        // An item for which the app gives no component.
        void showPlain(Cell *cell, const QVariant &data) {
            const QVariantMap map = data.toMap();
            const QString     title =
                map.isEmpty() ? data.toString() : map.value(QStringLiteral("title")).toString();
            if (auto *header = qobject_cast<Header *>(cell->root)) {
                header->setTitle(title);
            } else if (auto *item = qobject_cast<StandardListItem *>(cell->root)) {
                item->setTitle(title);
                item->setDescription(map.value(QStringLiteral("description")).toString());
                item->setStatus(map.value(QStringLiteral("status")).toString());
            }
        }

        void park(Cell *cell) {
            cell->row = -1;
            if (!cell->root) {
                delete cell;
                return;
            }
            cell->root->item()->setVisible(false);
            m_free[cell->type] << cell;
        }

        void dropAll() {
            for (Cell *cell : std::as_const(live))
                drop(cell);
            live.clear();
            for (const auto &free : std::as_const(m_free))
                for (Cell *cell : free)
                    drop(cell);
            m_free.clear();
        }

        static void drop(Cell *cell) {
            if (cell->root) {
                cell->root->item()->setVisible(false);
                cell->root->deleteLater();
            }
            delete cell;
        }

        void updated(const QVariantList &path) {
            const int index = rowOf(path);
            Cell     *cell  = live.value(index);
            if (!cell)
                return;
            const QString type = m_view->typeOf(path, m_view->dataModel()->data(path));
            if (type != cell->type) {
                park(live.take(index));
                fill();
            } else {
                bindData(cell, index);
            }
        }

        int rowAt(QPointF at) const {
            const QPointF inside = at + scroller->position();
            // Sticky headers lie over the rows.
            int hit = -1;
            for (auto cell = live.cbegin(); cell != live.cend(); ++cell)
                if (cell.value()->root && cell.value()->root->frame().contains(inside) &&
                    (hit < 0 || rows[cell.key()].header))
                    hit = cell.key();
            return hit;
        }

        void press(int row) {
            m_pressedRow = row;
            m_pressDelay.start();
        }

        void letGo() {
            m_pressDelay.stop();
            setActive(-1);
        }

        void setActive(int row) {
            if (m_active == row)
                return;
            const int before = std::exchange(m_active, row);
            for (const int index : {before, row}) {
                Cell *cell = live.value(index);
                if (!cell)
                    continue;
                cell->properties->m_active = index == row;
                Q_EMIT cell->properties->activationChanged(index == row);
                if (auto *listener = dynamic_cast<ListItemListener *>(cell->root.data()))
                    listener->activate(index == row);
                Q_EMIT m_view->activationChanged(pathOf(rows[index]), index == row);
                shade(cell);
            }
        }

        void setCurrent(int row) {
            const int before = std::exchange(current, row);
            for (const int index : {before, row})
                if (Cell *cell = live.value(index))
                    shade(cell);
        }

        void shade(Cell *cell) {
            const auto *custom = qobject_cast<CustomListItem *>(cell->root);
            const bool  none = custom && custom->highlightAppearance() == HighlightAppearance::None;
            const auto *style = Style::instance();
            QColor      color;
            if (cell->properties->isSelected() && !none)
                color = style->accentFill();
            if (cell->row == m_active && m_active >= 0 && !none)
                color = style->pressedFill();
            else if (cell->row == current && m_view->isFocused() &&
                     Keyboard::instance()->navigating())
                color = style->accentFill();
            cell->shade->show(color);
        }

        void selectionChanged(const QVariantList &path, bool selected) {
            Cell *cell = live.value(rowOf(path));
            if (!cell)
                return;
            cell->properties->m_selected = selected;
            Q_EMIT cell->properties->selectionChanged(selected);
            if (auto *listener = dynamic_cast<ListItemListener *>(cell->root.data()))
                listener->select(selected);
            shade(cell);
        }

        void tellHandlers() {
            const qreal  top  = offset();
            const qreal  most = m_length + before() - viewLength();
            QVariantList first;
            for (int i = m_first; i < qMin<int>(m_last, rows.size()); ++i)
                if (rows[i].at + rows[i].size > top - before()) {
                    first = pathOf(rows[i]);
                    break;
                }
            for (QObject *object : m_view->attachedObjects())
                if (auto *handler = qobject_cast<ListScrollStateHandler *>(object))
                    handler->update(top <= 0, top >= most - 1, scroller->isMoving(), first);
        }

        void scrollToRow(int row, bool animated, bool nearest) {
            position();
            const qreal at   = rows[row].at + before();
            const qreal size = qMax(0., rows[row].size);
            qreal       to   = at;
            if (nearest) {
                const qreal top = offset();
                if (at >= top && at + size <= top + viewLength())
                    return;
                to = at < top ? at : at + size - viewLength();
            }
            scroller->scrollTo(horizontal() ? QPointF(to, 0) : QPointF(0, to), animated);
        }

        Scroller          *scroller;
        QList<Row>         rows;
        QHash<int, Cell *> live;
        int                current = -1;

      private:
        ListView                     *m_view;
        QHash<QString, QList<Cell *>> m_free;
        QTimer                        m_pressDelay;
        int                           m_making     = -1;
        int                           m_generation = 0;
        int                           m_first = 0, m_last = 0;
        int                           m_pressedRow = -1, m_active = -1;
        qreal                         m_length     = 0;
        bool                          m_positioned = false, m_filling = false;
    };

    ListView::ListView(QObject *parent)
        : Control(parent)
        , m_engine(new ListEngine(this)) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setVerticalAlignment(VerticalAlignment::Fill);
        item()->setActiveFocusOnTab(true);
        setFocusItem(item());
        connect(this, &VisualNode::touch, this, [this](TouchEvent *event) {
            if (event->isDown()) {
                // Not for a press on a button inside the item.
                for (QObject *node = event->target(); node && node != this; node = node->parent())
                    if (const auto *visual = qobject_cast<VisualNode *>(node);
                        visual && visual->takesTaps())
                        return;
                m_engine->press(m_engine->rowAt({event->localX(), event->localY()}));
            } else if (!event->isMove()) {
                m_engine->letGo();
            }
        });
        onTap(this, [this](QPointF at) {
            const int row = m_engine->rowAt(at);
            if (row < 0)
                return;
            m_engine->setCurrent(row);
            activate();
        });
        connect(this, &ListView::focusedChanged, this, [this](bool focused) {
            if (focused && m_engine->current < 0 && !m_engine->rows.isEmpty())
                m_engine->current =
                    m_engine->rows.first().header && m_engine->rows.size() > 1 ? 1 : 0;
            m_engine->setCurrent(m_engine->current);
        });
        connect(this, &ListView::listItemProviderChanged, this, [this] {
            m_engine->dropAll();
            m_engine->reset(false);
        });
        connect(this, &ListView::scrollIndicatorModeChanged, this,
                [this](ScrollIndicatorMode::Type mode) {
                    m_engine->scroller->setIndicator(mode != ScrollIndicatorMode::None);
                });
        connect(this, &ListView::multiSelectHandlerChanged, this,
                [this](MultiSelectHandler *handler) {
                    if (!handler)
                        return;
                    connect(handler, &MultiSelectHandler::activeChanged, this,
                            [this, handler](bool active) {
                                if (!active)
                                    clearSelection();
                                for (QObject *holder = this->parent(); holder;
                                     holder          = holder->parent())
                                    if (auto *page = qobject_cast<Page *>(holder)) {
                                        static_cast<PageView *>(page->view())
                                            ->actionBar()
                                            ->setSelecting(active ? handler : nullptr);
                                        break;
                                    }
                            });
                });
        setMultiSelectHandler(new MultiSelectHandler(this));
        connect(this, &ListView::multiSelectActionChanged, this,
                [this](MultiSelectActionItem *action) {
                    if (action && !action->multiSelectHandler())
                        action->setMultiSelectHandler(multiSelectHandler());
                });
        connect(Style::instance(), &Style::changed, this,
                [this] { m_engine->setCurrent(m_engine->current); });
    }

    ListView::~ListView() {
        m_engine->dropAll();
    }

    void ListView::setDataModel(DataModel *model) {
        if (m_model == model)
            return;
        if (m_model)
            disconnect(m_model, nullptr, this, nullptr);
        m_model = model;
        if (model) {
            if (!model->parent())
                model->setParent(this);
            connect(model, &DataModel::itemsChanged, this, [this](DataModelChangeType::Type type) {
                if (type == DataModelChangeType::Init)
                    clearSelection();
                m_engine->reset(false);
            });
            connect(model, &DataModel::itemAdded, this, [this] { m_engine->reset(true); });
            connect(model, &DataModel::itemRemoved, this, [this](const QVariantList &path) {
                if (m_selection.removeOne(QVariant(path)))
                    Q_EMIT selectionChanged(path, false);
                m_engine->reset(true);
            });
            connect(model, &QObject::destroyed, this, [this] { m_engine->reset(false); });
            connect(model, &DataModel::itemUpdated, this,
                    [this](const QVariantList &path) { m_engine->updated(path); });
        }
        m_engine->reset(false);
        Q_EMIT dataModelChanged(model);
    }

    void ListView::setLayout(ListLayout *layout) {
        if (m_layout == layout)
            return;
        if (m_layout)
            disconnect(m_layout, nullptr, this, nullptr);
        m_layout = layout;
        if (layout) {
            if (!layout->parent())
                layout->setParent(this);
            connect(layout, &ListLayout::changed, this, [this] { m_engine->reset(false); });
        }
        m_engine->reset(false);
        Q_EMIT layoutChanged(layout);
    }

    void ListView::addListItemComponent(ListItemComponent *component) {
        component->setParent(this);
        m_components << component;
        m_engine->dropAll();
        m_engine->reset(false);
    }

    QQmlListProperty<QObject> ListView::listItemComponentsList() {
        return listProperty<ListView, ListItemComponent, &ListView::addListItemComponent,
                            &ListView::listItemComponents>(this);
    }

    void ListView::setLeadingVisual(Control *leading) {
        m_leading = leading;
        if (leading) {
            leading->setParent(this);
            leading->item()->setParentItem(m_engine->scroller->content());
        }
        m_engine->scroller->view()->setProperty("pullable", leading != nullptr);
        invalidateLayout();
        Q_EMIT leadingVisualChanged(leading);
    }

    QString ListView::typeOf(const QVariantList &indexPath, const QVariant &data) {
        // A function of the QML list, or of a subclass in C++.
        const QMetaObject *meta = metaObject();
        for (int i = meta->methodCount() - 1; i >= staticMetaObject.methodCount(); --i) {
            const QMetaMethod method = meta->method(i);
            if (method.name() != "itemType" || method.parameterCount() != 2)
                continue;
            if (method.returnMetaType() == QMetaType::fromType<QString>()) {
                QString type;
                method.invoke(this, qReturnArg(type), data, indexPath);
                return type;
            }
            QVariant type;
            method.invoke(this, qReturnArg(type), data, QVariant(indexPath));
            return type.toString();
        }
        return m_model ? m_model->itemType(indexPath) : QString();
    }

    QSizeF ListView::contentSize(const QSizeF &available) {
        // As large as it may be; its rows only where there is no end.
        QSizeF size = available;
        if (size.height() >= Unlimited / 2)
            size.setHeight(11 * Style::instance()->du() *
                           qMax<qsizetype>(1, m_engine->rows.size()));
        if (size.width() >= Unlimited / 2)
            size.setWidth(40 * Style::instance()->du());
        return size;
    }

    void ListView::arrange(const QSizeF &) {
        m_engine->reposition();
    }

    int ListView::liveItems() const {
        return m_engine->live.size();
    }

    void ListView::scrollToPosition(ScrollPosition::Type  position,
                                    ScrollAnimation::Type animation) {
        if (position == ScrollPosition::None || m_engine->rows.isEmpty())
            return;
        const bool animated = animation != ScrollAnimation::None;
        if (position == ScrollPosition::Beginning)
            m_engine->scroller->scrollTo({}, animated);
        else
            m_engine->scroller->scrollTo({Unlimited, Unlimited}, animated);
    }

    void ListView::scrollToItem(const QVariantList &indexPath, ScrollAnimation::Type animation) {
        if (const int row = m_engine->rowOf(indexPath); row >= 0)
            m_engine->scrollToRow(row, animation != ScrollAnimation::None, false);
    }

    void ListView::scroll(float offset, ScrollAnimation::Type animation) {
        const QPointF by = m_engine->horizontal() ? QPointF(offset, 0) : QPointF(0, offset);
        m_engine->scroller->scrollTo(m_engine->scroller->position() + by,
                                     animation != ScrollAnimation::None);
    }

    void ListView::select(const QVariantList &indexPath, bool select) {
        if (isSelected(indexPath) == select)
            return;
        if (select)
            m_selection << QVariant(indexPath);
        else
            m_selection.removeOne(QVariant(indexPath));
        m_engine->selectionChanged(indexPath, select);
        Q_EMIT selectionChanged(indexPath, select);
    }

    void ListView::selectAll() {
        for (const auto &row : std::as_const(m_engine->rows))
            if (!row.header)
                select(m_engine->pathOf(row), true);
    }

    void ListView::toggleSelection(const QVariantList &indexPath) {
        select(indexPath, !isSelected(indexPath));
    }

    void ListView::clearSelection() {
        for (const QVariant &path : std::exchange(m_selection, {})) {
            m_engine->selectionChanged(path.toList(), false);
            Q_EMIT selectionChanged(path.toList(), false);
        }
    }

    void ListView::activate() {
        if (m_engine->current < 0 || m_engine->current >= m_engine->rows.size())
            return;
        const auto         row  = m_engine->rows[m_engine->current];
        const QVariantList path = m_engine->pathOf(row);
        if (multiSelectHandler() && multiSelectHandler()->isActive()) {
            if (!row.header)
                toggleSelection(path);
            return;
        }
        Q_EMIT triggered(path);
    }

    bool ListView::handleKey(QKeyEvent *event) {
        const bool  wide = m_engine->horizontal();
        const auto *grid = qobject_cast<GridListLayout *>(m_layout.data());
        const int   line = grid ? qMax(1, grid->columnCount()) : 1;
        int         step = 0;
        switch (event->key()) {
            case Qt::Key_Down: step = wide ? 1 : line; break;
            case Qt::Key_Up: step = wide ? -1 : -line; break;
            case Qt::Key_Right: step = wide || grid ? 1 : 0; break;
            case Qt::Key_Left: step = wide || grid ? -1 : 0; break;
            default: return false;
        }
        int next = m_engine->current + step;
        while (next >= 0 && next < m_engine->rows.size() && m_engine->rows[next].header)
            next += step > 0 ? 1 : -1;
        if (!step || next < 0 || next >= m_engine->rows.size())
            return false;
        m_engine->setCurrent(next);
        m_engine->scrollToRow(next, true, true);
        return true;
    }

}
