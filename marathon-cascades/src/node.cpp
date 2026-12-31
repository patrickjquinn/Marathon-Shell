#include "node.h"
#include "picture.h"

#include <QQuickTransform>
#include <QQuickWindow>
#include <QSGImageNode>
#include <QSGRectangleNode>

namespace bb::cascades {

    class NodeItem::Transform : public QQuickTransform {
      public:
        explicit Transform(NodeItem *item)
            : QQuickTransform(item)
            , m_item(item) {}
        void applyTo(QMatrix4x4 *matrix) const override {
            const float  *v = m_item->m_shown;
            const QPointF pivot(m_item->width() / 2 + m_item->m_pivot.x(),
                                m_item->height() / 2 + m_item->m_pivot.y());
            matrix->translate(pivot.x() + v[VisualNode::TranslationX],
                              pivot.y() + v[VisualNode::TranslationY]);
            matrix->rotate(v[VisualNode::RotationZ], 0, 0, 1);
            matrix->scale(v[VisualNode::ScaleX], v[VisualNode::ScaleY]);
            matrix->translate(-pivot.x(), -pivot.y());
        }
        using QQuickTransform::update;

      private:
        NodeItem *m_item;
    };

    NodeItem::NodeItem(VisualNode *node)
        : m_node(node) {}

    NodeItem *NodeItem::holding(QQuickItem *item) {
        for (QQuickItem *i = item ? item->parentItem() : nullptr; i; i = i->parentItem())
            if (auto *node = dynamic_cast<NodeItem *>(i); node && node->node())
                return node;
        return nullptr;
    }

    Control *NodeItem::controlHolding(QQuickItem *item) {
        NodeItem *node = holding(item);
        return node ? node->control() : nullptr;
    }

    void NodeItem::dropFocus(QQuickItem *item) {
        QQuickItem *focused = item->window() ? item->window()->activeFocusItem() : nullptr;
        if (focused && (focused == item || item->isAncestorOf(focused)))
            focused->setFocus(false);
    }

    void NodeItem::show(VisualNode::Value which, float value) {
        m_shown[which] = value;
        if (which == VisualNode::Opacity) {
            setOpacity(value);
            return;
        }
        if (!m_transform) {
            m_transform = new Transform(this);
            m_transform->appendToItem(this);
        }
        m_transform->update();
    }

    void NodeItem::setPivot(QPointF pivot) {
        m_pivot = pivot;
        if (m_transform)
            m_transform->update();
    }

    void NodeItem::setBackground(const Paint &paint) {
        m_background        = paint;
        m_backgroundChanged = true;
        setFlag(ItemHasContents);
        update();
    }

    void NodeItem::updatePolish() {
        if (auto *top = control(); top && !controlHolding(this))
            top->setFrame({position(), size()});
    }

    void NodeItem::keyPressEvent(QKeyEvent *event) {
        Control *focused = control();
        event->setAccepted(focused && hasActiveFocus() && focused->handleKey(event));
    }

    void NodeItem::geometryChange(const QRectF &now, const QRectF &before) {
        QQuickItem::geometryChange(now, before);
        if (now.size() == before.size())
            return;
        if (m_transform)
            m_transform->update();
        if (flags() & ItemHasContents) {
            m_backgroundChanged = true;
            update();
        }
        if (!controlHolding(this))
            polish();
    }

    QSGNode *NodeItem::updatePaintNode(QSGNode *old, UpdatePaintNodeData *) {
        const QColor color   = m_background.color().toQColor();
        const Image  picture = m_background.imagePaint().image();
        if (!picture.isNull() && width() >= 1 && height() >= 1) {
            auto *node = dynamic_cast<QSGImageNode *>(old);
            if (node && !m_backgroundChanged)
                return node;
            m_backgroundChanged = false;
            delete old;
            const qreal  ratio = window()->effectiveDevicePixelRatio();
            const QImage image =
                Picture::background(m_background.imagePaint(), m_node, (size() * ratio).toSize());
            if (image.isNull())
                return nullptr;
            node = window()->createImageNode();
            node->setOwnsTexture(true);
            node->setTexture(window()->createTextureFromImage(image));
            node->setRect(boundingRect());
            return node;
        }
        auto *node = dynamic_cast<QSGRectangleNode *>(old);
        if (!node)
            delete old;
        if (!color.isValid() || !color.alpha()) {
            delete node;
            return nullptr;
        }
        if (!node)
            node = window()->createRectangleNode();
        node->setRect(boundingRect());
        node->setColor(color);
        return node;
    }

}
