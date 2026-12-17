#ifndef EINKINPUT_H
#define EINKINPUT_H

#include "marathon-shell-native/src/eink.cxxqt.h"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QHash>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QObject>
#include <QPointerEvent>
#include <QTimer>

#include <algorithm>

// The e-paper waveform policy (eink.rs) hears input as the compositor
// receives it, before any item: the panel goes to its fast waveform on the
// touch-down itself, not after the first moved frames. After a wake or an
// unlock it holds the window's updates a moment, so the panel draws the
// settled scene once rather than each step to it.
class EinkInput : public QObject {
  public:
    using QObject::QObject;

    // Power, volume and the other keys that type nothing would otherwise
    // put the wake picture in text's greys.
    static bool typing(const QKeyEvent &e) {
        switch (e.key()) {
            case Qt::Key_Backspace:
            case Qt::Key_Delete:
            case Qt::Key_Return:
            case Qt::Key_Enter:
            case Qt::Key_Tab:
            case Qt::Key_Left:
            case Qt::Key_Right:
            case Qt::Key_Up:
            case Qt::Key_Down: return true;
            default: return !e.text().isEmpty() && e.text().front().isPrint();
        }
    }

  protected:
    bool eventFilter(QObject *watched, QEvent *event) override {
        if (!watched->isWindowType())
            return QObject::eventFilter(watched, event);
        const auto at = [event](auto report) {
            const auto *pointer = static_cast<QPointerEvent *>(event);
            if (pointer->pointCount() > 0) {
                const QPointF p = pointer->points().constFirst().globalPosition();
                report(float(p.x()), float(p.y()));
            }
        };
        // Qt's mouse events made from touch repeat it, in other coordinates.
        if (const auto *mouse = dynamic_cast<QMouseEvent *>(event);
            mouse && mouse->source() != Qt::MouseEventNotSynthesized)
            return QObject::eventFilter(watched, event);
        switch (event->type()) {
            case QEvent::UpdateRequest: {
                if (const auto held = m_holding.find(watched); held != m_holding.end()) {
                    held->last = m_clock.elapsed();
                    return true;
                }
                const unsigned held = marathon::eink::held_ms();
                if (held == 0)
                    break;
                const qint64 now = m_clock.elapsed();
                m_holding.insert(watched, {now, now + held + kSettleCapMs});
                connect(watched, &QObject::destroyed, this,
                        [this, watched] { m_holding.remove(watched); });
                QTimer::singleShot(held, watched, [this, watched] { settle(watched); });
                return true;
            }
            case QEvent::TouchBegin:
            case QEvent::MouseButtonPress: at(marathon::eink::press); break;
            case QEvent::TouchUpdate: at(marathon::eink::motion); break;
            case QEvent::MouseMove:
                if (static_cast<QMouseEvent *>(event)->buttons() != Qt::NoButton)
                    at(marathon::eink::motion);
                break;
            case QEvent::TouchEnd:
            case QEvent::TouchCancel:
            case QEvent::MouseButtonRelease: marathon::eink::release(); break;
            case QEvent::Wheel: marathon::eink::scroll(); break;
            case QEvent::KeyPress: {
                const int key = static_cast<QKeyEvent *>(event)->key();
                // KEY_REFRESH, as xkb (XF86Reload) or Qt's evdev map names it.
                if (key == Qt::Key_Reload || key == Qt::Key_Refresh)
                    marathon::eink::refresh();
                else if (typing(*static_cast<QKeyEvent *>(event)))
                    marathon::eink::key();
                break;
            }
            default: break;
        }
        return QObject::eventFilter(watched, event);
    }

  private:
    // Past the hold, updates still wait until the scene has asked for none
    // for kQuietMs, for at most kSettleCapMs more.
    static constexpr qint64 kQuietMs     = 50;
    static constexpr qint64 kSettleCapMs = 300;

    struct Hold {
        qint64 last;
        qint64 until;
    };

    void settle(QObject *window) {
        const auto   held = m_holding.constFind(window);
        const qint64 now  = m_clock.elapsed();
        if (held == m_holding.cend())
            return;
        if (const qint64 quiet = now - held->last; quiet < kQuietMs && now < held->until) {
            QTimer::singleShot(std::min(kQuietMs - quiet, held->until - now), window,
                               [this, window] { settle(window); });
            return;
        }
        m_holding.remove(window);
        disconnect(window, &QObject::destroyed, this, nullptr);
        QCoreApplication::postEvent(window, new QEvent(QEvent::UpdateRequest));
    }

    QHash<QObject *, Hold> m_holding;
    QElapsedTimer          m_clock = [] {
        QElapsedTimer t;
        t.start();
        return t;
    }();
};

#endif
