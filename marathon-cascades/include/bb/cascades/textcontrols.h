#ifndef BB_CASCADES_TEXTCONTROLS_H
#define BB_CASCADES_TEXTCONTROLS_H

#include <bb/cascades/controls.h>

namespace bb::cascades {

    class AbstractTextControl;

    class BB_EXPORT TextEditor : public QObject {
        Q_OBJECT
        Q_PROPERTY(int cursorPosition READ cursorPosition WRITE setCursorPosition NOTIFY
                       cursorPositionChanged)
        Q_PROPERTY(int selectionStart READ selectionStart NOTIFY selectionChanged)
        Q_PROPERTY(int selectionEnd READ selectionEnd NOTIFY selectionChanged)
        Q_PROPERTY(QString selectedText READ selectedText NOTIFY selectionChanged)

      public:
        explicit TextEditor(AbstractTextControl *control);
        int              cursorPosition() const;
        void             setCursorPosition(int position);
        int              selectionStart() const;
        int              selectionEnd() const;
        QString          selectedText() const;
        Q_INVOKABLE bool setSelection(int start, int end);
        Q_INVOKABLE void insertPlainText(const QString &text);

      Q_SIGNALS:
        void cursorPositionChanged(int cursorPosition);
        void selectionChanged();

      private:
        AbstractTextControl *m_control;
    };

    BB_ENUM(KeyLayout, Default, Text, Alphanumeric, EmailAddress, NumbersAndPunctuation,
            PhoneNumber, Pin, Url);

    class BB_EXPORT TextInputProperties : public BaseObject {
        Q_OBJECT
        BB_PROP(bb::cascades::TextInputFlag::Types, flags, Flags, {});
        BB_PROP(bb::cascades::SubmitKey::Type, submitKey, SubmitKey, SubmitKey::Default);
        BB_PROP(bb::cascades::SubmitKeyFocusBehavior::Type, submitKeyFocusBehavior,
                SubmitKeyFocusBehavior, SubmitKeyFocusBehavior::Default);
        BB_PROP(bb::cascades::KeyLayout::Type, keyLayout, KeyLayout, KeyLayout::Default);

      public:
        explicit TextInputProperties(QObject *parent)
            : BaseObject(parent) {}

      Q_SIGNALS:
        void submitted(bb::cascades::AbstractTextControl *submitter);
    };

    BB_ENUM(ValidationState, Unknown, InProgress, Valid, Invalid);
    BB_ENUM(ValidationMode, Default, Immediate, FocusLost, Delayed, Custom);

    // The app checks the text in onValidate and says so in `valid`.
    class BB_EXPORT Validator : public BaseObject {
        Q_OBJECT
        BB_PROP(bb::cascades::ValidationMode::Type, mode, Mode, ValidationMode::Default);
        BB_PROP(QString, errorMessage, ErrorMessage, {});
        BB_PROP(bb::cascades::ValidationState::Type, state, State, ValidationState::Unknown);
        Q_PROPERTY(bool valid READ isValid WRITE setValid NOTIFY validChanged)

      public:
        explicit Validator(QObject *parent = nullptr)
            : BaseObject(parent) {}
        bool isValid() const {
            return state() == ValidationState::Valid;
        }
        void setValid(bool valid);

      Q_SIGNALS:
        void validate();
        void validChanged(bool valid);
    };

    class BB_EXPORT AbstractTextControl : public SkinnedControl {
        Q_OBJECT
        Q_PROPERTY(QString text READ text WRITE setText RESET resetText NOTIFY textChanged)
        BB_PROP(QString, hintText, HintText, {});
        BB_PROP(bb::cascades::TextFormat::Type, textFormat, TextFormat, TextFormat::Auto);
        BB_PROP(int, maximumLength, MaximumLength, 0);
        BB_PROP(bool, editable, Editable, true);
        BB_PROP(bool, backgroundVisible, BackgroundVisible, true);
        BB_PROP(bool, focusHighlightEnabled, FocusHighlightEnabled, true);
        Q_PROPERTY(bb::cascades::TextStyleDefinition *textStyle READ textStyle CONSTANT)
        Q_PROPERTY(bb::cascades::LabelTextFitProperties *textFit READ textFit CONSTANT)
        Q_PROPERTY(bb::cascades::TextInputProperties *input READ input CONSTANT)
        Q_PROPERTY(bb::cascades::TextEditor *editor READ editor CONSTANT)
        Q_PROPERTY(bb::cascades::TextContentProperties *content READ content CONSTANT)
        Q_PROPERTY(QFont font READ font NOTIFY fontChanged)
        Q_PROPERTY(QColor ink READ ink NOTIFY fontChanged)
        Q_PROPERTY(int inputHints READ inputHints NOTIFY inputHintsChanged)
        Q_PROPERTY(int horizontalText READ horizontalText NOTIFY fontChanged)

