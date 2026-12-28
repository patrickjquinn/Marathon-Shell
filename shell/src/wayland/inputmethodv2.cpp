#include "inputmethodv2.h"

#include "src/wayland/waylandcompositor.h"

#include <QGuiApplication>
#include <QInputMethodEvent>
#include <QInputMethodQueryEvent>
#include <QKeyEvent>
#include <QWaylandCompositor>
#include <QWaylandKeyboard>
#include <QWaylandSeat>
#include <QWaylandSurface>
#include <QtWaylandCompositor/private/qwaylandkeyboard_p.h>

#include <cerrno>
#include <cstring>
#include <sys/mman.h>
#include <unistd.h>

#include "uskeymap_data.h"

extern "C" {
#include "input-method-v2-server.h"
}

namespace {

    MarathonInputMethodManagerV2 *managerOf(wl_resource *resource) {
        return static_cast<MarathonInputMethodManagerV2 *>(wl_resource_get_user_data(resource));
    }

    MarathonInputMethodV2 *imOf(wl_resource *resource) {
        return static_cast<MarathonInputMethodV2 *>(wl_resource_get_user_data(resource));
    }

    bool isModifierScanCode(uint32_t code) {
        // evdev: Shift(42,54) Ctrl(29,97) Alt(56,100) Meta(125,126)
        switch (code) {
        case 42: case 54: case 29: case 97: case 56: case 100: case 125: case 126:
            return true;
        default:
            return false;
        }
    }

    // Qt::InputMethodHints -> zwp_text_input_v3.content_purpose / content_hint.
    // A small forward map; fcitx5 uses purpose for the candidate UI and the
    // hint bitfield for the on-screen keyboard.
    void contentTypeFromHints(Qt::InputMethodHints hints, uint32_t *purpose, uint32_t *hint) {
        *purpose = 0; // normal
        *hint    = 0; // none
        if (hints & Qt::ImhDigitsOnly)
            *purpose = 2; // digits
        else if (hints & Qt::ImhFormattedNumbersOnly)
            *purpose = 3; // number
        else if (hints & Qt::ImhDialableCharactersOnly)
            *purpose = 4; // phone
        else if (hints & Qt::ImhUrlCharactersOnly)
            *purpose = 5; // url
        else if (hints & Qt::ImhEmailCharactersOnly)
            *purpose = 6; // email
        else if (hints & (Qt::ImhHiddenText | Qt::ImhSensitiveData))
            *purpose = 8; // password
        if (hints & Qt::ImhMultiLine)
            *hint |= 0x200; // multiline
        if (hints & Qt::ImhLatinOnly)
            *hint |= 0x100; // latin
        if (hints & Qt::ImhLowercaseOnly)
            *hint |= 0x8; // lowercase
        if (hints & Qt::ImhUppercaseOnly)
            *hint |= 0x10; // uppercase
        if (hints & Qt::ImhHiddenText)
            *hint |= 0x40; // hidden_text
        if (hints & Qt::ImhSensitiveData)
            *hint |= 0x80; // sensitive_data
        if (hints & Qt::ImhNoPredictiveText)
            *hint &= ~0x1u; // completion off (bitfield: leave unset)
    }

} // namespace

// ── Dispatch tables ────────────────────────────────────────────────────

static constexpr struct zwp_input_method_manager_v2_interface s_managerImpl = {
    /* get_input_method */
    [](wl_client *client, wl_resource *resource, wl_resource *seatResource, uint32_t id) {
        MarathonInputMethodManagerV2::getInputMethod(client, resource, seatResource, id);
    },
    /* destroy */
    [](wl_client *, wl_resource *resource) { wl_resource_destroy(resource); },
};

