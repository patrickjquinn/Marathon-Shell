#include "scroller.h"
#include "node.h"
#include "runtime.h"
#include "style.h"

namespace bb::cascades {

    Scroller::Scroller(Control *control)
        : QObject(control)
        , m_view(Runtime::createSkin("ScrollerSkin", control, control->item()))
        , m_content(m_view->property("contentItem").value<QQuickItem *>())
        , m_control(control) {
        connect(m_view, SIGNAL(contentXChanged()), this, SLOT(tellMoved()));
        connect(m_view, SIGNAL(contentYChanged()), this, SLOT(tellMoved()));
        connect(m_view, SIGNAL(movingChanged()), this, SLOT(tellMoving()));
        connect(m_view, SIGNAL(draggingChanged()), this, SLOT(tellDragging()));
    }

    void Scroller::tellMoved() {
        Q_EMIT moved();
    }

    void Scroller::tellMoving() {
        // Input keeps touches and taps from a view that moves.
        m_control->item()->setProperty("moving", isMoving());
        Q_EMIT movingChanged();
    }

    void Scroller::tellDragging() {
        Q_EMIT draggingChanged(m_view->property("dragging").toBool());
    }

    void Scroller::setGeometry(const QSizeF &view, const QSizeF &content) {
        m_view->setSize(view);
        m_view->setProperty("contentWidth", content.width());
        m_view->setProperty("contentHeight", content.height());
    }

    void Scroller::setDirections(bool horizontal, bool vertical) {
        m_view->setProperty("horizontal", horizontal);
        m_view->setProperty("vertical", vertical);
    }

    void Scroller::setIndicator(bool shown) {
        m_view->setProperty("indicator", shown);
    }

    QPointF Scroller::position() const {
        return {m_view->property("contentX").toReal(), m_view->property("contentY").toReal()};
    }

    void Scroller::setPosition(QPointF position) {
        m_view->setProperty("contentX", position.x());
        m_view->setProperty("contentY", position.y());
    }

    void Scroller::scrollTo(QPointF position, bool animated) {
        QMetaObject::invokeMethod(m_view, "scrollTo", Q_ARG(double, position.x()),
                                  Q_ARG(double, position.y()),
                                  Q_ARG(bool, animated && !Style::instance()->reduceMotion()));
    }

    bool Scroller::isMoving() const {
        return m_view->property("moving").toBool();
    }

    qreal Scroller::pulled(bool horizontal) const {
        const QPointF at = position();
        return qMax(0., horizontal ? -at.x() : -at.y());
    }

}
