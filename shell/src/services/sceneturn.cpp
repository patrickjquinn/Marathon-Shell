#include "sceneturn.h"

#include <QCoreApplication>
#include <QQuickItem>
#include <QQuickWindow>

void turnScene(QQuickWindow *window, int rotation) {
    QQuickItem *contentItem = window->contentItem();
    const qreal W           = window->width();
    const qreal H           = window->height();

    contentItem->setTransformOrigin(QQuickItem::TopLeft);
    contentItem->setRotation(rotation);
    contentItem->setSize(rotation % 180 ? QSizeF(H, W) : QSizeF(W, H));
    switch (rotation) {
        case 90: contentItem->setPosition(QPointF(W, 0)); break;
        case 180: contentItem->setPosition(QPointF(W, H)); break;
        case 270: contentItem->setPosition(QPointF(0, H)); break;
        default: contentItem->setPosition(QPointF(0, 0)); break;
    }
}

FirstFrameTurner::FirstFrameTurner(int rotation, QObject *parent)
    : QObject(parent)
    , m_rotation(rotation) {}

bool FirstFrameTurner::eventFilter(QObject *watched, QEvent *event) {
    if (event->type() == QEvent::Expose) {
        if (auto *window = qobject_cast<QQuickWindow *>(watched)) {
            turnScene(window, m_rotation);
            QCoreApplication::instance()->removeEventFilter(this);
            deleteLater();
        }
    }
    return QObject::eventFilter(watched, event);
}