static constexpr struct zwp_input_method_v2_interface s_imImpl = {
    /* commit_string */
    [](wl_client *, wl_resource *resource, const char *text) {
        MarathonInputMethodV2::commitString(resource, text);
    },
    /* set_preedit_string */
    [](wl_client *, wl_resource *resource, const char *text, int32_t cursorBegin,
       int32_t cursorEnd) {
        MarathonInputMethodV2::setPreeditString(resource, text, cursorBegin, cursorEnd);
    },
    /* delete_surrounding_text */
    [](wl_client *, wl_resource *resource, uint32_t beforeLength, uint32_t afterLength) {
        MarathonInputMethodV2::deleteSurroundingText(resource, beforeLength, afterLength);
    },
    /* commit */
    [](wl_client *, wl_resource *resource, uint32_t serial) {
        MarathonInputMethodV2::commit(resource, serial);
    },
    /* get_input_popup_surface */
    [](wl_client *client, wl_resource *resource, uint32_t id, wl_resource *surface) {
        MarathonInputMethodV2::getInputPopupSurface(client, resource, id, surface);
    },
    /* grab_keyboard */
    [](wl_client *client, wl_resource *resource, uint32_t id) {
        MarathonInputMethodV2::grabKeyboard(client, resource, id);
    },
    /* destroy */
    [](wl_client *, wl_resource *resource) { MarathonInputMethodV2::imDestroyed(resource); },
};

static constexpr struct zwp_input_method_keyboard_grab_v2_interface s_grabImpl = {
    /* release */
    [](wl_client *, wl_resource *resource) { wl_resource_destroy(resource); },
};

static constexpr struct zwp_input_popup_surface_v2_interface s_popupImpl = {
    /* destroy */
    [](wl_client *, wl_resource *resource) { wl_resource_destroy(resource); },
};

static void grabResourceDestroyed(wl_resource *resource) {
    if (auto *im = imOf(resource))
        im->setGrabResource(nullptr);
}

static void popupResourceDestroyed(wl_resource *resource) {
    if (auto *im = imOf(resource))
        im->setPopupResource(nullptr);
}

// ── Manager ────────────────────────────────────────────────────────────

MarathonInputMethodManagerV2::MarathonInputMethodManagerV2(QWaylandCompositor *compositor)
    : QObject(compositor)
    , m_compositor(compositor) {
    m_global = wl_global_create(compositor->display(), &zwp_input_method_manager_v2_interface, 1,
                                this, &MarathonInputMethodManagerV2::bindManager);
    qInfo() << "[InputMethodV2] zwp_input_method_manager_v2 advertised";
}

MarathonInputMethodManagerV2::~MarathonInputMethodManagerV2() {
    wl_global_destroy(m_global);
    for (QPointer<MarathonInputMethodV2> im : std::as_const(m_inputMethods))
        if (im)
            delete im.data();
}

void MarathonInputMethodManagerV2::bindManager(wl_client *client, void *data, uint32_t version,
                                               uint32_t id) {
    wl_resource *resource = wl_resource_create(client, &zwp_input_method_manager_v2_interface,
                                               qMin<uint32_t>(version, 1u), id);
    if (!resource) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, &s_managerImpl, data, nullptr);
}

void MarathonInputMethodManagerV2::getInputMethod(wl_client *client, wl_resource *manager,
                                                  wl_resource *seatResource, uint32_t id) {
    auto         *self = managerOf(manager);
    QWaylandSeat *seat = QWaylandSeat::fromSeatResource(seatResource);
    if (!seat) {
        wl_resource_post_no_memory(manager);
        return;
    }

    wl_resource *resource = wl_resource_create(client, &zwp_input_method_v2_interface,
                                               wl_resource_get_version(manager), id);
    if (!resource) {
        wl_client_post_no_memory(client);
        return;
    }

    MarathonInputMethodV2 *existing = self->m_inputMethods.value(seat);
    auto                  *im       = new MarathonInputMethodV2(self, resource, seat);
    wl_resource_set_implementation(resource, &s_imImpl, im, nullptr);

    if (existing) {
        // Single slot per seat: issue `unavailable` as the only event on the
        // new object; it stays inert until destroyed.
        im->m_inert = true;
        zwp_input_method_v2_send_unavailable(resource);
        qWarning() << "[InputMethodV2] seat" << (const void*)seat
                   << "already has an input method; new binder is unavailable";
        return;
    }

    self->m_inputMethods.insert(seat, im);
    qInfo() << "[InputMethodV2] input method bound on seat" << (const void*)seat;

    // Whatever already holds text-input focus (a wayland text-input client or
    // one of the shell's own QML fields) activates the new slot now: fcitx5
    // usually starts after the field was focused.
    auto *wc = static_cast<WaylandCompositor *>(self->m_compositor);
    if (wc && wc->focusedTextInputEnabled()) {
        self->m_targets.insert(seat, Target::Surface);
        self->m_targetSurfaces.insert(seat, seat->keyboardFocus());
        im->sendActivate();
        im->resetSentState();
        im->sendSurroundingText(true);
        im->sendContentType(true);
        im->sendDone();
    } else if (self->m_targets.value(seat) == Target::Shell) {
        im->sendActivate();
        im->resetSentState();
        im->sendSurroundingText(true);
        im->sendContentType(true);
        im->sendDone();
    }
}