      public:
        // What is in the field now, committed or not.
        QString              text() const;
        TextStyleDefinition *textStyle() const {
            return m_style;
        }
        LabelTextFitProperties *textFit() const {
            return m_fit;
        }
        TextInputProperties *input() const {
            return m_input;
        }
        TextEditor *editor() const {
            return m_editor;
        }
        TextContentProperties *content() const {
            return m_content;
        }
        QFont       font() const;
        QColor      ink() const;
        int         horizontalText() const;
        virtual int inputHints() const;

        bool        takesTaps() const override {
            return true;
        }
        void activate() override {
            requestFocus();
        }
        // The skin's TextInput or TextEdit.
        QQuickItem *textItem() const {
            return m_text;
        }
        Q_INVOKABLE void attachText(QQuickItem *item);
        Q_INVOKABLE void edited();
        Q_INVOKABLE void submit();

      public Q_SLOTS:
        void setText(const QString &text);
        void resetText() {
            setText({});
        }

      Q_SIGNALS:
        // Text put in by the app, or the user's once the field is left.
        void textChanged(const QString &text);
        // Every edit as it is made.
        void textChanging(const QString &text);
        void fontChanged();
        void inputHintsChanged();

      protected:
        AbstractTextControl(const char *skin, QObject *parent);
        QSizeF contentSize(const QSizeF &available) override;

      private:
        void                    commit();

        TextStyleDefinition    *m_style;
        LabelTextFitProperties *m_fit;
        TextInputProperties    *m_input;
        TextEditor             *m_editor;
        TextContentProperties  *m_content;
        QPointer<QQuickItem>    m_text;
        QString                 m_committed;
        bool                    m_setting = false;

        BB_BUILDER(AbstractTextControl, Control){
            BB_BUILDER_BODY(Control) BB_BUILD(text, const QString &, setText)
                BB_BUILD(hintText, const QString &, setHintText) BB_BUILD(format, TextFormat::Type,
                                                                          setTextFormat)
                    BB_BUILD(editable, bool, setEditable) BB_BUILD(maxLength, int, setMaximumLength)
                        BB_BUILD(backgroundVisible, bool, setBackgroundVisible) BuilderType &
            textStyle(const TextStyle &style){this->instance().textStyle()->setBase(style);
        return this->builder();
    } BuilderType &inputFlags(TextInputFlag::Types flags) {
        this->instance().input()->setFlags(flags);
        return this->builder();
    }
    BB_BUILD_SIGNAL(onTextChanged, textChanged(QString))
    BB_BUILD_SIGNAL(onTextChanging, textChanging(QString))
};
}
;

class BB_EXPORT TextField : public AbstractTextControl {
    Q_OBJECT
    BB_PROP(bb::cascades::TextFieldInputMode::Type, inputMode, InputMode,
            TextFieldInputMode::Default);
    BB_PROP(bool, clearButtonVisible, ClearButtonVisible, true);
    BB_OBJECT_PROP(bb::cascades::Validator, validator, Validator);
    Q_PROPERTY(bool password READ isPassword NOTIFY inputModeChanged)

  public:
    explicit TextField(QObject *parent = nullptr);
    bool isPassword() const {
        return inputMode() == TextFieldInputMode::Password ||
            inputMode() == TextFieldInputMode::NumericPassword ||
            inputMode() == TextFieldInputMode::Pin;
    }
    int inputHints() const override;

    BB_BUILDER(TextField, AbstractTextControl) {
        BB_BUILDER_BODY(AbstractTextControl)
            BB_BUILD(inputMode, TextFieldInputMode::Type, setInputMode)
    };
    BB_BUILDER_END(TextField);
    BB_CREATE(TextField)
};

BB_ENUM(TextAreaScrollMode, Default, StiffScroll, ElasticScroll);

class BB_EXPORT TextArea : public AbstractTextControl {
    Q_OBJECT
    BB_PROP(bb::cascades::TextAreaInputMode::Type, inputMode, InputMode,
            TextAreaInputMode::Default);
    BB_PROP(bb::cascades::TextAreaScrollMode::Type, scrollMode, ScrollMode,
            TextAreaScrollMode::Default);
    Q_PROPERTY(bb::cascades::LabelAutoSizeProperties *autoSize READ autoSize CONSTANT)

  public:
    explicit TextArea(QObject *parent = nullptr);
    LabelAutoSizeProperties *autoSize() const {
        return m_autoSize;
    }
    int inputHints() const override;

  private:
    LabelAutoSizeProperties *m_autoSize;

    BB_BUILDER(TextArea, AbstractTextControl) {
        BB_BUILDER_BODY(AbstractTextControl)
            BB_BUILD(inputMode, TextAreaInputMode::Type, setInputMode)
    };
    BB_BUILDER_END(TextArea);
    BB_CREATE(TextArea)
};
}

#endif
