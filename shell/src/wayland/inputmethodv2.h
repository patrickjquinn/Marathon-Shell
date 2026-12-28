#ifndef INPUTMETHODV2_H
#define INPUTMETHODV2_H

#include <QHash>
#include <QObject>
#include <QPointer>
#include <QString>
#include <wayland-server-core.h>

class QKeyEvent;
class QWaylandCompositor;
class QWaylandSeat;
class QWaylandSurface;
class MarathonInputMethodV2;

// zwp_input_method_manager_v2 / zwp_input_method_v2 (staging; the protocol
// fcitx5's waylandim frontend binds). Marathon-Shell is the compositor: native
// apps talk text-input-v3 to it, and an external IME client (fcitx5 + WowType)
// binds the manager to become the seat's input method. This is the wlroots-style
// routing:
//
//   app (text-input-v3)  --enable/surrounding/content-->  IME events
//   IME (input-method-v2) --commit/preedit/delete-->  QInputMethodEvent on the
//                                              focus object (the same path the
//                                              on-screen keyboard's
//                                              InputContext::sendCommit uses)
//   IME --grab_keyboard-->  the seat's hardware + on-screen keys are forwarded
//                          to the IME instead of the focused surface.
//
// One input method per seat (the protocol's single slot); a second binder gets
// an immediate `unavailable`.
class MarathonInputMethodManagerV2 : public QObject {
    Q_OBJECT

  public:
    explicit MarathonInputMethodManagerV2(QWaylandCompositor *compositor);
    ~MarathonInputMethodManagerV2() override;

    QWaylandCompositor *compositor() const {
        return m_compositor;
    }
    MarathonInputMethodV2 *inputMethod(QWaylandSeat *seat) const {
        return m_inputMethods.value(seat);
    }
    bool hasInputMethod(QWaylandSeat *seat) const {
        return m_inputMethods.contains(seat);
    }

    // Compositor -> IME, driven by the focused text-input's state. Called from
    // WaylandCompositor's text-input handlers.
    void textInputEnabled(QWaylandSeat *seat, QWaylandSurface *surface);
    void textInputDisabled(QWaylandSeat *seat, QWaylandSurface *surface);
    void textInputUpdated(QWaylandSeat *seat, Qt::InputMethodQueries queries);
    // The shell's own QML text fields are not wayland text-input clients: the
    // compositor reports their focus here, so the same IME slot follows them.
    void setShellTextInput(QWaylandSeat *seat, bool focused);
    // The IME is activated for the seat's current text-input target (a wayland
    // surface or the shell's own field): keys can be routed to it.
    bool hasActiveTextInput(QWaylandSeat *seat) const;

    // Key forwarding: when the seat's IME is active and holds a keyboard grab,
    // the event is sent to it and consumed. True when consumed.
    bool forwardKeyEvent(QWaylandSeat *seat, QKeyEvent *event);

    // The IME's candidate window surface (zwp_input_popup_surface_v2), or null.
    QWaylandSurface *popupSurface(QWaylandSeat *seat) const;

  Q_SIGNALS:
    void popupSurfaceChanged();

  public:
    // Request handlers, public for the C dispatch tables.
    static void bindManager(wl_client *client, void *data, uint32_t version, uint32_t id);
    static void getInputMethod(wl_client *client, wl_resource *manager, wl_resource *seatResource,
                               uint32_t id);

  private:
    friend class MarathonInputMethodV2;
    enum class Target { None, Shell, Surface };
    void remove(QWaylandSeat *seat, MarathonInputMethodV2 *im);

    QWaylandCompositor *m_compositor;
    wl_global          *m_global = nullptr;
    QHash<QWaylandSeat *, QPointer<MarathonInputMethodV2>> m_inputMethods;
    // What the IME was activated for; deactivate only follows the target it
    // was activated by (a wayland surface losing text-input after the shell's
    // field took focus must not drop the shell's activation).
    QHash<QWaylandSeat *, Target>                          m_targets;
    QHash<QWaylandSeat *, QPointer<QWaylandSurface>>       m_targetSurfaces;
    // True while applyPending() is delivering a QInputMethodEvent: a
    // synchronous updateInputMethod signal from Qt's text-input is the echo of
    // our own event and must not be answered with done (infinite loop).
    bool m_applying = false;
};

