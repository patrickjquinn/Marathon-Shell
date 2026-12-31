#include "input.h"
#include "node.h"

#include <QGuiApplication>
#include <QQmlEngine>
#include <QQuickWindow>
#include <QStyleHints>

namespace bb::cascades {

    Keyboard *Keyboard::instance() {
        static auto *keyboard = new Keyboard;
        return keyboard;
    }

    void Keyboard::setNavigating(bool navigating) {
        if (m_navigating == navigating)
            return;
        m_navigating = navigating;
        Q_EMIT navigatingChanged();
    }

    TouchEvent::TouchEvent(TouchType::Type type, QPointF local, QPointF window, int pointer,
                           VisualNode *target)
        : m_type(type)
        , m_local(local)
        , m_window(window)
        , m_pointer(pointer)
        , m_target(target) {
        // Handlers in QML may not keep or delete it.
        QQmlEngine::setObjectOwnership(this, QQmlEngine::CppOwnership);
    }

    namespace {
        // False once something under the point keeps what is below it from the
        // touch.
        bool collect(QQuickItem *item, QPointF scene, QList<VisualNode *> *found) {
            if (!item->isVisible() || !item->isEnabled())
                return true;
            const QPointF at     = item->mapFromScene(scene);
            const bool    inside = item->contains(at);
            if (item->clip() && !inside)
                return true;
            auto       *node = dynamic_cast<NodeItem *>(item);
            VisualNode *own  = node ? node->node() : nullptr;
            bool        go   = true;
            const auto  mode = own ? own->touchPropagationMode() : TouchPropagationMode::Default;
            if (mode != TouchPropagationMode::None) {
                QList<QQuickItem *> children = item->childItems();
                std::stable_sort(children.begin(), children.end(),
                                 [](QQuickItem *a, QQuickItem *b) { return a->z() < b->z(); });
                for (qsizetype i = children.size() - 1; go && i >= 0; --i)
                    go = collect(children[i], scene, found);
            }
            if (own) {
                if (inside && mode != TouchPropagationMode::PassThrough && !found->contains(own))
                    found->append(own);
                return go &&
                    (!inside || own->overlapTouchPolicy() == OverlapTouchPolicy::Allow ||
                     mode == TouchPropagationMode::PassThrough || !found->contains(own));
            }
            return go && !(inside && item->acceptedMouseButtons());
        }
    }

    QList<VisualNode *> nodesAt(QQuickItem *root, QPointF scene) {
        QList<VisualNode *> found;
        collect(root, scene, &found);
        // What holds a node that was found has the touch too.
        for (qsizetype i = 0; i < found.size(); ++i)
            if (NodeItem *holder = NodeItem::holding(found[i]->item());
                holder && !found.contains(holder->node()))
                found.append(holder->node());
        return found;
    }

    Input::Input(QQuickWindow *window)
        : QObject(window)
        , m_window(window) {
        m_hold.setSingleShot(true);
        m_hold.setInterval(QGuiApplication::styleHints()->mousePressAndHoldInterval());
        connect(&m_hold, &QTimer::timeout, this, &Input::held);
        window->installEventFilter(this);
    }

    bool Input::eventFilter(QObject *, QEvent *event) {
        switch (event->type()) {
            case QEvent::MouseButtonPress:
            case QEvent::MouseMove:
            case QEvent::MouseButtonRelease: {
                const auto *mouse = static_cast<QMouseEvent *>(event);
                if (mouse->source() != Qt::MouseEventNotSynthesized)
                    break;
                if (event->type() == QEvent::MouseMove) {
                    if (m_down)
                        move(mouse->position());
                } else if (mouse->button() == Qt::RightButton &&
                           event->type() == QEvent::MouseButtonPress) {
                    press(mouse->position(), 0);
                    m_hold.stop();
                    askForMenu();
                    cancel();
                } else if (mouse->button() == Qt::LeftButton) {
                    if (event->type() == QEvent::MouseButtonPress)
                        press(mouse->position(), 0);
                    else
                        release(mouse->position());
                }
                break;
            }
            case QEvent::TouchBegin:
            case QEvent::TouchUpdate:
            case QEvent::TouchEnd: {
                const auto *touch  = static_cast<QTouchEvent *>(event);
                const auto &points = touch->points();
                if (points.size() >= 2) {
                    pinch(touch);
                    break;
                }
                const QEventPoint &point = points.first();
                if (m_pinching) {
                    m_pinching = event->type() != QEvent::TouchEnd;
                    break;
                }
                if (point.state() == QEventPoint::Pressed)
                    press(point.position(), point.id());
                else if (point.state() == QEventPoint::Updated && m_down)
                    move(point.position());
                else if (point.state() == QEventPoint::Released && m_down)
                    release(point.position());
                break;
            }
            case QEvent::TouchCancel: cancel(); break;
            case QEvent::KeyPress:
            case QEvent::KeyRelease: key(static_cast<QKeyEvent *>(event)); break;
            default: break;
        }
        return false;
    }

