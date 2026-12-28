#include "inputcontext.h"

#include "managers/marathoninputcontext.h"
#include "managers/marathoninputmethodengine.h"
#include "marathon-shell-native/src/eink.cxxqt.h"

#include <algorithm>

#include <QCoreApplication>
#include <QGuiApplication>
#include <QInputDevice>
#include <QInputMethod>
#include <QInputMethodEvent>
#include <QInputMethodQueryEvent>
#include <QKeyEvent>
#include "shellsingletons.h"

namespace {
    // Text and replacements go in as input-method events: they reach the
    // shell's own fields directly and app surfaces through text-input, where a
    // replacement becomes delete_surrounding_text plus commit_string.
    void sendCommit(const QString &text, int replaceFrom = 0, int replaceLength = 0) {
        QObject *focus = QGuiApplication::focusObject();
        if (!focus)
            return;
        QInputMethodEvent event;
        event.setCommitString(text, replaceFrom, replaceLength);
        QGuiApplication::sendEvent(focus, &event);
    }

    // A synthetic key needs the scan code and keysym a real keyboard sends, or
    // the compositor forwards it to apps as keycode 0. Scan codes are evdev
    // codes plus the XKB offset of 8. With an external IME active the key goes
    // to it instead (it composes or passes it back), like a hardware key.
    void sendKey(Qt::Key key, quint32 scanCode, quint32 keysym, const QString &text = {}) {
        QObject *focus = QGuiApplication::focusObject();
        if (!focus)
            return;
        // Named so an input method service's window can take it as a keyboard key.
        static const QInputDevice keyboard(QStringLiteral("marathon-osk"), 0,
                                           QInputDevice::DeviceType::Keyboard);
        QKeyEvent press(QEvent::KeyPress, key, Qt::NoModifier, scanCode, keysym, 0, text, false,
                        1, &keyboard);
        QKeyEvent release(QEvent::KeyRelease, key, Qt::NoModifier, scanCode, keysym, 0, text,
                          false, 1, &keyboard);
        MarathonInputMethodEngine *engine = shellSingleton<MarathonInputMethodEngine>;
        if (engine && engine->externalImeActive() && engine->forwardImeKey(&press)) {
            engine->forwardImeKey(&release);
            return;
        }
        QGuiApplication::sendEvent(focus, &press);
        QGuiApplication::sendEvent(focus, &release);
    }

    // US-layout evdev codes for the characters the on-screen keyboard types,
    // so a letter can go to the IME as a real key (evdev + 8 = scan code).
    bool characterKey(QChar c, Qt::Key *key, quint32 *scanCode) {
        static constexpr quint32 letters[26] = {
            30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, // a..m
            49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44  // n..z
        };
        static constexpr quint32 digits[10] = {11, 2, 3, 4, 5, 6, 7, 8, 9, 10}; // 0..9
        if (c >= u'a' && c <= u'z') {
            *key      = Qt::Key(quint32(Qt::Key_A) + (c.unicode() - u'a'));
            *scanCode = letters[c.unicode() - u'a'] + 8;
            return true;
        }
        if (c >= u'0' && c <= u'9') {
            *key      = Qt::Key(quint32(Qt::Key_0) + (c.unicode() - u'0'));
            *scanCode = digits[c.unicode() - u'0'] + 8;
            return true;
        }
        if (c == u' ') {
            *key      = Qt::Key_Space;
            *scanCode = 57 + 8;
            return true;
        }
        return false;
    }

    // What the field reports before its cursor, or nothing when it reports no
    // surrounding text or has a selection: the keyboard then never deletes.
    QString textBeforeCursor() {
        QObject *focus = QGuiApplication::focusObject();
        if (!focus)
            return {};
        QInputMethodQueryEvent query(Qt::ImTextBeforeCursor | Qt::ImCurrentSelection);
        QGuiApplication::sendEvent(focus, &query);
        if (!query.value(Qt::ImCurrentSelection).toString().isEmpty())
            return {};
        return query.value(Qt::ImTextBeforeCursor).toString();
    }
} // namespace

InputContext::InputContext(QObject *parent)
    : QObject(parent) {
    m_inputMethod = QGuiApplication::inputMethod();
    if (m_inputMethod) {
        connect(m_inputMethod, &QInputMethod::visibleChanged, this, [this]() {
            emit hasActiveFocusChanged();
            if (m_inputMethod->isVisible()) {
                detectInputMode();
            }
        });
    }

    auto *app = qobject_cast<QGuiApplication *>(QCoreApplication::instance());
    if (app) {
        connect(app, &QGuiApplication::focusObjectChanged, this,
                [this](QObject *) { detectInputMode(); });
    }
}

void InputContext::setKeyboard(QObject *keyboard) {
    if (m_keyboard == keyboard) {
        return;
    }
    m_keyboard = keyboard;
    emit keyboardChanged();
}

QRectF InputContext::keyboardRectangle() const {
    return m_keyboardRectangle;
}