void MarathonInputMethodManagerV2::remove(QWaylandSeat *seat, MarathonInputMethodV2 *im) {
    if (m_inputMethods.value(seat) == im)
        m_inputMethods.remove(seat);
}

void MarathonInputMethodManagerV2::textInputEnabled(QWaylandSeat *seat, QWaylandSurface *surface) {
    m_targets.insert(seat, Target::Surface);
    m_targetSurfaces.insert(seat, surface);
    MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    if (!im || im->m_inert)
        return;
    if (seat->keyboardFocus() != surface)
        return;
    if (!im->m_active)
        im->sendActivate();
    im->resetSentState();
    im->sendSurroundingText(true);
    im->sendContentType(true);
    im->sendDone();
}

void MarathonInputMethodManagerV2::textInputDisabled(QWaylandSeat *seat, QWaylandSurface *surface) {
    // Only the surface the IME is activated for can deactivate it: when focus
    // moved to one of the shell's own fields, its activation already replaced
    // this one and the client's late disable must not drop it.
    if (m_targets.value(seat) != Target::Surface || m_targetSurfaces.value(seat) != surface)
        return;
    m_targets.insert(seat, Target::None);
    m_targetSurfaces.remove(seat);
    MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    if (!im || im->m_inert || !im->m_active)
        return;
    im->sendDeactivate();
    im->sendDone();
}

void MarathonInputMethodManagerV2::setShellTextInput(QWaylandSeat *seat, bool focused) {
    if (!seat)
        return;
    MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    if (focused) {
        m_targets.insert(seat, Target::Shell);
        if (!im || im->m_inert)
            return;
        if (!im->m_active)
            im->sendActivate();
        im->resetSentState();
        im->sendSurroundingText(true);
        im->sendContentType(true);
        im->sendDone();
        return;
    }
    if (m_targets.value(seat) != Target::Shell)
        return;
    m_targets.insert(seat, Target::None);
    if (!im || im->m_inert || !im->m_active)
        return;
    im->sendDeactivate();
    im->sendDone();
}

bool MarathonInputMethodManagerV2::hasActiveTextInput(QWaylandSeat *seat) const {
    const MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    return im && !im->m_inert && im->m_active && m_targets.value(seat) != Target::None;
}

QWaylandSurface *MarathonInputMethodManagerV2::popupSurface(QWaylandSeat *seat) const {
    const MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    return im ? im->popupSurface() : nullptr;
}

void MarathonInputMethodManagerV2::textInputUpdated(QWaylandSeat *seat,
                                                    Qt::InputMethodQueries queries) {
    if (m_applying)
        return; // echo of our own QInputMethodEvent delivery (see applyPending)
    MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    if (!im || im->m_inert)
        return;
    bool changed = false;
    if (queries & (Qt::ImSurroundingText | Qt::ImCursorPosition | Qt::ImAnchorPosition))
        changed = im->sendSurroundingText();
    if (queries & Qt::ImHints)
        changed = im->sendContentType() || changed;
    if (changed)
        im->sendDone();
}

bool MarathonInputMethodManagerV2::forwardKeyEvent(QWaylandSeat *seat, QKeyEvent *event) {
    MarathonInputMethodV2 *im = m_inputMethods.value(seat);
    if (!im || im->m_inert || !im->m_active || m_targets.value(seat) == Target::None)
        return false;
    return im->forwardKeyEvent(event);
}

// ── Input method object ────────────────────────────────────────────────

MarathonInputMethodV2::MarathonInputMethodV2(MarathonInputMethodManagerV2 *manager,
                                             wl_resource                  *resource,
                                             QWaylandSeat                 *seat)
    : QObject(manager)
    , m_manager(manager)
    , m_seat(seat)
    , m_resource(resource) {}

MarathonInputMethodV2::~MarathonInputMethodV2() {
    releaseGrab();
    releasePopup();
}

