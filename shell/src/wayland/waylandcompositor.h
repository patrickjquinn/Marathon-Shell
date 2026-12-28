#ifndef WAYLANDCOMPOSITOR_H
#define WAYLANDCOMPOSITOR_H

#include <cstdint>
#include <QObject>
#include <QWaylandCompositor>
#include <QWaylandSurface>
#include <QWaylandQuickSurface>
#include <QWaylandXdgShell>
#include <QWaylandWlShell>
#include <QWaylandQuickOutput>
#include <QWaylandViewporter>
#include <QWaylandTextInputManager>
#include <QWaylandTextInputManagerV3>
#include <QWaylandIdleInhibitManagerV1>
#include <QWaylandClient>
#include <QWaylandSeat>
#include <QQuickWindow>
#include <QMap>
#include <QProcess>
#include <QPointer>
#include <QAtomicInt>
#include <QElapsedTimer>
#include <QSet>
#include <QTimer>
#include <QVector>

#include <functional>
#include <optional>

#include "src/wayland/keyremap.h"
#include "src/wayland/processcommand.h"
#include "src/wayland/symcontrol.h"

class KeyboardModifiers;
class QKeyEvent;
class QScreen;
class SecurityContextManagerV1;
class FifoManagerV1;
class CommitTimingManagerV1;
class LinuxDmabufManagerV1;
class WlDrmManager;
class NativeClientScale;
class XdgActivationV1;
class MarathonSurfaceManagerV1;
class MarathonInputMethodManagerV2;
class MarathonVirtualKeyboardManagerV1;
class SharedClipboard;
class QMimeData;
class QWaylandPresentationTime;
struct wl_client;

class Apps;

class WaylandCompositor : public QWaylandCompositor {
    Q_OBJECT
    Q_PROPERTY(QQmlListProperty<QObject> surfaces READ surfaces NOTIFY surfacesChanged)
    Q_PROPERTY(QWaylandQuickOutput *output READ output CONSTANT)
    // MARATHON_DISCARD_FRONT: let the foreground surface item release the
    // client's buffer as soon as it has composited it, instead of holding it
    // until the client's next commit. Shortens the double-buffer dependency
    // chain that starves a scrolling client on etnaviv's implicit fencing.
    Q_PROPERTY(bool discardFrontBuffer READ discardFrontBuffer CONSTANT)
    // Size of the app window area (output minus status/nav chrome). Configures
    // use it so a client's first frame is already at its final size.
    Q_PROPERTY(QSize appViewportSize READ appViewportSize WRITE setAppViewportSize NOTIFY
                   appViewportSizeChanged)
    // Size Keel covers are configured to: the switcher card's cover area.
    Q_PROPERTY(QSize coverSize READ coverSize WRITE setCoverSize NOTIFY coverSizeChanged)
    // Scale native (non-Marathon) clients draw at; see nativeclientscale.h.
    Q_PROPERTY(qreal nativeScale READ nativeScale NOTIFY nativeScaleChanged)
    // marathon_surface_v1 state by surface id (as a string key).
    Q_PROPERTY(QVariantMap marathonSurfaces READ marathonSurfaces NOTIFY marathonSurfacesChanged)
    // Speed keys anywhere: the letters with an app, and whether what they are
    // pressed with is down ("assist", the convenience key the shell reads
    // from /dev/input), or Super when speedKeyModifier is "super".
    Q_PROPERTY(QString speedKeyLetters MEMBER m_speedKeyLetters NOTIFY speedKeysChanged)
    Q_PROPERTY(QString speedKeyModifier MEMBER m_speedKeyModifier NOTIFY speedKeysChanged)
    Q_PROPERTY(bool speedModifierHeld MEMBER m_speedModifierHeld NOTIFY speedKeysChanged)
    // Settings > Keyboard > Key remapping (keyremap.h), off while locked.
    Q_PROPERTY(QVariantMap keyRemaps READ keyRemaps WRITE setKeyRemaps NOTIFY keyRemapsChanged)
    Q_PROPERTY(bool keyRemapsActive MEMBER m_keyRemapsActive)
    // The next key pressed is keyCaptured's, not the app's or a mapping's.
    Q_PROPERTY(bool keyCapture MEMBER m_keyCapture)
    // Whether the last press of the mic key (KEY_VOICECOMMAND) typed a
    // character, as with the MP01's Alt, rather than being the assistant key.
    Q_PROPERTY(bool voiceKeyTyped READ voiceKeyTyped NOTIFY voiceKeyTypedChanged)
    // The external IME's candidate window surface (zwp_input_popup_surface_v2),
    // or null while it is not showing.
    Q_PROPERTY(QWaylandSurface *imePopupSurface READ imePopupSurface NOTIFY imePopupSurfaceChanged)
    // An external IME (fcitx5 + WowType) is activated for the focused field.
    Q_PROPERTY(bool imeActive READ imeActive NOTIFY imeActiveChanged)

