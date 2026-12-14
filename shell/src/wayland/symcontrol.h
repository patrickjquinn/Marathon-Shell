#pragma once

#include <QElapsedTimer>
#include <QtGlobal>

#include <functional>

class QEvent;
class QObject;
class QWaylandSeat;

// The Q25's Sym key held with a letter KeyRouting::symIsControl() names is
// Ctrl and the letter. Control goes into the seat keyboard's state as a real
// Ctrl key would, so an app's next key with Sym still held keeps its Sym
// meaning.
class SymControl {
  public:
    // A window's key event; true when its Ctrl form went to watched instead.
    bool filter(QObject *watched, QEvent *event, QWaylandSeat *seat);

    // Sym+Shift+V, which no window receives.
    std::function<void()> historyRequested;
    // Sym tapped (let go within 400 ms, no key between): the emoji keyboard,
    // as a BlackBerry's Sym key alone opened its symbols. A key pressed with
    // it (Ctrl's letters, a symbol) or a hold that came to nothing is not one.
    std::function<void()> tapped;

  private:
    bool          m_symHeld = false;
    bool          m_symOnly = false;
    QElapsedTimer m_symSince;
    bool          m_sending = false;
    bool          m_app     = false;
    bool          m_history = false;
    quint32       m_symCode = 0;
    int           m_key     = 0;
};
