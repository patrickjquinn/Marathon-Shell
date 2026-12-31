#ifndef BB_SYSTEM_DIALOGS_H
#define BB_SYSTEM_DIALOGS_H

#include <bb/global.h>
#include <QEventLoop>
#include <QVariantList>

namespace bb::system {

    BB_ENUM(SystemUiResult, None, Error, TimeOut, ConfirmButtonSelection, CancelButtonSelection,
            CustomButtonSelection, ButtonSelection, ItemSelection, Dismissed);
    BB_ENUM(SystemUiPosition, TopCenter, MiddleCenter, BottomCenter);
    BB_ENUM(SystemUiModality, Global, Application);
    BB_ENUM(SystemUiInputMode, Default, Password, NumericKeypad, Phone, Email);
    BB_ENUM(SystemUiReturnKeyAction, Default, Connect, Done, Go, Join, Next, Search, Send, Submit);
    BB_ENUM(SystemUiProgressState, Inactive, Active, Error);
    BB_ENUM(SystemUiError, None, InvalidParameter, SystemBusy);
    BB_ENUM(ListSelectionMode, None, Single, Multiple);
    BB_ENUM(ListSelectionIndicator, Highlight, CheckBox);

    // A button of a dialog; without a label it is not shown.
    class BB_EXPORT SystemUiButton : public QObject {
        Q_OBJECT
        BB_PROP(QString, label, Label, {});
        BB_PROP(bool, enabled, Enabled, true);

      public:
        explicit SystemUiButton(const QString &label, QObject *parent = nullptr)
            : QObject(parent)
            , m_label(label) {}
        explicit SystemUiButton(QObject *parent = nullptr)
            : QObject(parent) {}
        bool isEnabled() const {
            return enabled();
        }
    };

    class BB_EXPORT SystemUiInputField : public QObject {
        Q_OBJECT
        BB_PROP(QString, emptyText, EmptyText, {});
        BB_PROP(QString, defaultText, DefaultText, {});
        BB_PROP(bb::system::SystemUiInputMode::Type, inputMode, InputMode,
                SystemUiInputMode::Default);
        BB_PROP(int, maximumLength, MaximumLength, 0);

      public:
        explicit SystemUiInputField(QObject *parent)
            : QObject(parent) {}
    };

    // Dialogs and toasts are drawn in the app's own window, over it.
    class BB_EXPORT AbstractDialog : public QObject {
        Q_OBJECT
        BB_PROP(QString, title, Title, {});
        BB_PROP(QString, body, Body, {});
        BB_PROP(bool, emoticonsEnabled, EmoticonsEnabled, false);
        BB_PROP(bool, activityIndicatorVisible, ActivityIndicatorVisible, false);
        BB_PROP(bool, dismissAutomatically, DismissAutomatically, true);
        BB_PROP(bool, includeRememberMe, IncludeRememberMe, false);
        BB_PROP(QString, rememberMeText, RememberMeText, {});
        BB_PROP(bool, rememberMeChecked, RememberMeChecked, false);
        BB_PROP(bb::system::SystemUiModality::Type, modality, Modality, SystemUiModality::Global);
        BB_PROP(int, buttonAreaLimit, ButtonAreaLimit, 0);
        // A password's field offers to show what is typed.
        BB_PROP(bool, includeShowPassword, IncludeShowPassword, false);
        Q_PROPERTY(bb::system::SystemUiButton *confirmButton READ confirmButton CONSTANT)
        Q_PROPERTY(bb::system::SystemUiButton *cancelButton READ cancelButton CONSTANT)
        Q_PROPERTY(bb::system::SystemUiButton *customButton READ customButton CONSTANT)
        Q_PROPERTY(bb::system::SystemUiButton *defaultButton READ defaultButton WRITE
                       setDefaultButton NOTIFY defaultButtonChanged)
        Q_PROPERTY(QQmlListProperty<QObject> buttons READ buttonsList NOTIFY buttonsChanged)
        Q_PROPERTY(bb::system::SystemUiResult::Type result READ result NOTIFY resultChanged)
        Q_PROPERTY(QVariantList shownButtons READ shownButtons NOTIFY buttonsChanged)

      public:
        ~AbstractDialog() override;

