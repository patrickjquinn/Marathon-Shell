#include <bb/cascades/textcontrols.h>
#include "style.h"

#include <QQuickItem>

namespace bb::cascades {

    TextEditor::TextEditor(AbstractTextControl *control)
        : QObject(control)
        , m_control(control) {}

    int TextEditor::cursorPosition() const {
        return m_control->textItem() ? m_control->textItem()->property("cursorPosition").toInt() :
                                       0;
    }

    void TextEditor::setCursorPosition(int position) {
        m_control->skin();
        m_control->textItem()->setProperty("cursorPosition", position);
    }

    int TextEditor::selectionStart() const {
        return m_control->textItem() ? m_control->textItem()->property("selectionStart").toInt() :
                                       0;
    }

    int TextEditor::selectionEnd() const {
        return m_control->textItem() ? m_control->textItem()->property("selectionEnd").toInt() : 0;
    }

    QString TextEditor::selectedText() const {
        return m_control->textItem() ? m_control->textItem()->property("selectedText").toString() :
                                       QString();
    }

    bool TextEditor::setSelection(int start, int end) {
        m_control->skin();
        return QMetaObject::invokeMethod(m_control->textItem(), "select", Q_ARG(int, start),
                                         Q_ARG(int, end));
    }

    void TextEditor::insertPlainText(const QString &text) {
        const QString before = m_control->text();
        const int     start = selectionStart(), end = selectionEnd();
        m_control->setText(before.left(start) + text + before.mid(end));
        setCursorPosition(start + text.size());
    }

    void Validator::setValid(bool valid) {
        setState(valid ? ValidationState::Valid : ValidationState::Invalid);
        Q_EMIT validChanged(valid);
    }

