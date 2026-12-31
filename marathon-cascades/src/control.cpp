#include <bb/cascades/action.h>
#include <bb/cascades/container.h>
#include "node.h"
#include "runtime.h"
#include "style.h"

#include <QQuickWindow>
#include <QVariantAnimation>

namespace bb::cascades {

    namespace {
        constexpr const char *ValueNames[] = {"opacity", "translationX", "translationY",
                                              "scaleX",  "scaleY",       "rotationZ"};
        constexpr int         ImplicitMs   = 250;

        // Frames set in the pass now running, told of once it is over.
        QList<QPointer<Control>> moved;
        int                      passes = 0;
    }

    VisualNode::VisualNode(QObject *parent)
        : UIObject(parent)
        , m_item(new NodeItem(this)) {
        QQmlEngine::setObjectOwnership(m_item, QQmlEngine::CppOwnership);
    }

    VisualNode::~VisualNode() {
        m_item->detach();
        m_item->setParentItem(nullptr);
        // It may be in the middle of delivering the event that ends it.
        m_item->deleteLater();
    }

    QQuickItem *VisualNode::item() const {
        return m_item;
    }

    bool VisualNode::isVisible() const {
        return m_visible;
    }

    void VisualNode::setVisible(bool visible) {
        if (m_visible == visible)
            return;
        m_visible = visible;
        if (!visible)
            NodeItem::dropFocus(m_item);
        m_item->setVisible(visible);
        if (auto *control = qobject_cast<Control *>(this))
            control->invalidateLayout();
        Q_EMIT visibleChanged(visible);
    }

    bool VisualNode::isEnabled() const {
        return m_enabled;
    }

    void VisualNode::setEnabled(bool enabled) {
        if (m_enabled == enabled)
            return;
        m_enabled = enabled;
        m_item->setEnabled(enabled);
        Q_EMIT enabledChanged(enabled);
    }

    void VisualNode::setPivotX(float x) {
        m_pivot.setX(x);
        m_item->setPivot(m_pivot);
        Q_EMIT pivotXChanged(x);
    }

    void VisualNode::setPivotY(float y) {
        m_pivot.setY(y);
        m_item->setPivot(m_pivot);
        Q_EMIT pivotYChanged(y);
    }

    void VisualNode::setTouchPropagationMode(TouchPropagationMode::Type mode) {
        m_touchPropagation = mode;
        Q_EMIT touchPropagationModeChanged(mode);
    }

    void VisualNode::setOverlapTouchPolicy(OverlapTouchPolicy::Type policy) {
        m_overlap = policy;
        Q_EMIT overlapTouchPolicyChanged(policy);
    }

    void VisualNode::addGestureHandler(GestureHandler *handler) {
        handler->setParent(this);
        m_gestureHandlers << handler;
        connect(handler, &QObject::destroyed, this, [this](QObject *gone) {
            m_gestureHandlers.removeIf([gone](QObject *h) { return h == gone; });
        });
    }

    QQmlListProperty<QObject> VisualNode::gestureHandlersList() {
        return listProperty<VisualNode, GestureHandler, &VisualNode::addGestureHandler,
                            &VisualNode::gestureHandlers>(this);
    }

    void VisualNode::addAnimation(QObject *animation) {
        animation->setParent(this);
        m_animations << animation;
    }

    QQmlListProperty<QObject> VisualNode::animationsList() {
        return listProperty<VisualNode, QObject, &VisualNode::addAnimation,
                            &VisualNode::animations>(this);
    }

    void VisualNode::setImplicitAnimation(const QString &property, bool enabled) {
        m_notAnimated.removeAll(property);
        if (!enabled)
            m_notAnimated << property;
    }

    void VisualNode::show(Value which, float value) {
        m_item->show(which, value);
    }

    void VisualNode::setValue(Value which, float value, bool animate) {
        if (animate && m_values[which] == value)
            return;
        delete m_running[which];
        const bool changed = m_values[which] != value;
        m_values[which]    = value;
        const QString name = QString::fromLatin1(ValueNames[which]);
        if (animate && m_item->window() && m_item->isVisible() &&
            Style::instance()->ms(ImplicitMs) && !m_notAnimated.contains(name) &&
            !m_notAnimated.contains(QString())) {
            auto *running = new QVariantAnimation(this);
            running->setDuration(ImplicitMs);
            running->setEasingCurve(QEasingCurve::OutCubic);
            running->setStartValue(m_item->shown(which));
            running->setEndValue(value);
            connect(running, &QVariantAnimation::valueChanged, this,
                    [this, which](const QVariant &now) { show(which, now.toFloat()); });
            m_running[which] = running;
            running->start(QAbstractAnimation::DeleteWhenStopped);
        } else {
            show(which, value);
        }
        if (!changed)
            return;
        switch (which) {
            case Opacity: Q_EMIT opacityChanged(value); break;
            case TranslationX: Q_EMIT translationXChanged(value); break;
            case TranslationY: Q_EMIT translationYChanged(value); break;
            case ScaleX: Q_EMIT scaleXChanged(value); break;
            case ScaleY: Q_EMIT scaleYChanged(value); break;
            case RotationZ: Q_EMIT rotationZChanged(value); break;
            case ValueCount: break;
        }
    }