        SystemUiButton *confirmButton() const {
            return m_confirm;
        }
        SystemUiButton *cancelButton() const {
            return m_cancel;
        }
        SystemUiButton *customButton() const {
            return m_custom;
        }
        SystemUiButton *defaultButton() const {
            return m_default ? m_default.data() : m_confirm;
        }
        void                      setDefaultButton(SystemUiButton *button);
        void                      appendButton(SystemUiButton *button);
        QQmlListProperty<QObject> buttonsList();
        // The button that ended the dialog.
        Q_INVOKABLE bb::system::SystemUiButton *buttonSelection() const {
            return m_picked;
        }
        // Those with a label, the way they stand.
        QVariantList         shownButtons() const;
        SystemUiResult::Type result() const {
            return m_result;
        }
        SystemUiError::Type error() const {
            return SystemUiError::None;
        }
        Q_INVOKABLE bool rememberMeSelection() const {
            return rememberMeChecked();
        }
        bool isShown() const {
            return m_skin;
        }

        // For the skin.
        Q_INVOKABLE void press(QObject *button);
        Q_INVOKABLE void dismiss();

      public Q_SLOTS:
        void show();
        // Shows the dialog and waits for its result.
        bb::system::SystemUiResult::Type exec();
        void                             cancel();

      Q_SIGNALS:
        void finished(bb::system::SystemUiResult::Type value);
        void resultChanged(bb::system::SystemUiResult::Type result);
        void buttonsChanged();
        void defaultButtonChanged(bb::system::SystemUiButton *defaultButton);

      protected:
        AbstractDialog(const QString &confirm, const QString &cancel, QObject *parent);
        void         finish(SystemUiResult::Type result, SystemUiButton *button = nullptr);
        virtual void aboutToShow() {}

      private:
        SystemUiButton          *m_confirm, *m_cancel, *m_custom;
        QPointer<SystemUiButton> m_default, m_picked;
        QList<SystemUiButton *>  m_buttons;
        SystemUiResult::Type     m_result = SystemUiResult::None;
        QPointer<QObject>        m_skin;
    };

    class BB_EXPORT SystemDialog : public AbstractDialog {
        Q_OBJECT
      public:
        explicit SystemDialog(QObject *parent = nullptr);
        explicit SystemDialog(const QString &confirm, QObject *parent = nullptr);
        SystemDialog(const QString &confirm, const QString &cancel, QObject *parent = nullptr);
        SystemDialog(const QString &confirm, const QString &custom, const QString &cancel,
                     QObject *parent = nullptr);
    };

    class BB_EXPORT SystemPrompt : public AbstractDialog {
        Q_OBJECT
        Q_PROPERTY(bb::system::SystemUiInputField *inputField READ inputField CONSTANT)
        BB_PROP(bb::system::SystemUiReturnKeyAction::Type, returnKeyAction, ReturnKeyAction,
                SystemUiReturnKeyAction::Default);

      public:
        explicit SystemPrompt(QObject *parent = nullptr);
        SystemUiInputField *inputField() const {
            return m_field;
        }
        Q_INVOKABLE QString inputFieldTextEntry() const {
            return m_entry;
        }
        Q_INVOKABLE void enter(const QString &text) {
            m_entry = text;
        }

      protected:
        void aboutToShow() override {
            m_entry = m_field->defaultText();
        }

      private:
        SystemUiInputField *m_field;
        QString             m_entry;
    };

    class BB_EXPORT SystemCredentialsPrompt : public AbstractDialog {
        Q_OBJECT
        Q_PROPERTY(bb::system::SystemUiInputField *usernameField READ usernameField CONSTANT)
        Q_PROPERTY(bb::system::SystemUiInputField *passwordField READ passwordField CONSTANT)

      public:
        explicit SystemCredentialsPrompt(QObject *parent = nullptr);
        SystemUiInputField *usernameField() const {
            return m_user;
        }
        SystemUiInputField *passwordField() const {
            return m_password;
        }
        Q_INVOKABLE QString usernameEntry() const {
            return m_userEntry;
        }
        Q_INVOKABLE QString passwordEntry() const {
            return m_passwordEntry;
        }
        Q_INVOKABLE void enter(const QString &user, const QString &password) {
            m_userEntry     = user;
            m_passwordEntry = password;
        }

