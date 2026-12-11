#pragma once

#include <QGuiApplication>
#include <QInputMethod>
#include <QQuickItem>
#include <QQuickWindow>

namespace InputItemGeometry {

    // Qt tells QInputMethod where the focus item is only when focus moves or
    // when the item moves while it takes text. An app's surface that took focus
    // during its launch zoom kept that smaller rectangle, and text-input v2
    // clips the keyboard rectangle it sends the app to it.
    inline void refresh(QQuickWindow *window) {
        QQuickItem *item = window->activeFocusItem();
        if (!item || item != QGuiApplication::focusObject())
            return;
        QInputMethod *inputMethod = QGuiApplication::inputMethod();
        inputMethod->setInputItemTransform(item->itemTransform(nullptr, nullptr));
        inputMethod->setInputItemRectangle(QRectF(0, 0, item->width(), item->height()));
    }

} // namespace InputItemGeometry