    void LayoutProperties::invalidateLayout() {
        if (auto *control = qobject_cast<Control *>(parent()))
            control->invalidateLayout();
    }

    MarginOffsets::MarginOffsets(Control *control)
        : BaseObject(control)
        , m_control(control) {
        connect(control, &Control::marginChanged, this, &MarginOffsets::changed);
    }

    float MarginOffsets::leftOffset() const {
        return m_control->leftMargin();
    }
    void MarginOffsets::setLeftOffset(float offset) {
        m_control->setLeftMargin(offset);
    }
    float MarginOffsets::topOffset() const {
        return m_control->topMargin();
    }
    void MarginOffsets::setTopOffset(float offset) {
        m_control->setTopMargin(offset);
    }
    float MarginOffsets::rightOffset() const {
        return m_control->rightMargin();
    }
    void MarginOffsets::setRightOffset(float offset) {
        m_control->setRightMargin(offset);
    }
    float MarginOffsets::bottomOffset() const {
        return m_control->bottomMargin();
    }
    void MarginOffsets::setBottomOffset(float offset) {
        m_control->setBottomMargin(offset);
    }

    void NavigationProperties::setWantsHighlight(bool wants) {
        if (m_wantsHighlight == wants)
            return;
        m_wantsHighlight = wants;
        Q_EMIT wantsHighlightChanged(wants);
    }

    Control::Control(QObject *parent)
        : VisualNode(parent) {}

    QMarginsF Control::insets() const {
        const auto given = [this](int side) { return m_marginGiven[side] ? m_margins[side] : 0.f; };
        return {given(0), given(1), given(2), given(3)};
    }

    void Control::setMargin(int side, float margin) {
        m_marginGiven[side] = margin != m_defaultMargins[side];
        if (m_margins[side] == margin)
            return;
        m_margins[side] = margin;
        invalidateLayout();
        Q_EMIT marginChanged();
    }
    void Control::setLeftMargin(float margin) {
        setMargin(0, margin);
    }
    void Control::resetLeftMargin() {
        setMargin(0, m_defaultMargins[0]);
    }
    void Control::setTopMargin(float margin) {
        setMargin(1, margin);
    }
    void Control::resetTopMargin() {
        setMargin(1, m_defaultMargins[1]);
    }
    void Control::setRightMargin(float margin) {
        setMargin(2, margin);
    }
    void Control::resetRightMargin() {
        setMargin(2, m_defaultMargins[2]);
    }
    void Control::setBottomMargin(float margin) {
        setMargin(3, margin);
    }
    void Control::resetBottomMargin() {
        setMargin(3, m_defaultMargins[3]);
    }

    void Control::setDefaultMargins(float horizontal, float vertical) {
        const qreal du = Style::instance()->du();
        for (int side = 0; side < 4; ++side)
            m_margins[side] = m_defaultMargins[side] = (side % 2 ? vertical : horizontal) * du;
    }

    MarginOffsets *Control::margin() {
        if (!m_marginOffsets)
            m_marginOffsets = new MarginOffsets(this);
        return m_marginOffsets;
    }

    NavigationProperties *Control::navigation() {
        if (!m_navigation)
            m_navigation = new NavigationProperties(this);
        return m_navigation;
    }

    void Control::setLayoutProperties(LayoutProperties *properties) {
        if (m_layoutProperties == properties)
            return;
        m_layoutProperties = properties;
        if (properties)
            properties->setParent(this);
        invalidateLayout();
        Q_EMIT layoutPropertiesChanged(properties);
    }

    void Control::addContextActionSet(ActionSet *actions) {
        actions->setParent(this);
        m_contextActions << actions;
    }

    QQmlListProperty<QObject> Control::contextActionsList() {
        return listProperty<Control, ActionSet, &Control::addContextActionSet,
                            &Control::contextActions>(this);
    }

    void Control::addKeyListener(KeyListener *listener) {
        listener->setParent(this);
        m_keyListeners << listener;
    }

    QQmlListProperty<QObject> Control::keyListenersList() {
        return listProperty<Control, KeyListener, &Control::addKeyListener, &Control::keyListeners>(
            this);
    }

    void Control::addShortcut(AbstractShortcut *shortcut) {
        shortcut->setParent(this);
        m_shortcuts << shortcut;
    }

    QQmlListProperty<QObject> Control::shortcutsList() {
        return listProperty<Control, AbstractShortcut, &Control::addShortcut, &Control::shortcuts>(
            this);
    }

    void Control::setFocusItem(QQuickItem *item) {
        m_focusItem = item;
        connect(item, &QQuickItem::activeFocusChanged, this, &Control::setFocused);
    }

    void Control::setFocused(bool focused) {
        if (m_focused == focused)
            return;
        m_focused = focused;
        Q_EMIT focusedChanged(focused);
    }

    void Control::requestFocus() {
        QQuickItem *target = m_focusItem ? m_focusItem.data() : item();
        if (!m_focusItem) {
            item()->setActiveFocusOnTab(true);
            setFocusItem(item());
        }
        target->forceActiveFocus(Qt::OtherFocusReason);
    }