    AbstractTextControl::AbstractTextControl(const char *skin, QObject *parent)
        : SkinnedControl(skin, parent)
        , m_style(new TextStyleDefinition(this))
        , m_fit(new LabelTextFitProperties(this))
        , m_input(new TextInputProperties(this))
        , m_editor(new TextEditor(this))
        , m_content(new TextContentProperties(this)) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
        connect(m_style, &TextStyleDefinition::styleChanged, this,
                &AbstractTextControl::fontChanged);
        connect(Style::instance(), &Style::changed, this, &AbstractTextControl::fontChanged);
        connect(m_input, &TextInputProperties::flagsChanged, this,
                &AbstractTextControl::inputHintsChanged);
        connect(m_input, &TextInputProperties::keyLayoutChanged, this,
                &AbstractTextControl::inputHintsChanged);
        connect(this, &AbstractTextControl::focusedChanged, this, [this](bool focused) {
            if (!focused)
                commit();
        });
    }

    QString AbstractTextControl::text() const {
        return m_text ? m_text->property("text").toString() : m_committed;
    }

    void AbstractTextControl::setText(const QString &text) {
        if (this->text() == text && m_committed == text)
            return;
        m_setting = true;
        if (m_text)
            m_text->setProperty("text", text);
        m_setting   = false;
        m_committed = text;
        Q_EMIT textChanged(text);
    }

    void AbstractTextControl::attachText(QQuickItem *item) {
        item->setProperty("text", m_committed);
        m_text = item;
        setFocusItem(item);
        connect(item, SIGNAL(cursorPositionChanged()), m_editor, SIGNAL(selectionChanged()));
    }

    void AbstractTextControl::edited() {
        if (m_setting || !m_text)
            return;
        Q_EMIT textChanging(text());
    }

    void AbstractTextControl::commit() {
        if (text() == m_committed)
            return;
        m_committed = text();
        Q_EMIT textChanged(m_committed);
    }

    void AbstractTextControl::submit() {
        commit();
        Q_EMIT m_input->submitted(this);
        switch (m_input->submitKeyFocusBehavior()) {
            case SubmitKeyFocusBehavior::Lose: loseFocus(); break;
            case SubmitKeyFocusBehavior::Next:
            case SubmitKeyFocusBehavior::Previous:
                if (m_text)
                    m_text
                        ->nextItemInFocusChain(m_input->submitKeyFocusBehavior() ==
                                               SubmitKeyFocusBehavior::Next)
                        ->forceActiveFocus(Qt::TabFocusReason);
                break;
            default: break;
        }
    }

    QFont AbstractTextControl::font() const {
        return m_style->style().font();
    }

    QColor AbstractTextControl::ink() const {
        return m_style->color().toQColor();
    }

    int AbstractTextControl::horizontalText() const {
        switch (m_style->style().textAlign()) {
            case TextAlign::Center: return Qt::AlignHCenter;
            case TextAlign::Right: return Qt::AlignRight;
            case TextAlign::Justify: return Qt::AlignJustify;
            default: return Qt::AlignLeft;
        }
    }

    int AbstractTextControl::inputHints() const {
        int                        hints = Qt::ImhNone;
        const TextInputFlag::Types flags = m_input->flags();
        if (flags &
            (TextInputFlag::PredictionOff | TextInputFlag::AutoCorrectionOff |
             TextInputFlag::SpellCheckOff))
            hints |= Qt::ImhNoPredictiveText;
        if (flags & TextInputFlag::AutoCapitalizationOff)
            hints |= Qt::ImhNoAutoUppercase;
        if (flags & TextInputFlag::LatinOnly)
            hints |= Qt::ImhLatinOnly;
        switch (m_input->keyLayout()) {
            case KeyLayout::EmailAddress:
                return hints | Qt::ImhEmailCharactersOnly | Qt::ImhNoAutoUppercase;
            case KeyLayout::NumbersAndPunctuation: return hints | Qt::ImhPreferNumbers;
            case KeyLayout::PhoneNumber: return hints | Qt::ImhDialableCharactersOnly;
            case KeyLayout::Pin: return hints | Qt::ImhDigitsOnly;
            case KeyLayout::Url: return hints | Qt::ImhUrlCharactersOnly | Qt::ImhNoAutoUppercase;
            default: return hints;
        }
    }

    QSizeF AbstractTextControl::contentSize(const QSizeF &available) {
        // A field takes the width there is, as a text area does.
        return {available.width() < Unlimited / 2 ? available.width() : skin()->implicitWidth(),
                SkinnedControl::contentSize(available).height()};
    }

    TextField::TextField(QObject *parent)
        : AbstractTextControl("TextFieldSkin", parent) {
        connect(this, &TextField::inputModeChanged, this, &TextField::inputHintsChanged);
        connect(this, &TextField::validatorChanged, this, [this](Validator *validator) {
            if (!validator)
                return;
            const auto validate = [this] {
                if (this->validator())
                    Q_EMIT this->validator()->validate();
            };
            if (validator->mode() == ValidationMode::Immediate)
                connect(this, &TextField::textChanging, validator, validate);
            connect(this, &TextField::textChanged, validator, validate);
        });
    }

    int TextField::inputHints() const {
        const int hints = AbstractTextControl::inputHints();
        switch (inputMode()) {
            case TextFieldInputMode::EmailAddress:
                return hints | Qt::ImhEmailCharactersOnly | Qt::ImhNoAutoUppercase;
            case TextFieldInputMode::Url:
                return hints | Qt::ImhUrlCharactersOnly | Qt::ImhNoAutoUppercase;
            case TextFieldInputMode::NumericPassword:
            case TextFieldInputMode::Pin:
                return hints | Qt::ImhDigitsOnly | Qt::ImhSensitiveData | Qt::ImhNoPredictiveText;
            case TextFieldInputMode::Password:
                return hints | Qt::ImhSensitiveData | Qt::ImhNoPredictiveText |
                    Qt::ImhNoAutoUppercase;
            case TextFieldInputMode::NumbersAndPunctuation: return hints | Qt::ImhPreferNumbers;
            case TextFieldInputMode::PhoneNumber: return hints | Qt::ImhDialableCharactersOnly;
            default: return hints;
        }
    }

    TextArea::TextArea(QObject *parent)
        : AbstractTextControl("TextAreaSkin", parent)
        , m_autoSize(new LabelAutoSizeProperties(this)) {
        connect(this, &TextArea::inputModeChanged, this, &TextArea::inputHintsChanged);
    }

    int TextArea::inputHints() const {
        const int hints = AbstractTextControl::inputHints() | Qt::ImhMultiLine;
        switch (inputMode()) {
            case TextAreaInputMode::Email:
            case TextAreaInputMode::EmailAddress:
                return hints | Qt::ImhEmailCharactersOnly | Qt::ImhNoAutoUppercase;
            case TextAreaInputMode::Url:
                return hints | Qt::ImhUrlCharactersOnly | Qt::ImhNoAutoUppercase;
            case TextAreaInputMode::NumbersAndPunctuation: return hints | Qt::ImhPreferNumbers;
            default: return hints;
        }
    }

}
