// The shell's platform input context, built in as a static plugin.
//
// Qt's compositor asks for the on-screen keyboard through QInputMethod:
// text-input v2 clients send show/hide_input_panel when a field is tapped,
// and text-input v3 enable calls show(). With no platform input context those
// calls go nowhere, so the shell had to guess from text-input state, and its
// guesses re-opened the keyboard when a focused field merely went away. This
// context reports the requests as QInputMethod::visibleChanged, which
// MarathonInputMethodEngine already turns into keyboard show/hide, and where
// the keyboard is, as Qt Virtual Keyboard's does. It creates no window,
// unlike the qtvirtualkeyboard plugin that eglfs rejects.

#include "marathoninputcontext.h"

#include <QGuiApplication>
#include <QPointer>
#include <QRectF>
#include <qpa/qplatforminputcontext.h>
#include <qpa/qplatforminputcontextplugin_p.h>

class MarathonInputContext : public QPlatformInputContext {
    Q_OBJECT

  public:
    bool isValid() const override {
        return true;
    }

    bool isInputPanelVisible() const override {
        return m_visible;
    }

    // Emit even when already visible: the user can dismiss the keyboard from
    // the shell without this context hearing about it, and a later tap on a
    // field must still bring it back.
    void showInputPanel() override {
        m_visible = true;
        emitInputPanelVisibleChanged();
    }

    void hideInputPanel() override {
        m_visible = false;
        emitInputPanelVisibleChanged();
    }

    // An app resized to make room for the keyboard isn't told it covers it;
    // one that makes room itself (Silica's ApplicationWindow) is, through
    // text-input v2.
    QRectF keyboardRect() const override {
        const QObject *focus = QGuiApplication::focusObject();
        return focus && focus->inherits("QWaylandQuickItem") && !m_forClients ? QRectF() :
                                                                                m_keyboardRect;
    }

    void setForClients(bool tell) {
        if (tell == m_forClients)
            return;
        m_forClients = tell;
        emitKeyboardRectChanged();
    }

    void setKeyboardRect(const QRectF &rect) {
        if (rect == m_keyboardRect)
            return;
        m_keyboardRect = rect;
        emitKeyboardRectChanged();
    }

  private:
    bool   m_visible    = false;
    bool   m_forClients = false;
    QRectF m_keyboardRect;
};

namespace {
    QPointer<MarathonInputContext> s_context;
} // namespace

void setMarathonKeyboardRect(const QRectF &rect) {
    if (s_context)
        s_context->setKeyboardRect(rect);
}

void setMarathonKeyboardRectForClients(bool tell) {
    if (s_context)
        s_context->setForClients(tell);
}

class MarathonInputContextPlugin : public QPlatformInputContextPlugin {
    Q_OBJECT
    Q_PLUGIN_METADATA(IID QPlatformInputContextFactoryInterface_iid FILE
                      "marathoninputcontext.json")

  public:
    QPlatformInputContext *create(const QString &key, const QStringList &) override {
        if (key != QLatin1String("marathon"))
            return nullptr;
        s_context = new MarathonInputContext;
        return s_context;
    }
};

#include "marathoninputcontext.moc"