    void Control::loseFocus() {
        if (m_focusItem && m_focusItem->hasActiveFocus())
            m_focusItem->setFocus(false);
    }

    QSizeF Control::contentSize(const QSizeF &) {
        return {};
    }

    void Control::arrange(const QSizeF &) {}

    bool Control::handleKey(QKeyEvent *) {
        return false;
    }

    QSizeF Control::measure(const QSizeF &available) {
        if (m_measuredIn == available)
            return m_measured;
        QSizeF offered(qMin<qreal>(available.width(), maxWidth()),
                       qMin<qreal>(available.height(), maxHeight()));
        if (preferredWidth() > 0)
            offered.setWidth(qMin<qreal>(offered.width(), preferredWidth()));
        if (preferredHeight() > 0)
            offered.setHeight(qMin<qreal>(offered.height(), preferredHeight()));
        // Set first, so that what the content does to itself here does not ask
        // for another pass.
        m_measuredIn = available;
        QSizeF size  = contentSize(offered);
        if (preferredWidth() > 0)
            size.setWidth(preferredWidth());
        if (preferredHeight() > 0)
            size.setHeight(preferredHeight());
        m_measured   = {qMax<qreal>(minWidth(), qMin<qreal>(size.width(), maxWidth())),
                        qMax<qreal>(minHeight(), qMin<qreal>(size.height(), maxHeight()))};
        m_measuredIn = available;
        return m_measured;
    }

    void Control::place(const QRectF &slot) {
        const QSizeF size = measure(slot.size());
        const bool   fillW =
            horizontalAlignment() == HorizontalAlignment::Fill && preferredWidth() <= 0;
        const bool fillH = verticalAlignment() == VerticalAlignment::Fill && preferredHeight() <= 0;
        const qreal w    = fillW ? qMax<qreal>(minWidth(), qMin<qreal>(slot.width(), maxWidth())) :
                                   qMin(size.width(), slot.width());
        const qreal h = fillH ? qMax<qreal>(minHeight(), qMin<qreal>(slot.height(), maxHeight())) :
                                size.height();
        qreal       x = slot.x(), y = slot.y();
        if (horizontalAlignment() == HorizontalAlignment::Center || (fillW && w < slot.width()))
            x += (slot.width() - w) / 2;
        else if (horizontalAlignment() == HorizontalAlignment::Right)
            x += slot.width() - w;
        if (verticalAlignment() == VerticalAlignment::Center || (fillH && h < slot.height()))
            y += (slot.height() - h) / 2;
        else if (verticalAlignment() == VerticalAlignment::Bottom)
            y += slot.height() - h;
        setFrame({x, y, w, h});
    }

    void Control::setFrame(const QRectF &frame) {
        ++passes;
        const QPointF at(qRound(frame.x()), qRound(frame.y()));
        const QRectF whole(at,
                           QSizeF(qRound(frame.right()) - at.x(), qRound(frame.bottom()) - at.y()));
        const bool   resized = whole.size() != m_frame.size();
        if (whole != m_frame) {
            m_frame = whole;
            item()->setPosition(whole.topLeft());
            item()->setSize(whole.size());
            moved << this;
        }
        if (resized || !m_arranged) {
            m_arranged = true;
            arrange(whole.size());
        }
        if (--passes)
            return;
        const auto told = std::exchange(moved, {});
        for (const auto &control : told)
            if (control)
                Q_EMIT control->layoutFrameChanged(control->m_frame);
    }

    void Control::invalidateLayout() {
        Control *control = this;
        for (;;) {
            control->m_measuredIn = {-1, -1};
            control->m_arranged   = false;
            Control *holder       = NodeItem::controlHolding(control->item());
            if (!holder)
                break;
            control = holder;
        }
        control->item()->polish();
    }

    SkinnedControl::SkinnedControl(const char *skin, QObject *parent)
        : Control(parent)
        , m_name(skin) {}

    SkinnedControl::~SkinnedControl() {
        // Before the control is half gone: the skin's bindings read it.
        delete m_skin;
    }

    QQuickItem *SkinnedControl::skin() {
        if (!m_skin) {
            m_skin             = Runtime::createSkin(m_name, this, item());
            const auto resized = [this] {
                if (!m_asking)
                    invalidateLayout();
            };
            connect(m_skin, &QQuickItem::implicitWidthChanged, this, resized);
            connect(m_skin, &QQuickItem::implicitHeightChanged, this, resized);
        }
        return m_skin;
    }

    QSizeF SkinnedControl::contentSize(const QSizeF &available) {
        skin();
        m_asking = true;
        m_skin->setProperty("availableWidth", available.width());
        const QSizeF size(qMin(available.width(), m_skin->implicitWidth()),
                          m_skin->implicitHeight());
        m_asking = false;
        return size;
    }

    void SkinnedControl::arrange(const QSizeF &size) {
        skin();
        m_asking = true;
        m_skin->setProperty("availableWidth", size.width());
        m_skin->setSize(size);
        m_asking = false;
    }

}