// The per-seat input method object. Raw wl_resource + C dispatch, the same
// shape as MarathonSurfaceV1.
class MarathonInputMethodV2 : public QObject {
    Q_OBJECT

  public:
    MarathonInputMethodV2(MarathonInputMethodManagerV2 *manager, wl_resource *resource,
                          QWaylandSeat *seat);
    ~MarathonInputMethodV2() override;

    QWaylandSeat *seat() const {
        return m_seat;
    }
    wl_resource *resource() const {
        return m_resource;
    }
    bool hasKeyboardGrab() const {
        return m_grab != nullptr;
    }
    // True once a text-input has activated it (for the candidate-window and
    // arbitration logic).
    bool active() const {
        return m_active;
    }
    void setGrabResource(wl_resource *r) {
        m_grab = r;
    }
    void setPopupResource(wl_resource *r);
    void setPopupSurface(QWaylandSurface *surface);
    QWaylandSurface *popupSurface() const {
        return m_popupSurface;
    }

    // Compositor -> IME events.
    void sendActivate();
    void sendDeactivate();
    // Pulls the focused text-input's surrounding text / cursor / anchor and
    // content type out of Qt's input-method state, then the caller sends done.
    // Return true only when the values changed since the last send: Qt's
    // text-input-v2 sendInputMethodEvent emits updateInputMethod, and echoing
    // done on that re-triggers fcitx5's done handler (updatePreedit) forever.
    bool sendSurroundingText(bool force = false);
    bool sendContentType(bool force = false);
    void resetSentState() {
        m_stateSent = false;
    }
    void sendDone();

    bool forwardKeyEvent(QKeyEvent *event);
    void sendModifiers();
    // Qt keeps its keymap fd/size private (qwaylandkeyboard_p.h private:
    // section); there is no public accessor. We hand the grab client our own
    // compiled US keymap instead — the seat is default-constructed (no custom
    // keymap, no XKB_DEFAULT), so semantics match what Qt itself serves.
    void sendKeymapToGrab();

    // Request handlers, public for the C dispatch tables.
    static void commitString(wl_resource *resource, const char *text);
    static void setPreeditString(wl_resource *resource, const char *text, int32_t cursorBegin,
                                 int32_t cursorEnd);
    static void deleteSurroundingText(wl_resource *resource, uint32_t beforeLength,
                                      uint32_t afterLength);
    static void commit(wl_resource *resource, uint32_t serial);
    static void getInputPopupSurface(wl_client *client, wl_resource *resource, uint32_t id,
                                     wl_resource *surface);
    static void grabKeyboard(wl_client *client, wl_resource *resource, uint32_t id);
    static void imDestroyed(wl_resource *resource);

  private:
    friend class MarathonInputMethodManagerV2;
    void applyPending();
    void releaseGrab();
    void releasePopup();

    MarathonInputMethodManagerV2 *m_manager;
    QWaylandSeat                 *m_seat;
    wl_resource                  *m_resource = nullptr;

    // Double-buffered IME state, applied on commit().
    QString  m_pendingCommit;
    QString  m_pendingPreedit;
    int32_t  m_pendingPreeditCursor = 0;
    int32_t  m_pendingPreeditAnchor = 0;
    uint32_t m_pendingDeleteBefore  = 0;
    uint32_t m_pendingDeleteAfter   = 0;

    uint32_t m_doneSerial = 0; // done events issued (the commit serial counter)
    bool     m_active     = false;
    // Last state sent to the IME, to suppress echo updates.
    bool    m_stateSent    = false;
    QString m_lastSurrounding;
    int     m_lastCursor   = 0;
    int     m_lastAnchor   = 0;
    int     m_lastHint     = 0;
    int     m_lastPurpose  = 0;
    // Last preedit applied to the focus object, to drop fcitx5's identical
    // re-sends after done (updatePreedit(forceUpdate=true)).
    QString m_lastPreedit;
    int     m_lastPreeditCursor = -1;
    // A second binder on an occupied seat: inert until destroyed (the protocol
    // issues `unavailable` as its only event).
    bool     m_inert = false;

    wl_resource *m_grab  = nullptr; // zwp_input_method_keyboard_grab_v2
    wl_resource *m_popup = nullptr; // zwp_input_popup_surface_v2
    QPointer<QWaylandSurface> m_popupSurface; // the popup's wl_surface (fcitx5's candidate window)
};

#endif // INPUTMETHODV2_H