void InputContext::setKeyboardRectangle(const QRectF &rect) {
    if (m_keyboardRectangle == rect)
        return;
    m_keyboardRectangle = rect;
    setMarathonKeyboardRect(rect);
    emit keyboardRectangleChanged();
}

bool InputContext::appsGetKeyboardRectangle() const {
    return m_appsGetKeyboardRectangle;
}

void InputContext::setAppsGetKeyboardRectangle(bool tell) {
    if (m_appsGetKeyboardRectangle == tell)
        return;
    m_appsGetKeyboardRectangle = tell;
    setMarathonKeyboardRectForClients(tell);
    emit appsGetKeyboardRectangleChanged();
}

void InputContext::setInputMode(const QString &mode) {
    setInputModeInternal(mode);
}

QString InputContext::recommendedLayout() const {
    if (m_inputMode == "email") {
        return "email";
    }
    if (m_inputMode == "url") {
        return "url";
    }
    if (m_inputMode == "number") {
        return "number";
    }
    if (m_inputMode == "phone") {
        return "phone";
    }
    if (m_inputMode == "terminal") {
        return "terminal";
    }
    return "dynamic";
}

bool InputContext::autoCapitalizeEnabled() const {
    return m_autoCapitalizeEnabled;
}

void InputContext::setAutoCapitalizeEnabled(bool enabled) {
    if (m_autoCapitalizeEnabled == enabled) {
        return;
    }
    m_autoCapitalizeEnabled = enabled;
    emit inputModeChanged();
}

bool InputContext::autoCorrectEnabled() const {
    return m_autoCorrectEnabled;
}

void InputContext::setAutoCorrectEnabled(bool enabled) {
    if (m_autoCorrectEnabled == enabled) {
        return;
    }
    m_autoCorrectEnabled = enabled;
    emit inputModeChanged();
}

bool InputContext::predictionsEnabled() const {
    return m_predictionsEnabled;
}

void InputContext::setPredictionsEnabled(bool enabled) {
    if (m_predictionsEnabled == enabled) {
        return;
    }
    m_predictionsEnabled = enabled;
    emit inputModeChanged();
}

bool InputContext::shouldAutoCapitalize() const {
    if (!m_autoCapitalizeEnabled || m_prefersLowercase) {
        return false;
    }
    return !(m_inputMode == "email" || m_inputMode == "url" || m_inputMode == "number" ||
             m_inputMode == "phone" || m_inputMode == "terminal");
}

bool InputContext::shouldAutoCorrect() const {
    if (!m_autoCorrectEnabled) {
        return false;
    }
    return !(m_inputMode == "email" || m_inputMode == "url" || m_inputMode == "number" ||
             m_inputMode == "phone" || m_inputMode == "terminal");
}

bool InputContext::shouldShowPredictions() const {
    if (!m_predictionsEnabled) {
        return false;
    }
    if (m_inputMode == "number" || m_inputMode == "phone" || m_inputMode == "terminal") {
        return false;
    }
    return true;
}

bool InputContext::hasActiveFocus() const {
    return m_inputMethod && m_inputMethod->isVisible();
}

void InputContext::insertText(const QString &text) {
    if (text.isEmpty())
        return;
    // With an external IME (fcitx5 + WowType) active, a typed letter is a key
    // to the IME: it composes pinyin and commits the Chinese itself.
    MarathonInputMethodEngine *engine = shellSingleton<MarathonInputMethodEngine>;
    if (engine && engine->externalImeActive() && text.size() == 1) {
        Qt::Key key    = Qt::Key_unknown;
        quint32 scan   = 0;
        if (characterKey(text.at(0), &key, &scan)) {
            sendKey(key, scan, text.at(0).unicode(), text);
            marathon::eink::key();
            emit textInserted(text);
            return;
        }
    }
    sendCommit(text);
    marathon::eink::key();
    emit textInserted(text);
}

void InputContext::handleBackspace() {
    sendKey(Qt::Key_Backspace, 14 + 8, 0xff08 /* XKB_KEY_BackSpace */);
    marathon::eink::key();
    emit backspacePressed();
}

// No text: Qt's seat sends a key with text to text-input-v3 clients as a
// commit of "\r", which GTK inserts instead of activating the field.
void InputContext::handleEnter() {
    sendKey(Qt::Key_Return, 28 + 8, 0xff0d /* XKB_KEY_Return */);
    marathon::eink::key();
    emit enterPressed();
}

void InputContext::sendCursorKey(int key) {
    struct Code {
        Qt::Key key;
        quint32 evdev;
        quint32 keysym;
    };
    static constexpr Code codes[] = {
        {Qt::Key_Escape, 1, 0xff1b}, {Qt::Key_Tab, 15, 0xff09},    {Qt::Key_Left, 105, 0xff51},
        {Qt::Key_Up, 103, 0xff52},   {Qt::Key_Right, 106, 0xff53}, {Qt::Key_Down, 108, 0xff54},
    };
    for (const Code &code : codes) {
        if (code.key == key) {
            sendKey(code.key, code.evdev + 8, code.keysym);
            break;
        }
    }
    emit cursorKeyPressed(key);
}