    void Input::send(TouchType::Type type, QPointF at) {
        // Handlers may destroy nodes, this one's own included.
        const auto path = m_path;
        for (qsizetype i = 0; i < path.size(); ++i) {
            if (!path[i])
                continue;
            const QPointF local  = path[i]->item()->mapFromScene(at);
            const bool    inside = type != TouchType::Up && type != TouchType::Cancel &&
                path[i]->item()->contains(local);
            const bool was = m_inside.value(i);
            if (i < m_inside.size())
                m_inside[i] = inside;
            if (inside && !was) {
                TouchEnterEvent entered(type, local, at, m_pointer, path.first());
                Q_EMIT path[i]->touchEnter(&entered);
            }
            if (path[i]) {
                TouchEvent event(type, local, at, m_pointer, path.first());
                Q_EMIT path[i]->touch(&event);
            }
            if (path[i] && !inside && was) {
                TouchExitEvent left(type, local, at, m_pointer, path.first());
                Q_EMIT path[i]->touchExit(&left);
            }
        }
    }

    void Input::press(QPointF at, int pointer) {
        Keyboard::instance()->setNavigating(false);
        m_path.clear();
        for (VisualNode *node : nodesAt(m_window->contentItem(), at))
            m_path << node;
        m_inside  = QList<bool>(m_path.size(), false);
        m_pointer = pointer;
        m_pressed = m_at = at;
        m_down           = true;
        m_moved = m_wasHeld = false;
        m_hold.start();
        send(TouchType::Down, at);
    }

    void Input::move(QPointF at) {
        m_at = at;
        if (!m_moved &&
            (at - m_pressed).manhattanLength() >
                QGuiApplication::styleHints()->startDragDistance()) {
            m_moved = true;
            m_hold.stop();
        }
        for (const auto &node : std::as_const(m_path))
            if (node && node->item()->property("moving").toBool()) {
                cancel();
                return;
            }
        send(TouchType::Move, at);
    }

    void Input::release(QPointF at) {
        m_hold.stop();
        const bool tapped = m_down && !m_moved && !m_wasHeld;
        m_down            = false;
        send(TouchType::Up, at);
        if (!tapped)
            return;
        const bool twice = m_sinceTap.isValid() &&
            m_sinceTap.elapsed() < QGuiApplication::styleHints()->mouseDoubleClickInterval() &&
            (at - m_lastTap).manhattanLength() <
                2 * QGuiApplication::styleHints()->startDragDistance();
        if (twice)
            m_sinceTap.invalidate();
        else
            m_sinceTap.start();
        m_lastTap       = at;
        const auto path = m_path;
        for (const auto &node : path) {
            if (!node)
                continue;
            // A control that is tapped keeps the tap from what holds it.
            const bool    last  = node->takesTaps();
            const QPointF local = node->item()->mapFromScene(at);
            for (const QPointer<GestureHandler> handler : node->gestureHandlers()) {
                if (auto *tap = qobject_cast<TapHandler *>(handler)) {
                    TapEvent event(local);
                    QQmlEngine::setObjectOwnership(&event, QQmlEngine::CppOwnership);
                    Q_EMIT tap->tapped(&event);
                } else if (auto *doubleTap = qobject_cast<DoubleTapHandler *>(handler);
                           doubleTap && twice) {
                    DoubleTapEvent event(local);
                    QQmlEngine::setObjectOwnership(&event, QQmlEngine::CppOwnership);
                    Q_EMIT doubleTap->doubleTapped(&event);
                }
            }
            if (last)
                break;
        }
    }

    void Input::cancel() {
        if (!m_down)
            return;
        m_down = false;
        m_hold.stop();
        send(TouchType::Cancel, m_at);
    }

