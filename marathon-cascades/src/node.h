#pragma once

#include <bb/cascades/control.h>
#include <QQuickItem>

namespace bb::cascades {

    // The Qt Quick item behind a VisualNode: its transform, its background and
    // the start of its layout pass.
    class NodeItem : public QQuickItem {
      public:
        explicit NodeItem(VisualNode *node);

        VisualNode *node() const {
            return m_node;
        }
        Control *control() const {
            return qobject_cast<Control *>(m_node);
        }
        // The node that holds an item, skins in between passed over.
        static NodeItem *holding(QQuickItem *item);
        static Control  *controlHolding(QQuickItem *item);

        // Takes the keyboard from anything in an item that goes from sight.
        static void dropFocus(QQuickItem *item);

        void        show(VisualNode::Value which, float value);
        float       shown(VisualNode::Value which) const {
            return m_shown[which];
        }
        void setPivot(QPointF pivot);
        void setBackground(const Paint &paint);
        void detach() {
            m_node = nullptr;
        }

      protected:
        void     updatePolish() override;
        QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
        void     keyPressEvent(QKeyEvent *event) override;
        void     geometryChange(const QRectF &now, const QRectF &before) override;

      private:
        class Transform;
        VisualNode *m_node;
        Transform  *m_transform                     = nullptr;
        float       m_shown[VisualNode::ValueCount] = {1, 0, 0, 1, 1, 0};
        QPointF     m_pivot;
        Paint       m_background;
        bool        m_backgroundChanged = false;
    };

}