  public:
    // CLOCK_MONOTONIC, and the CRTC's last vblank on it (-1: none known).
    static qint64 monotonicUs();
    qint64        lastVblankUs();
    // When this interval's frame latches: the last vblank, plus the phase
    // when frames wait for it (-1: none known).
    qint64 frameLatchUs();
    // The output's refresh rate, Hz: the scanned-out KMS mode's exact rate
    // (or MARATHON_OUTPUT_HZ behind a made-up mode) once the first frame has
    // set the mode, Qt's whole-Hz figure before.
    qreal outputRefreshHz() const {
        return m_refreshHz;
    }

    explicit WaylandCompositor(QQuickWindow *window);
    // The screen's connector's "panel orientation", as degrees the scene
    // turns clockwise; 0 without a DRM connector.
    static int  panelRotation(QScreen *screen);
    QVariantMap keyRemaps() const {
        return m_keyRemapMap;
    }
    void setKeyRemaps(const QVariantMap &map) {
        if (m_keyRemapMap == map)
            return;
        m_keyRemapMap = map;
        m_keyRemaps   = KeyRemap::table(map);
        emit keyRemapsChanged();
    }
    ~WaylandCompositor() override;

    void setApps(Apps *apps) {
        m_apps = apps;
    }
    void setKeyboardModifiers(KeyboardModifiers *modifiers) {
        m_keyboardModifiers = modifiers;
    }

    // A client created a text-input object (see watchTextInputBinds()).
    void                      handleTextInputBound(wl_client *client);

    QQmlListProperty<QObject> surfaces();
    QWaylandQuickOutput      *output() const {
        return m_output;
    }
    QSize appViewportSize() const {
        return m_appViewportSize;
    }
    void  setAppViewportSize(const QSize &size);
    QSize coverSize() const {
        return m_coverSize;
    }
    void             setCoverSize(const QSize &size);
    qreal            nativeScale() const;
    QVariantMap      marathonSurfaces() const;
    void             setNativeScale(qreal scale, qreal containerScale);

