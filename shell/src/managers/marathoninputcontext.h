#pragma once

class QRectF;

// The on-screen keyboard's rect in the shell window, which the shell's input
// context reports as QInputMethod::keyboardRectangle(). Without that context
// (another QT_IM_MODULE) it goes nowhere.
void setMarathonKeyboardRect(const QRectF &rect);
// Whether a client's surface with the focus hears where the keyboard is.
void setMarathonKeyboardRectForClients(bool tell);