// Replaces text only when the field confirms it sits right before the cursor,
// so the keyboard never deletes what it did not type: the user may have moved
// the cursor or typed on a hardware keyboard since.
bool InputContext::replaceTextBeforeCursor(const QString &before, const QString &text) {
    if (before.isEmpty() || !textBeforeCursor().endsWith(before))
        return false;
    sendCommit(text, -int(before.size()), int(before.size()));
    return true;
}

QString InputContext::wordsBeforeCursor(int count) const {
    const QString before = textBeforeCursor();
    qsizetype     at     = before.size();
    for (int word = 0; word < count && at > 0; ++word) {
        while (at > 0 && before.at(at - 1).isSpace())
            --at;
        if (at > 0 && !before.at(at - 1).isLetterOrNumber()) {
            while (at > 0 && !before.at(at - 1).isLetterOrNumber() && !before.at(at - 1).isSpace())
                --at;
        } else {
            while (at > 0 && (before.at(at - 1).isLetterOrNumber() || before.at(at - 1) == u'\''))
                --at;
        }
    }
    return before.mid(at);
}

bool InputContext::deleteBeforeCursor(const QString &text) {
    return replaceTextBeforeCursor(text, QString());
}

// The current word must also start at a word boundary in the field.
bool InputContext::replaceCurrentWord(const QString &newWord) const {
    const QString word   = getCurrentWord();
    const QString before = textBeforeCursor();
    if (word.isEmpty() || !before.endsWith(word))
        return false;
    const qsizetype start = before.size() - word.size();
    if (start > 0 && before.at(start - 1).isLetterOrNumber())
        return false;
    sendCommit(newWord, -int(word.size()), int(word.size()));
    return true;
}

// The second space of a double tap becomes ". " when it follows a word, as on
// Android and iOS; after another space or punctuation it stays a space.
bool InputContext::insertDoubleSpacePeriod() {
    const QString before = textBeforeCursor();
    if (before.size() < 2 || !before.endsWith(u' '))
        return false;
    const QChar last = before.at(before.size() - 2);
    if (!last.isLetterOrNumber() && !QStringView(u")]}\"'\u201d\u2019\u00bb").contains(last))
        return false;
    sendCommit(QStringLiteral(". "), -1, 1);
    return true;
}

// An empty field or text ending a sentence; false when the field reports no
// text, so the keyboard keeps the shift its own punctuation set.
bool InputContext::atSentenceStart() const {
    QObject *focus = QGuiApplication::focusObject();
    if (!focus)
        return false;
    QInputMethodQueryEvent query(Qt::ImTextBeforeCursor);
    QGuiApplication::sendEvent(focus, &query);
    const QVariant value = query.value(Qt::ImTextBeforeCursor);
    // A field that hasn't said: as at its start.
    if (!value.isValid())
        return true;
    const QString before = value.toString().trimmed();
    return before.isEmpty() || QStringView(u".!?").contains(before.back());
}

// Letters, digits, apostrophes and hyphens; anything else ends the word.
bool InputContext::isWordText(const QString &text) const {
    return std::all_of(text.cbegin(), text.cend(), [](QChar c) {
        return c.isLetterOrNumber() || c == u'\'' || c == u'\u2019' || c == u'-';
    });
}

QString InputContext::getCurrentWord() const {
    if (!m_keyboard) {
        return {};
    }
    const QVariant value = m_keyboard->property("currentWord");
    return value.toString();
}

// What a terminal asks for (marathon-app-runner's terminalrenderer.cpp).
static constexpr Qt::InputMethodHints kTerminalHints =
    Qt::ImhNoPredictiveText | Qt::ImhNoAutoUppercase | Qt::ImhPreferLatin;

void InputContext::detectInputMode() {
    if (!m_inputMethod) {
        setInputModeInternal("text");
        return;
    }

    const QVariant             hintValue = QInputMethod::queryFocusObject(Qt::ImHints, QVariant());
    const Qt::InputMethodHints hints     = static_cast<Qt::InputMethodHints>(hintValue.toInt());
    if (hints.testFlag(Qt::ImhPreferLowercase) != m_prefersLowercase) {
        m_prefersLowercase = !m_prefersLowercase;
        emit inputModeChanged();
    }
    if (hints & Qt::ImhEmailCharactersOnly) {
        setInputModeInternal("email");
    } else if (hints & Qt::ImhUrlCharactersOnly) {
        // Only the explicit hint: GTK's plain entries arrive over
        // text-input-v3 as no-autocaps + no-prediction, which isn't a URL.
        setInputModeInternal("url");
    } else if (hints & Qt::ImhDigitsOnly) {
        setInputModeInternal("number");
    } else if (hints & Qt::ImhDialableCharactersOnly) {
        setInputModeInternal("phone");
    } else if ((hints & kTerminalHints) == kTerminalHints) {
        setInputModeInternal("terminal");
    } else {
        setInputModeInternal("text");
    }
}

void InputContext::setInputModeInternal(const QString &mode) {
    if (m_inputMode == mode) {
        return;
    }
    m_inputMode = mode;
    emit inputModeChanged();
}