    Q_INVOKABLE void launchApp(const QString &command, const QVariantMap &env = {});
    // A marathon-app-runner as its argv; command only names it in logs and appLaunched.
    void launchRunner(const QString &command, const QString &program, const QStringList &arguments,
                      const QVariantMap &env);
    Q_INVOKABLE void closeWindow(int surfaceId);
    Q_INVOKABLE void activateSurface(int surfaceId);
    // Takes the keyboard from the app windows, so keys reach the shell and the
    // apps are deactivated (a camera stops) while none is in front.
    void             releaseKeyboard();
    Q_INVOKABLE void nudgeSurface(int surfaceId);
    // A new size for the toplevel, its states kept; nothing is sent if unchanged.
    Q_INVOKABLE void resizeToplevel(QWaylandXdgToplevel *toplevel, const QSize &size);
    // The client has acked every configure its toplevel was sent.
    Q_INVOKABLE bool configureSettled(int surfaceId) const;
    // The user touched or typed in the last ms milliseconds.
    bool recentUserInput(int ms) const;
    // The scale the item draws a client's surface at: 1 for the shell's own.
    Q_INVOKABLE qreal clientScale(QWaylandSurface *surface) const;
    // A client the shell started to run a Marathon (Silica) app.
    Q_INVOKABLE bool isFirstParty(QWaylandSurface *surface) const;
    // An app that lays out for a desktop is sized to the panel in its own
    // pixels and scaled to fit.
    Q_INVOKABLE bool laysOutForDesktop(QWaylandSurface *surface) const;
    // The shell took a gesture from item mid-touch: its client gets wl_touch.cancel.
    Q_INVOKABLE void     cancelTouch(QQuickItem *item);
    Q_INVOKABLE QObject *getSurfaceById(int surfaceId);
    // The window's xdg surface, as a task's card and app window show it.
    Q_INVOKABLE QObject *shellSurfaceById(int surfaceId);
    // The app's mapped top-level windows, by surface id.
    QList<int> toplevelsOf(const QString &appId) const;
    // With keepPicture, e-paper scans the picture it holds for a while
    // before the scene draws over it.
    Q_INVOKABLE void setCompositorActive(bool active, bool keepPicture = false);
    // The app with keyboard focus has text input enabled (it takes text).
    Q_INVOKABLE bool focusedTextInputEnabled() const;
    // An external IME (fcitx5 + WowType) holds this seat's keyboard grab: the
    // key event is forwarded to it and consumed. True when consumed.
    bool forwardImeKeyEvent(QKeyEvent *event);
    // A key from the IME's virtual keyboard (zwp_virtual_keyboard_v1) that the
    // IME passed through: goes to the focused wayland client, or as a QKeyEvent
    // to the shell's own focused field. code is the xkb scan code (evdev + 8).
    void                      deliverImeVirtualKey(uint32_t code, bool pressed);
    QWaylandSurface          *imePopupSurface() const;
    bool                      imeActive() const;
    // What the trackpad's swipes are for: the shell's own screen, an
    // Android window, or another app's.
    enum TrackpadFocus : std::uint8_t {
        TrackpadShell,
        TrackpadAndroid,
        TrackpadApp
    };
    Q_ENUM(TrackpadFocus)
    Q_INVOKABLE int  trackpadFocus() const;
    Q_INVOKABLE void setOutputOrientation(const QString &orientation);
    Q_INVOKABLE void injectKey(int key, int modifiers, bool pressed);
    bool             voiceKeyTyped() const {
        return m_voiceKeyTyped;
    }
    // System back for a native app's window: dismisses its popup, closes its
    // dialog or sends its toolkit's back key, then emits nativeBackUnhandled
    // if the app showed no change (docs/NATIVE_APP_LIFECYCLE.md).
    Q_INVOKABLE void sendNativeBack(int surfaceId, bool keelHosted);
    Q_INVOKABLE void sendNativeForward(int surfaceId, bool keelHosted);
    Q_INVOKABLE void sendNativeScrollToTop(int surfaceId);
    // The menu key to a native app's window (Android's options menu); emits
    // nativeMenuUnhandled if the app showed no change.
    Q_INVOKABLE void sendNativeMenu(int surfaceId);
    // The pill's back drag over a marathon_surface_v1 window, at a point in
    // scene coordinates; endBackGesture cancels it unless back went out.
    Q_INVOKABLE void sendBackProgress(int surfaceId, qreal progress, const QPointF &scenePosition);
    Q_INVOKABLE void endBackGesture(int surfaceId);
    // The app (or "pid N") of a shown surface inhibiting idle, else empty.
    Q_INVOKABLE QString idleInhibitor() const;
    // A marathon_surface_v1 secure window is on screen.
    Q_INVOKABLE bool showsSecureContent() const;
    // Apps whose every window is secure (Navigation1.SetAppWindowSecure).
    void setSecureApps(const QStringList &appIds);