      private:
        SystemUiInputField *m_user, *m_password;
        QString             m_userEntry, m_passwordEntry;
    };

    class BB_EXPORT SystemListDialog : public AbstractDialog {
        Q_OBJECT
        BB_PROP(bb::system::ListSelectionMode::Type, selectionMode, SelectionMode,
                ListSelectionMode::Single);
        BB_PROP(bb::system::ListSelectionIndicator::Type, selectionIndicator, SelectionIndicator,
                ListSelectionIndicator::Highlight);
        BB_PROP(bool, dismissOnSelection, DismissOnSelection, false);
        Q_PROPERTY(QVariantList items READ items NOTIFY itemsChanged)
        Q_PROPERTY(QVariantList selectedIndices READ selectedIndicesVariant NOTIFY itemsChanged)

      public:
        explicit SystemListDialog(QObject *parent = nullptr);
        explicit SystemListDialog(const QString &confirm, QObject *parent = nullptr);
        SystemListDialog(const QString &confirm, const QString &cancel, QObject *parent = nullptr);

        Q_INVOKABLE void appendItem(const QString &label, bool enabled = true,
                                    bool selected = false);
        Q_INVOKABLE void appendHeader(const QString &label);
        Q_INVOKABLE void appendSeparator();
        Q_INVOKABLE void clearList();
        // Its index among the items, headers and separators apart.
        QList<int>       selectedIndices() const;
        QVariantList     selectedIndicesVariant() const;
        QVariantList     items() const;
        Q_INVOKABLE void pick(int row);

      Q_SIGNALS:
        void itemsChanged();

      private:
        struct Row {
            QString text, kind;
            bool    enabled = true, selected = false;
        };
        QList<Row> m_rows;
    };

    class BB_EXPORT SystemProgressDialog : public AbstractDialog {
        Q_OBJECT
        BB_PROP(int, progress, Progress, 0);
        BB_PROP(QString, statusMessage, StatusMessage, {});
        BB_PROP(QUrl, icon, Icon, {});
        BB_PROP(bb::system::SystemUiProgressState::Type, state, State,
                SystemUiProgressState::Inactive);

      public:
        explicit SystemProgressDialog(QObject *parent = nullptr);
        SystemProgressDialog(const QString &confirm, const QString &cancel,
                             QObject *parent = nullptr);
    };

    class BB_EXPORT SystemToast : public QObject {
        Q_OBJECT
        BB_PROP(QString, body, Body, {});
        BB_PROP(QUrl, icon, Icon, {});
        BB_PROP(bb::system::SystemUiPosition::Type, position, Position,
                SystemUiPosition::BottomCenter);
        BB_PROP(bb::system::SystemUiModality::Type, modality, Modality, SystemUiModality::Global);
        BB_PROP(bool, emoticonsEnabled, EmoticonsEnabled, false);
        BB_PROP(bool, autoUpdateEnabled, AutoUpdateEnabled, false);
        Q_PROPERTY(bb::system::SystemUiButton *button READ button CONSTANT)
        Q_PROPERTY(bb::system::SystemUiResult::Type result READ result NOTIFY resultChanged)

      public:
        explicit SystemToast(QObject *parent = nullptr);
        ~SystemToast() override;
        SystemUiButton *button() const {
            return m_button;
        }
        SystemUiResult::Type result() const {
            return m_result;
        }
        Q_INVOKABLE void end(int result);

      public Q_SLOTS:
        void                             show();
        bb::system::SystemUiResult::Type exec();
        void                             cancel();

      Q_SIGNALS:
        void finished(bb::system::SystemUiResult::Type value);
        void resultChanged(bb::system::SystemUiResult::Type result);

      private:
        SystemUiButton      *m_button;
        SystemUiResult::Type m_result = SystemUiResult::None;
        QPointer<QObject>    m_skin;
    };

    class BB_EXPORT SystemProgressToast : public SystemToast {
        Q_OBJECT
        BB_PROP(int, progress, Progress, 0);
        BB_PROP(QString, statusMessage, StatusMessage, {});
        BB_PROP(bb::system::SystemUiProgressState::Type, state, State,
                SystemUiProgressState::Inactive);

      public:
        explicit SystemProgressToast(QObject *parent = nullptr)
            : SystemToast(parent) {}
    };

}

#endif