void MarathonInputMethodV2::imDestroyed(wl_resource *resource) {
    auto *im = imOf(resource);
    if (!im)
        return;
    im->m_manager->remove(im->m_seat, im);
    delete im;
}

void MarathonInputMethodV2::sendActivate() {
    if (m_inert || !m_resource)
        return;
    m_active = true;
    zwp_input_method_v2_send_activate(m_resource);
}

void MarathonInputMethodV2::sendDeactivate() {
    if (m_inert || !m_resource)
        return;
    m_active = false;
    zwp_input_method_v2_send_deactivate(m_resource);
}

bool MarathonInputMethodV2::sendSurroundingText(bool force) {
    if (m_inert || !m_resource)
        return false;
    QObject *focus = QGuiApplication::focusObject();
    if (!focus)
        return false;
    QInputMethodQueryEvent query(Qt::ImSurroundingText | Qt::ImCursorPosition |
                                 Qt::ImAnchorPosition);
    QGuiApplication::sendEvent(focus, &query);
    const QString text   = query.value(Qt::ImSurroundingText).toString();
    const int     cursor = query.value(Qt::ImCursorPosition).toInt();
    const int     anchor = query.value(Qt::ImAnchorPosition).toInt();
    if (!force && m_stateSent && text == m_lastSurrounding && cursor == m_lastCursor &&
        anchor == m_lastAnchor)
        return false;
    m_lastSurrounding = text;
    m_lastCursor      = cursor;
    m_lastAnchor      = anchor;
    zwp_input_method_v2_send_surrounding_text(m_resource, text.toUtf8().constData(), cursor,
                                              anchor);
    return true;
}

bool MarathonInputMethodV2::sendContentType(bool force) {
    if (m_inert || !m_resource)
        return false;
    QObject *focus = QGuiApplication::focusObject();
    if (!focus)
        return false;
    QInputMethodQueryEvent query(Qt::ImHints);
    QGuiApplication::sendEvent(focus, &query);
    const auto hints = static_cast<Qt::InputMethodHints>(query.value(Qt::ImHints).toInt());
    uint32_t   purpose = 0;
    uint32_t   hint    = 0;
    contentTypeFromHints(hints, &purpose, &hint);
    if (!force && m_stateSent && int(hint) == m_lastHint && int(purpose) == m_lastPurpose)
        return false;
    m_lastHint    = int(hint);
    m_lastPurpose = int(purpose);
    zwp_input_method_v2_send_content_type(m_resource, hint, purpose);
    return true;
}

void MarathonInputMethodV2::sendDone() {
    if (m_inert || !m_resource)
        return;
    zwp_input_method_v2_send_done(m_resource);
    ++m_doneSerial;
}

void MarathonInputMethodV2::commitString(wl_resource *resource, const char *text) {
    imOf(resource)->m_pendingCommit = QString::fromUtf8(text);
}

void MarathonInputMethodV2::setPreeditString(wl_resource *resource, const char *text,
                                             int32_t cursorBegin, int32_t cursorEnd) {
    auto *im                       = imOf(resource);
    im->m_pendingPreedit           = QString::fromUtf8(text);
    im->m_pendingPreeditCursor     = cursorBegin;
    im->m_pendingPreeditAnchor     = cursorEnd;
}

void MarathonInputMethodV2::deleteSurroundingText(wl_resource *resource, uint32_t beforeLength,
                                                  uint32_t afterLength) {
    auto *im                  = imOf(resource);
    im->m_pendingDeleteBefore = beforeLength;
    im->m_pendingDeleteAfter  = afterLength;
}

void MarathonInputMethodV2::commit(wl_resource *resource, uint32_t serial) {
    auto *im = imOf(resource);
    Q_UNUSED(serial); // v1: apply regardless of the done-count match
    im->applyPending();
}