    // A sandbox the shell starts connects on a socket of its own, whose
    // clients carry the app's security context. Returns the path, or empty.
    Q_INVOKABLE QString openSandboxSocket(const QString &appId, const QString &instanceId);
    Q_INVOKABLE void    closeSandboxSocket(const QString &instanceId);
    Q_INVOKABLE void    assignSandboxApp(const QString &instanceId, const QString &appId);
    // The app id the client's sandbox engine gave it, or empty.
    QString sandboxAppId(wl_client *client) const;

    // Emits xdg_toplevel.configure with state_suspended (9) added to or
    // removed from the toplevel's state list. The xdg-shell v6 suspend
    // state lets cooperating clients (Qt, Chromium) pause their render
    // loop voluntarily — paired with the AppLifecycleManager BgIdle/
    // Frozen transitions for graceful suspend before cgroup.freeze.
    Q_INVOKABLE void sendSuspendedState(const QString &appId, bool suspended);

    bool             discardFrontBuffer() const {
        return m_discardFrontBuffer;
    }

  signals:
    void appViewportSizeChanged();
    void coverSizeChanged();
    void nativeScaleChanged();
    void marathonSurfacesChanged();
    void surfacesChanged();
    void surfaceCreated(QWaylandSurface *surface, int surfaceId, QWaylandXdgSurface *xdgSurface);
    // A Keel app's dialog window (KeelDialog), not one of its tasks.
    void dialogCreated(QWaylandSurface *surface, int surfaceId, QWaylandXdgSurface *xdgSurface);
    void surfaceDestroyed(QWaylandSurface *surface, int surfaceId);
    void appLaunched(const QString &command, int pid);
    void appClosed(int pid);
    void appStartFailed(const QString &command);
    void systemBackTriggered();
    void nativeBackUnhandled(int surfaceId);
    void nativeMenuUnhandled(int surfaceId);
    void systemHomeTriggered();
    // The BlackBerry key, pressed and let go.
    void systemMenuTriggered();
    void systemCallTriggered();
    void systemEndTriggered();
    void systemSwitcherTriggered();
    // A Super shortcut: search, switcher, lock, quicksettings, close, keyboard,
    // or Sym+Shift+V's clipboard.
    void systemShortcut(const QString &name);
    // A letter pressed with the speed key modifier: its app, if it has one.
    void speedKeyRequested(const QString &letter);
    void speedKeysChanged();
    void keyRemapsChanged();
    void voiceKeyTypedChanged();
    // A key mapped to an app or shell action: its "app:" or "action:" target.
    void keyRemapTriggered(const QString &target);
    void keyCaptured(int code);
    void systemHangupTriggered();
    void systemScreenshotTriggered();
    void userActivity();
    void keyPressed();
    void nativeTextInputPanelRequested(bool show);
    void textInputHintsChanged();
    void imePopupSurfaceChanged();
    void imeActiveChanged();
    // An honoured xdg-activation request for a mapped toplevel. launchPid is
    // the process the shell launched with the token, or -1.
    void surfaceActivated(QWaylandSurface *surface, int surfaceId, QWaylandXdgSurface *xdgSurface,
                          qint64 launchPid);

  protected:
    bool           eventFilter(QObject *watched, QEvent *event) override;
    void           retainedSelectionReceived(QMimeData *data) override;
    QWaylandTouch *createTouchDevice(QWaylandSeat *seat) override;

  public:
    // The surface of a Keel app's cover window, or null.
    Q_INVOKABLE QWaylandSurface *coverSurface(const QString &appId) const;

  signals:
    void coverChanged(const QString &appId);

