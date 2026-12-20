#include "src/wayland/keyboardmodifiers.h"

#include <QCoreApplication>
#include <QKeyEvent>
#include <QWaylandSeat>
#include <QtWaylandCompositor/private/qwaylandkeyboard_p.h>

static xkb_state *seatState(QWaylandSeat *seat) {
    return seat->keyboard() ? QWaylandKeyboardPrivate::get(seat->keyboard())->xkbState() : nullptr;
}

bool KeyboardModifiers::filter(QObject *watched, QEvent *event, QWaylandSeat *seat) {
    const QEvent::Type type = event->type();
    if (type != QEvent::KeyPress && type != QEvent::KeyRelease)
        return false;
    xkb_state *state = seatState(seat);
    if (!state)
        return false;
    // The keymap takes the key after the window has it.
    if (!m_queued) {
        m_queued = true;
        QMetaObject::invokeMethod(
            this,
            [this, seat] {
                m_queued = false;
                update(seat);
            },
            Qt::QueuedConnection);
    }
    // Qt 6.12's compositor keyboard sets the modifiers it sends an app to the
    // key event's own when they differ, and a key typed with the Q25's Alt
    // (ISO_Level3_Shift, Mod5), held, latched or locked, comes without it:
    // apps typed "w" for Alt+W, not "1", while the shell's own fields were
    // right. With the level-3 shift on, a key's event says so. Qt 6.11's
    // keyboard tracks no level-3 shift: there the mark reads as a mismatch
    // and the app is sent modifiers without Alt.
#if QT_VERSION < QT_VERSION_CHECK(6, 12, 0)
    return false;
#endif
    const auto *keyEvent = static_cast<QKeyEvent *>(event);
    if (keyEvent->modifiers() & Qt::GroupSwitchModifier ||
        xkb_state_mod_name_is_active(state, "Mod5", XKB_STATE_MODS_EFFECTIVE) <= 0)
        return false;
    QKeyEvent level3(type, keyEvent->key(), keyEvent->modifiers() | Qt::GroupSwitchModifier,
                     keyEvent->nativeScanCode(), keyEvent->nativeVirtualKey(),
                     keyEvent->nativeModifiers(), keyEvent->text(), keyEvent->isAutoRepeat(),
                     keyEvent->count(), keyEvent->device());
    QCoreApplication::sendEvent(watched, &level3);
    return true;
}

void KeyboardModifiers::update(QWaylandSeat *seat) {
    xkb_state *state = seatState(seat);
    if (!state)
        return;
    const auto of = [state](const char *name) {
        if (xkb_state_mod_name_is_active(state, name, XKB_STATE_MODS_LOCKED) > 0)
            return Locked;
        if (xkb_state_mod_name_is_active(state, name, XKB_STATE_MODS_LATCHED) > 0)
            return Latched;
        return Off;
    };
    const State shift = of(XKB_MOD_NAME_SHIFT);
    const State alt   = of("Mod5");
    if (shift == m_shift && alt == m_alt)
        return;
    m_shift = shift;
    m_alt   = alt;
    emit changed();
}