    void Input::held() {
        m_wasHeld       = true;
        const auto path = m_path;
        for (const auto &node : path) {
            if (!node)
                continue;
            for (const QPointer<GestureHandler> handler : node->gestureHandlers())
                if (auto *press = qobject_cast<LongPressHandler *>(handler)) {
                    LongPressEvent event(node->item()->mapFromScene(m_at));
                    QQmlEngine::setObjectOwnership(&event, QQmlEngine::CppOwnership);
                    Q_EMIT press->longPressed(&event);
                }
        }
        askForMenu();
    }

    bool Input::askForMenu() {
        for (const auto &node : std::as_const(m_path))
            if (auto *control = qobject_cast<Control *>(node); control &&
                (!control->contextActions().isEmpty() || control->contextMenuHandler())) {
                Q_EMIT menuRequested(control);
                return true;
            }
        return false;
    }

    void Input::pinch(const QTouchEvent *event) {
        const QPointF a = event->points()[0].position(), b = event->points()[1].position();
        const QLineF  line(a, b);
        const bool    ended = event->type() == QEvent::TouchEnd ||
            event->points()[0].state() == QEventPoint::Released ||
            event->points()[1].state() == QEventPoint::Released;
        const bool started = !m_pinching && !ended;
        if (started) {
            cancel();
            m_path.clear();
            for (VisualNode *node : nodesAt(m_window->contentItem(), line.center()))
                m_path << node;
            m_pinching      = true;
            m_pinchDistance = qMax(1., line.length());
            m_pinchAngle    = line.angle();
        }
        const auto path = m_path;
        for (const auto &node : path) {
            if (!node)
                continue;
            for (const QPointer<GestureHandler> handler : node->gestureHandlers()) {
                auto *pinch = qobject_cast<PinchHandler *>(handler);
                if (!pinch)
                    continue;
                PinchEvent now(node->item()->mapFromScene(line.center()), line.length(),
                               line.length() / m_pinchDistance, m_pinchAngle - line.angle());
                QQmlEngine::setObjectOwnership(&now, QQmlEngine::CppOwnership);
                if (started)
                    Q_EMIT pinch->pinchStarted(&now);
                else if (ended)
                    Q_EMIT pinch->pinchEnded(&now);
                else
                    Q_EMIT pinch->pinchUpdated(&now);
            }
        }
    }

    int Input::keyCode(const QKeyEvent *event) {
        switch (event->key()) {
            case Qt::Key_Return:
            case Qt::Key_Enter: return 13;
            case Qt::Key_Backspace: return 8;
            case Qt::Key_Tab: return 9;
            case Qt::Key_Escape: return 27;
            case Qt::Key_Delete: return 127;
            case Qt::Key_Left: return 0xf051;
            case Qt::Key_Up: return 0xf052;
            case Qt::Key_Right: return 0xf053;
            case Qt::Key_Down: return 0xf054;
            default: break;
        }
        if (!event->text().isEmpty() && event->text().front().isPrint())
            return event->text().front().toLower().unicode();
        return event->key() < 0x80 ? QChar(event->key()).toLower().unicode() : event->key();
    }

    void Input::key(QKeyEvent *event) {
        const bool pressed = event->type() == QEvent::KeyPress;
        if (pressed)
            Keyboard::instance()->setNavigating(
                event->key() == Qt::Key_Tab || event->key() == Qt::Key_Backtab ||
                (event->key() >= Qt::Key_Left && event->key() <= Qt::Key_Down) ||
                (Keyboard::instance()->navigating() && event->text().isEmpty()) ||
                event->key() == Qt::Key_Return);
        KeyEvent sent(keyCode(event), event->text(), event->modifiers(), pressed);
        QQmlEngine::setObjectOwnership(&sent, QQmlEngine::CppOwnership);
        QList<QPointer<KeyListener>> listeners;
        for (QQuickItem *item = m_window->activeFocusItem(); item; item = item->parentItem())
            if (auto *node = dynamic_cast<NodeItem *>(item); node && node->control())
                for (KeyListener *listener : node->control()->keyListeners())
                    listeners << listener;
        for (const auto &listener : std::as_const(listeners)) {
            if (!listener)
                continue;
            Q_EMIT listener->keyEvent(&sent);
            if (!listener)
                continue;
            if (!pressed)
                Q_EMIT listener->keyReleased(&sent);
            else if (event->isAutoRepeat())
                Q_EMIT listener->keyLongPressed(&sent);
            else
                Q_EMIT listener->keyPressed(&sent);
        }
        if (pressed && event->key() == Qt::Key_Menu)
            if (auto *focused = NodeItem::controlHolding(m_window->activeFocusItem())) {
                m_path = {focused};
                askForMenu();
            }
    }

}
