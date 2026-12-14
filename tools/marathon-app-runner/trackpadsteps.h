#pragma once

#include <QCoreApplication>
#include <QKeyEvent>
#include <QQuickWindow>
#include <QWheelEvent>

#include <functional>

// The trackpad inside an app. The shell sends every app the trackpad's
// scrolling (wheel events) and, through the runner, its deliberate steps.
// While Silica has a view that takes a selection
// (MarathonTrackpad.selecting), steps move it as arrow keys and the
// scrolling is dropped; with none, steps are dropped and the scrolling
// moves the content.
namespace marathon::runner {

    // The arrow key for a step: one axis is -1 or 1, the other 0.
    inline int stepKey(int dx, int dy) {
        if (dy)
            return dy > 0 ? Qt::Key_Down : Qt::Key_Up;
        return dx > 0 ? Qt::Key_Right : Qt::Key_Left;
    }

    // A key pressed and let go in the window, where its focused item takes it.
    inline void sendKey(QQuickWindow *window, int key) {
        for (const QEvent::Type type : {QEvent::KeyPress, QEvent::KeyRelease}) {
            QKeyEvent event(type, key, Qt::NoModifier);
            QCoreApplication::sendEvent(window, &event);
        }
    }

    // Installed on the app's window when the keyboard has a trackpad
    // (MARATHON_TRACKPAD): drops wheel events while `selecting` says a view
    // takes the steps. Qt's compositor offers wl_seat version 4, so the
    // trackpad's scrolling reaches the app as a mouse wheel's would and
    // cannot be told apart from one.
    class TrackpadScrollFilter : public QObject {
      public:
        explicit TrackpadScrollFilter(std::function<bool()> selecting)
            : m_selecting(std::move(selecting)) {}

      protected:
        bool eventFilter(QObject *, QEvent *event) override {
            return event->type() == QEvent::Wheel && m_selecting();
        }

      private:
        std::function<bool()> m_selecting;
    };

} // namespace marathon::runner