  private:
    void launchProcess(const QString &command, const QVariantMap &extraEnv,
                       const std::optional<marathon::ProcessCommand> &runner);
    // The client surface with keyboard focus, if one is on screen.
    QWaylandSurface *focusedClientSurface() const;
    // The shell's own QML text field (not a wayland surface item) took or lost
    // input-method focus: activate the external IME's slot for it.
    void updateShellTextInput();
    QString          focusedToolkit() const;
    // unhandled replaces nativeBackUnhandled when the key was not back.
    void watchNativeBack(QWaylandSurface *surface, int surfaceId,
                         const std::function<void()> &fallback  = {},
                         const std::function<void()> &unhandled = {});
    // sent runs once the key has gone out, which can be after the call returns.
    void sendKeyTo(QWaylandSurface *surface, int key, Qt::KeyboardModifiers modifiers,
                   const std::function<void()> &sent = {});
    void mapToplevel(QWaylandXdgToplevel *toplevel, QWaylandXdgSurface *xdgSurface);
    void configureToplevelState(QWaylandXdgToplevel *toplevel, bool maximized, bool fullscreen);
    void adoptCover(QWaylandXdgToplevel *toplevel, QWaylandXdgSurface *xdgSurface);
    void configureCover(QWaylandXdgToplevel *toplevel) const;
    void mapDialog(QWaylandXdgToplevel *toplevel, QWaylandXdgSurface *xdgSurface);
    void handleActivation(QWaylandSurface *surface, QObject *launch);

  private slots:
    void handleSurfaceCreated(QWaylandSurface *surface);
    void handleXdgToplevelCreated(QWaylandXdgToplevel *toplevel, QWaylandXdgSurface *xdgSurface);
    void handleXdgPopupCreated(QWaylandXdgPopup *popup, QWaylandXdgSurface *xdgSurface);
    void handleWlShellSurfaceCreated(QWaylandWlShellSurface *wlShellSurface);
    void handleSurfaceDestroyed();
    void handleProcessFinished(int exitCode, QProcess::ExitStatus exitStatus);
    void handleProcessError(QProcess::ProcessError error);
    void connectTextInputs();
    void handleTextInputSurfaceEnabled(QWaylandSurface *surface);
    void handleTextInputSurfaceDisabled(QWaylandSurface *surface);
    void handleTextInputUpdate(Qt::InputMethodQueries queries);

  private:
    static bool filterGlobal(const wl_client *client, const struct wl_global *global, void *data);
    void        watchTextInputBinds();
    void        setCompositorRealtimePriority();
    void        calculateAndSetPhysicalSize();
    // Turns the window's content item by the panel's and the user's rotation.
    void applySceneRotation();
    // The window's size, turned with the scene when the panel is mounted turned.
    QSize                     sceneSize() const;
    int                       m_baseRotation  = 0;
    int                       m_userRotation  = 0;
    QWaylandOutput::Transform m_userTransform = QWaylandOutput::TransformNormal;
    // DPMS-off/on the primary output (opt-in via MARATHON_DOZE_DPMS).
    // Called from setCompositorActive with render already paused/resumed.
    // Drives the CRTC's ACTIVE property directly via a libdrm atomic
    // commit (the wlroots#1889-clean path for the mxsfb DSI panel).
    void setDisplayPowerState(bool on);
    bool initAtomicDisplay();
    // Puts a black framebuffer on the CRTC's plane: a woken CRTC scans out
    // its plane before the shell draws, so it must not hold the last app.
    void showBlackFrame();
    // setCompositorActive(false) once the frame on screen is the one the
    // phone should wake to.
    void suspendCompositor();
    // Bumped by every setCompositorActive: a stale deferred suspend sees a
    // newer value and does nothing.
    quint64 m_activeSeq = 0;
    // Powered on, the scene not yet shown over the kept picture.
    bool m_keepingPicture = false;

    // Cached DRM handles for the ACTIVE-property display-off path.
    int                                     m_driFd               = -1;
    uint32_t                                m_crtcId              = 0;
    uint32_t                                m_crtcActivePropId    = 0;
    bool                                    m_atomicDisplayReady  = false;
    bool                                    m_atomicDisplayFailed = false;
    uint32_t                                m_blackFb             = 0;