void MarathonInputMethodV2::applyPending() {
    const QString  commit  = m_pendingCommit;
    const QString  preedit = m_pendingPreedit;
    const int32_t  preCursor = m_pendingPreeditCursor;
    const uint32_t before  = m_pendingDeleteBefore;
    const uint32_t after   = m_pendingDeleteAfter;

    m_pendingCommit.clear();
    m_pendingPreedit.clear();
    m_pendingPreeditCursor = m_pendingPreeditAnchor = 0;
    m_pendingDeleteBefore  = m_pendingDeleteAfter   = 0;

    const bool hasCommit  = !commit.isEmpty() || before || after;
    const bool hasPreedit = !preedit.isEmpty();
    if (!hasCommit && !hasPreedit)
        return;

    QObject *focus = QGuiApplication::focusObject();
    if (!focus)
        return;

    QList<QInputMethodEvent::Attribute> attrs;
    int preeditCursor = -1;
    if (hasPreedit) {
        // cursor_begin is a byte offset into the UTF-8 preedit; QInputMethodEvent
        // wants a QString index. -1 hides the cursor (placed at the end here).
        const QByteArray utf8 = preedit.toUtf8();
        preeditCursor = preCursor < 0 || preCursor > utf8.size()
            ? int(preedit.size())
            : int(QString::fromUtf8(utf8.constData(), preCursor).size());
        attrs.append(QInputMethodEvent::Attribute(QInputMethodEvent::Cursor, preeditCursor, 1,
                                                  QVariant()));
        // fcitx5's done handler re-sends the same preedit (updatePreedit with
        // forceUpdate): drop it, or its QInputMethodEvent comes back as
        // updateInputMethod -> done -> ... forever.
        if (!hasCommit && preedit == m_lastPreedit && preeditCursor == m_lastPreeditCursor)
            return;
    }
    m_lastPreedit       = preedit;
    m_lastPreeditCursor = hasPreedit ? preeditCursor : -1;
    QInputMethodEvent event(preedit, attrs);
    if (hasCommit) {
        // delete_surrounding_text(before, after) -> replaceFrom=-before,
        // replaceLength=before+after (Qt measures the replacement from the
        // cursor; negative replaceFrom is "before the cursor").
        event.setCommitString(commit, -int(before), int(before + after));
    }
    // Delivering the event makes Qt's text-input-v2 emit updateInputMethod
    // synchronously; that is the echo of this very event, not a client edit.
    m_manager->m_applying = true;
    QGuiApplication::sendEvent(focus, &event);
    m_manager->m_applying = false;
}

void MarathonInputMethodV2::getInputPopupSurface(wl_client *client, wl_resource *resource,
                                                 uint32_t id, wl_resource *surfaceResource) {
    auto *im = imOf(resource);
    im->releasePopup();
    QWaylandSurface *surface = QWaylandSurface::fromResource(surfaceResource);
    if (!surface) {
        wl_resource_post_error(resource, WL_DISPLAY_ERROR_INVALID_OBJECT, "invalid surface");
        return;
    }
    // The candidate window's surface: give it a role so nothing treats it as
    // an ordinary toplevel-less surface, and hand it to the shell to render on
    // top (fcitx5's classicui draws the candidate list into it).
    static QWaylandSurfaceRole popupRole("zwp_input_popup_surface_v2");
    if (!surface->setRole(&popupRole, resource, WL_DISPLAY_ERROR_INVALID_OBJECT))
        return;
    wl_resource *popup = wl_resource_create(client, &zwp_input_popup_surface_v2_interface,
                                            wl_resource_get_version(resource), id);
    if (!popup) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(popup, &s_popupImpl, im, &popupResourceDestroyed);
    im->setPopupResource(popup);
    im->setPopupSurface(surface);
    // Placement is the compositor's job (the protocol has no position): the
    // shell floats the item above the keyboard/near the bottom edge.
}

void MarathonInputMethodV2::setPopupResource(wl_resource *r) {
    m_popup = r;
    if (!r)
        setPopupSurface(nullptr);
}

void MarathonInputMethodV2::setPopupSurface(QWaylandSurface *surface) {
    if (m_popupSurface == surface)
        return;
    if (m_popupSurface)
        disconnect(m_popupSurface, nullptr, this, nullptr);
    m_popupSurface = surface;
    if (surface)
        connect(surface, &QObject::destroyed, this, [this]() { setPopupSurface(nullptr); });
    emit m_manager->popupSurfaceChanged();
}

