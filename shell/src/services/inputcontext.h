#pragma once

#include <QObject>
#include <QRectF>
#include <QString>
#include <qqml.h>

class QInputMethod;

class InputContext : public QObject {
    Q_OBJECT
    QML_ELEMENT

    Q_PROPERTY(QObject *keyboard READ keyboard WRITE setKeyboard NOTIFY keyboardChanged)
    Q_PROPERTY(QString inputMode READ inputMode WRITE setInputMode NOTIFY inputModeChanged)
    Q_PROPERTY(QString recommendedLayout READ recommendedLayout NOTIFY inputModeChanged)
    Q_PROPERTY(bool autoCapitalizeEnabled READ autoCapitalizeEnabled WRITE setAutoCapitalizeEnabled
                   NOTIFY inputModeChanged)
    Q_PROPERTY(bool autoCorrectEnabled READ autoCorrectEnabled WRITE setAutoCorrectEnabled NOTIFY
                   inputModeChanged)
    Q_PROPERTY(bool predictionsEnabled READ predictionsEnabled WRITE setPredictionsEnabled NOTIFY
                   inputModeChanged)
    Q_PROPERTY(bool shouldAutoCapitalize READ shouldAutoCapitalize NOTIFY inputModeChanged)
    Q_PROPERTY(bool shouldAutoCorrect READ shouldAutoCorrect NOTIFY inputModeChanged)
    Q_PROPERTY(bool shouldShowPredictions READ shouldShowPredictions NOTIFY inputModeChanged)
    Q_PROPERTY(bool hasActiveFocus READ hasActiveFocus NOTIFY hasActiveFocusChanged)
    // The keyboard's rect in its window, empty while it is down.
    Q_PROPERTY(QRectF keyboardRectangle READ keyboardRectangle WRITE setKeyboardRectangle NOTIFY
                   keyboardRectangleChanged)
    // The app in front makes room for the keyboard itself, so hears its rect.
    Q_PROPERTY(bool appsGetKeyboardRectangle READ appsGetKeyboardRectangle WRITE
                   setAppsGetKeyboardRectangle NOTIFY appsGetKeyboardRectangleChanged)

  public:
    explicit InputContext(QObject *parent = nullptr);

    QObject *keyboard() const {
        return m_keyboard;
    }
    void    setKeyboard(QObject *keyboard);

    QString inputMode() const {
        return m_inputMode;
    }
    void                setInputMode(const QString &mode);

    QString             recommendedLayout() const;
    bool                autoCapitalizeEnabled() const;
    void                setAutoCapitalizeEnabled(bool enabled);
    bool                autoCorrectEnabled() const;
    void                setAutoCorrectEnabled(bool enabled);
    bool                predictionsEnabled() const;
    void                setPredictionsEnabled(bool enabled);
    bool                shouldAutoCapitalize() const;
    bool                shouldAutoCorrect() const;
    bool                shouldShowPredictions() const;
    bool                hasActiveFocus() const;
    QRectF              keyboardRectangle() const;
    bool                appsGetKeyboardRectangle() const;
    void                setAppsGetKeyboardRectangle(bool tell);
    void                setKeyboardRectangle(const QRectF &rect);

    Q_INVOKABLE void    insertText(const QString &text);
    Q_INVOKABLE void    handleBackspace();
    Q_INVOKABLE void    handleEnter();
    Q_INVOKABLE void    sendCursorKey(int key);
    Q_INVOKABLE bool    replaceTextBeforeCursor(const QString &before, const QString &text);
    Q_INVOKABLE bool    replaceCurrentWord(const QString &newWord) const;
    Q_INVOKABLE bool    insertDoubleSpacePeriod();
    Q_INVOKABLE bool    atSentenceStart() const;
    Q_INVOKABLE bool    isWordText(const QString &text) const;
    Q_INVOKABLE QString getCurrentWord() const;
    // The last `count` words before the cursor and the spaces after them, as
    // deleting them would take them; "" when the field doesn't tell.
    Q_INVOKABLE QString wordsBeforeCursor(int count) const;
    // Whether `text` is exactly what sits before the cursor.
    Q_INVOKABLE bool isBeforeCursor(const QString &text) const;
    // Deletes `text` when it is exactly what sits before the cursor.
    Q_INVOKABLE bool deleteBeforeCursor(const QString &text);
    Q_INVOKABLE void detectInputMode();

  signals:
    void keyboardChanged();
    void inputModeChanged();
    void hasActiveFocusChanged();
    void focusFieldChanged();
    void keyboardRectangleChanged();
    void appsGetKeyboardRectangleChanged();
    void textInserted(const QString &text);
    void backspacePressed();
    void enterPressed();
    void cursorKeyPressed(int key);

  private:
    void          setInputModeInternal(const QString &mode);

    QObject      *m_keyboard              = nullptr;
    QInputMethod *m_inputMethod           = nullptr;
    QString       m_inputMode             = QStringLiteral("text");
    bool          m_prefersLowercase      = false;
    bool          m_autoCapitalizeEnabled = true;
    bool          m_autoCorrectEnabled    = true;
    bool          m_predictionsEnabled    = true;
    QRectF        m_keyboardRectangle;
    bool          m_appsGetKeyboardRectangle = false;
};
