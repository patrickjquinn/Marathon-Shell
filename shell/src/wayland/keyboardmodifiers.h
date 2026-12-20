#pragma once

#include <QObject>

class QEvent;
class QWaylandSeat;

// A hardware keyboard's Shift and Alt as the seat's keymap holds them: a tap
// latches one for the next key and a second tap locks it (q25.xkb-symbols).
// The status bar shows what is latched or locked.
class KeyboardModifiers : public QObject {
    Q_OBJECT
    Q_PROPERTY(State shift READ shift NOTIFY changed)
    Q_PROPERTY(State alt READ alt NOTIFY changed)

  public:
    // NOLINTNEXTLINE(performance-enum-size): a Q_PROPERTY type QML reads as int
    enum State {
        Off,
        Latched,
        Locked
    };
    Q_ENUM(State)

    using QObject::QObject;

    State shift() const {
        return m_shift;
    }
    State alt() const {
        return m_alt;
    }

    // A window's key event, before the seat's keymap takes the key; true when
    // a copy marked with the level-3 shift went to watched instead.
    bool filter(QObject *watched, QEvent *event, QWaylandSeat *seat);

  signals:
    void changed();

  private:
    void  update(QWaylandSeat *seat);

    State m_shift  = Off;
    State m_alt    = Off;
    bool  m_queued = false;
};
