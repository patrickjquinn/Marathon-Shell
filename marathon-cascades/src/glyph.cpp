#include "glyph.h"

#include <QPainter>
#include <QPainterPath>

namespace bb::cascades {

    namespace {
        // On a square of 24.
        QPainterPath path(const QString &name) {
            QPainterPath p;
            const auto   line = [&p](std::initializer_list<QPointF> points) {
                p.moveTo(*points.begin());
                for (const QPointF *point = points.begin() + 1; point != points.end(); ++point)
                    p.lineTo(*point);
            };
            if (name == u"back") {
                line({{15, 4}, {7, 12}, {15, 20}});
            } else if (name == u"down") {
                line({{5, 9}, {12, 16}, {19, 9}});
            } else if (name == u"up") {
                line({{5, 15}, {12, 8}, {19, 15}});
            } else if (name == u"check") {
                line({{4.5, 12.5}, {10, 18}, {19.5, 6.5}});
            } else if (name == u"close") {
                line({{6, 6}, {18, 18}});
                line({{18, 6}, {6, 18}});
            } else if (name == u"tabs") {
                for (const qreal y : {6., 12., 18.})
                    line({{4, y}, {20, y}});
            } else if (name == u"more") {
                for (const qreal y : {5., 12., 19.})
                    p.addEllipse(QPointF(12, y), 0.9, 0.9);
            } else if (name == u"folder") {
                line({{3, 19}, {3, 5}, {9, 5}, {11, 8}, {21, 8}, {21, 19}, {3, 19}});
            } else if (name == u"file") {
                line({{6, 3}, {14, 3}, {18, 7}, {18, 21}, {6, 21}, {6, 3}});
                line({{14, 3}, {14, 7}, {18, 7}});
            }
            return p;
        }
    }

    Glyph::Glyph(QQuickItem *parent)
        : QQuickPaintedItem(parent) {
        setAntialiasing(true);
        connect(this, &Glyph::changed, this, [this] { update(); });
    }

    void Glyph::paint(QPainter *painter) {
        const qreal side = qMin(width(), height());
        painter->translate((width() - side) / 2, (height() - side) / 2);
        painter->scale(side / 24, side / 24);
        painter->setPen(QPen(m_color, 1.6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        painter->drawPath(path(m_name));
    }

}