    QWaylandXdgShell                       *m_xdgShell           = nullptr;
    QWaylandWlShell                        *m_wlShell            = nullptr;
    QWaylandViewporter                     *m_viewporter         = nullptr;
    QWaylandTextInputManager               *m_textInputManager   = nullptr;
    QWaylandTextInputManagerV3             *m_textInputManagerV3 = nullptr;
    QSet<QWaylandSurface *>                 m_textInputSurfaces;
    SecurityContextManagerV1               *m_securityContextManager = nullptr;
    FifoManagerV1                          *m_fifoManager            = nullptr;
    CommitTimingManagerV1                  *m_commitTimingManager    = nullptr;
    LinuxDmabufManagerV1                   *m_linuxDmabufManager     = nullptr;
    WlDrmManager                           *m_wlDrmManager           = nullptr;
    SharedClipboard                        *m_sharedClipboard        = nullptr;
    NativeClientScale                      *m_nativeClientScale      = nullptr;
    XdgActivationV1                        *m_xdgActivation          = nullptr;
    MarathonSurfaceManagerV1               *m_marathonSurfaceManager = nullptr;
    MarathonInputMethodManagerV2           *m_inputMethodManager     = nullptr;
    MarathonVirtualKeyboardManagerV1       *m_virtualKeyboardManager  = nullptr;
    QWaylandIdleInhibitManagerV1           *m_idleInhibitManager     = nullptr;
    QWaylandPresentationTime               *m_presentationTime       = nullptr;
    QWaylandQuickOutput                    *m_output                 = nullptr;
    QQuickWindow                           *m_window                 = nullptr;

    QList<QObject *>                        m_surfaces;
    QMap<int, QPointer<QWaylandSurface>>    m_surfaceMap;
    QMap<int, QPointer<QWaylandXdgSurface>> m_xdgSurfaceMap;
    QPointer<QWaylandSurface>               m_activeFocus;
    bool                                    m_xdgShellV2 = false;
    bool                                    m_outputV4   = false;
    QMap<QProcess *, QString>               m_processes;
    QMap<qint64, int>                       m_pidToSurfaceId;
    QMap<int, qint64>                       m_surfaceIdToPid;

    int                                     m_nextSurfaceId;

    // Present-pipeline (MARATHON_PRESENT_PIPELINE, default on): removes the
    // ~4-vblank app<->compositor round-trip that throttles client scroll to
    // ~15fps on this in-process compositor (client swap blocks ~67ms, both
    // sides idle). Sends wl_surface.frame at frame START (beforeSynchronizing)
    // so the client renders concurrently. MARATHON_PRESENT_FREERUN (default
    // on) also
    // free-runs the compositor at vsync while a client is actively committing
    // so its buffer lands next vblank.
    bool                                 m_presentPipeline = false;
    bool                                 m_presentFreeRun  = false;
    QSize                                m_appViewportSize;
    QSize                                m_coverSize;
    QList<QPointer<QWaylandXdgToplevel>> m_coverToplevels;
    struct TrackedPopup {
        QPointer<QWaylandXdgPopup> popup;
        QPointer<QWaylandSurface>  surface;
        // The client asked for xdg_popup.grab: a press outside dismisses it.
        bool grabbed = false;
    };
    QList<TrackedPopup>          m_popups;
    struct wl_protocol_logger   *m_popupGrabLogger = nullptr;
    void                         notePopupGrab(struct wl_resource *popupResource);
    QSize                        appConfigureSize(QWaylandSurface *surface) const;
    qreal                        configureScale(QWaylandSurface *surface) const;
    bool                         laysOutForDesktop(const QString &appId) const;
    mutable QHash<QString, bool> m_laysOutForDesktop;
    QSize                        fullOutputConfigureSize(QWaylandSurface *surface) const;
    // Frames of vsync free-run remaining before the compositor idles back to
    // 0fps. Refreshed on every client commit (QWaylandSurface::redraw),
    // decremented each frameSwapped. Touched from render + GUI threads.
    QAtomicInt m_activeFrameCredits{0};

