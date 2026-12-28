#pragma once

#include <QElapsedTimer>
#include <QObject>
#include <QPointF>
#include <QPointer>

#include <functional>

class QPointingDevice;
class QWindow;

// The Passport keyboard's capacitive touchpad (the Synaptics DSX on i2c6 @
// 0x20) is an absolute touchscreen to the kernel and Qt: evdevtouch maps the
// whole strip across the panel, so a finger touching it used to arrive as a
// touch at some arbitrary spot on the screen - tapping buttons, moving the
// caret and stealing focus while typing. This filter takes those touches
// before QML/apps see them and turns the strip into a relative pointer: a
// finger moves the mouse pointer (20% of the raw travel), a tap clicks at the
// pointer's position - and while a text field is taking input the click is
// dropped, only the pointer moves.
class KeyboardTouchpad : public QObject {
  public:
    // typingProbe: true while a text field (shell or app) is taking input -
    // a tap must not click then. Provided by main.cpp from the compositor
    // (focusedTextInputEnabled).
    KeyboardTouchpad(QWindow *window, std::function<bool()> typingProbe = {});

  protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

  private:
    static bool isKeyboardTouchpad(const QPointingDevice *device);
    bool        typing() const;
    void        movePointer(QPointF step);
    void        click();
    void        reset();

    QPointer<QWindow>  m_window;
    QPointingDevice   *m_device = nullptr;
    QPointF            m_pos;
    QPointF            m_lastRaw;
    QPointF            m_pressRaw;
    QElapsedTimer      m_clock;
    qint64             m_pressAt = 0;
    bool               m_active  = false;
    bool               m_moved   = false;
    QPointF            m_carry;
    std::function<bool()> m_typingProbe;
};