void MarathonInputMethodV2::grabKeyboard(wl_client *client, wl_resource *resource, uint32_t id) {
    auto *im = imOf(resource);
    im->releaseGrab();
    wl_resource *grab = wl_resource_create(client, &zwp_input_method_keyboard_grab_v2_interface,
                                           wl_resource_get_version(resource), id);
    if (!grab) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(grab, &s_grabImpl, im, &grabResourceDestroyed);
    im->setGrabResource(grab);

    QWaylandKeyboard *keyboard = im->m_seat->keyboard();
    if (keyboard) {
        im->sendKeymapToGrab();
        zwp_input_method_keyboard_grab_v2_send_repeat_info(grab, keyboard->repeatRate(),
                                                           keyboard->repeatDelay());
    }
    im->sendModifiers();
}

// Qt's QWaylandKeyboardPrivate keeps keymap_fd/keymap_size in its private:
// section and the public API has no accessor (verified against Qt 6.12.1
// sources). Serve the grab client our own compiled US keymap instead: the
// shell's seat is default-constructed, so Qt itself serves the same layout,
// and keyremap only remaps Qt keys, not the keymap.
void MarathonInputMethodV2::sendKeymapToGrab() {
    if (!m_grab)
        return;
    int fd = memfd_create("mshell-keymap", MFD_CLOEXEC);
    if (fd < 0) {
        qWarning() << "[InputMethodV2] memfd_create failed:" << strerror(errno);
        return;
    }
    if (write(fd, s_usKeymap, s_usKeymapSize) != (ssize_t)s_usKeymapSize) {
        qWarning() << "[InputMethodV2] keymap write failed:" << strerror(errno);
        close(fd);
        return;
    }
    off_t size = lseek(fd, 0, SEEK_END);
    lseek(fd, 0, SEEK_SET);
    zwp_input_method_keyboard_grab_v2_send_keymap(m_grab, WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1, fd,
                                                  (uint32_t)size);
    // The protocol hands the fd to the client on send; our copy is done.
    close(fd);
}

void MarathonInputMethodV2::releaseGrab() {
    if (m_grab) {
        wl_resource_destroy(m_grab);
        m_grab = nullptr;
    }
}

void MarathonInputMethodV2::releasePopup() {
    if (m_popup) {
        wl_resource_destroy(m_popup);
        m_popup = nullptr;
    }
}

bool MarathonInputMethodV2::forwardKeyEvent(QKeyEvent *event) {
    if (!m_grab)
        return false;
    QWaylandCompositor *compositor = m_manager->compositor();
    const uint32_t     serial      = compositor ? compositor->nextSerial() : 0;
    const uint32_t     time        = compositor ? compositor->currentTimeMsecs() : 0;

    // nativeScanCode is xkbcommon (evdev + 8); wl_keyboard.key is evdev.
    uint32_t code = event->nativeScanCode();
    if (code >= 8)
        code -= 8;
    const uint32_t state = event->type() == QEvent::KeyPress ? WL_KEYBOARD_KEY_STATE_PRESSED
                                                             : WL_KEYBOARD_KEY_STATE_RELEASED;
    zwp_input_method_keyboard_grab_v2_send_key(m_grab, serial, time, code, state);

    // Keep the seat's xkb modifier state fresh while the grab swallows keys
    // (updateModifierState normally runs in sendFullKeyEvent, which the grab
    // bypasses), then tell the IME. updateModifierState takes the xkbcommon
    // scan code (evdev + 8), i.e. the original nativeScanCode.
    if (isModifierScanCode(code)) {
        if (QWaylandKeyboard *keyboard = m_seat->keyboard())
            QWaylandKeyboardPrivate::get(keyboard)->updateModifierState(event->nativeScanCode(),
                                                                        state);
        sendModifiers();
    }
    return true;
}

void MarathonInputMethodV2::sendModifiers() {
    if (!m_grab)
        return;
    QWaylandCompositor *compositor = m_manager->compositor();
    const uint32_t     serial      = compositor ? compositor->nextSerial() : 0;
    uint32_t           depressed   = 0;
    uint32_t           latched     = 0;
    uint32_t           locked      = 0;
    uint32_t           group       = 0;
    if (QWaylandKeyboard *keyboard = m_seat->keyboard()) {
        auto *kb = QWaylandKeyboardPrivate::get(keyboard);
        depressed = kb->modsDepressed;
        latched   = kb->modsLatched;
        locked    = kb->modsLocked;
        group     = kb->group;
    }
    zwp_input_method_keyboard_grab_v2_send_modifiers(m_grab, serial, depressed, latched, locked,
                                                     group);
}