    // Frame callbacks in the present pipeline: shown surfaces every frame,
    // hidden ones (MARATHON_HIDDEN_THROTTLE, default on) once shown again.
    void sendPacedFrameCallbacks();
    // Frames latch MARATHON_FRAME_PHASE_MS (0 by default) after the previous
    // vblank. Positive values retain the experimental late-latch path.
    int  m_framePhaseMs = 0;
    bool m_passUpdate   = false;
    // Since when a synced frame has been rendering or waiting for its flip,
    // CLOCK_MONOTONIC us (-1: none); updates asked for meanwhile are held.
    QAtomicInteger<qint64> m_frameBusySince{-1};
    bool                   m_holdUpdates = false;
    bool                   m_updateHeld  = false;
    QTimer                 m_heldUpdateTimer;
    void                   releaseHeldUpdate();
    QTimer                 m_gateTimer;
    QTimer                 m_callbackTimer;
    qint64                 nextVblankUs();
    void                   resolveOutputRefresh();
    void                   advertiseRefresh();
    qreal                  m_refreshHz      = 0;
    qint64                 m_softPeriodUs   = 0; // Without a vblank, frames start this apart.
    qint64                 m_softFrameUs    = 0;
    bool                   m_hiddenThrottle = true;
    QElapsedTimer          m_lastUserInput;
    QElapsedTimer          m_activityEmitted;
    bool                   m_superShortcut = false;
    QString                m_speedKeyLetters;
    QString                m_speedKeyModifier  = QStringLiteral("super");
    bool                   m_speedModifierHeld = false;
    // The letter a speed key took the press of: its release is taken too.
    char                             m_speedLetterDown = 0;
    QVariantMap                      m_keyRemapMap;
    QHash<quint32, KeyRemap::Target> m_keyRemaps;
    // The mapping a key went down with, so its release follows it.
    QHash<quint32, KeyRemap::Target> m_remapDown;
    bool                             m_keyRemapsActive = false;
    bool                             m_keyCapture      = false;
    quint32                          m_capturedDown    = 0;
    bool                             m_remapping       = false;
    bool                             remapKey(QObject *watched, QKeyEvent *event);
    KeyboardModifiers               *m_keyboardModifiers = nullptr;
    SymControl                       m_symControl;
    // The menu (BlackBerry) key: pressed, the app's menu; held, home.
    QTimer                  m_menuHoldTimer;
    bool                    m_menuDown      = false;
    bool                    m_voiceKeyTyped = false;
    bool                    m_menuHeld      = false;
    QElapsedTimer           m_keyboardFocusSince;
    QStringList             m_secureApps;
    QSet<QWaylandSurface *> m_enteredSurfaces;

    bool                    m_discardFrontBuffer = false;

    // MARATHON_PRESENT_STATS: low-volume (one line/sec) present meter --
    // compositor frames swapped and client buffer commits per second, so
    // scroll rate can be measured without the per-frame QSG_RENDER_TIMING
    // flood that backpressures the log pipe and stalls the GUI thread.
    QAtomicInt                                m_frameSwapCount{0};
    QAtomicInt                                m_clientCommitCount{0};
    quint64                                   m_presentSequence = 0;
    Apps                                     *m_apps            = nullptr;
    QHash<QString, QPointer<QWaylandSurface>> m_covers;
    struct DozeProperty {
        uint32_t object;
        uint32_t property;
        uint64_t value;
    };
    struct SimpleDozeState {
        QVector<DozeProperty> off;
        QVector<DozeProperty> restore;
        QVector<uint32_t>     framebuffers;
        uint32_t              modeBlob = 0;
    };
    SimpleDozeState m_simpleDoze;
    bool            m_simpleDozeDetached = false;
    bool            m_simpleDrmQualified = false;
    bool            setSimpleDrmPowerState(bool on);
    void            releaseSimpleDozeState(SimpleDozeState &state) const;
};

#endif
