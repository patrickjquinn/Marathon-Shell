#include <bb/system/dialogs.h>
#include "runtime.h"
#include "scene.h"

#include <QEventLoop>
#include <QQuickWindow>

namespace bb::system {

    using cascades::Runtime::createSkin;
    using cascades::Scene;

    AbstractDialog::AbstractDialog(const QString &confirm, const QString &cancel, QObject *parent)
        : QObject(parent)
        , m_confirm(new SystemUiButton(confirm, this))
        , m_cancel(new SystemUiButton(cancel, this))
        , m_custom(new SystemUiButton(this)) {
        for (const SystemUiButton *button : {m_confirm, m_cancel, m_custom}) {
            connect(button, &SystemUiButton::labelChanged, this, &AbstractDialog::buttonsChanged);
            connect(button, &SystemUiButton::enabledChanged, this, &AbstractDialog::buttonsChanged);
        }
    }

    AbstractDialog::~AbstractDialog() {
        if (m_skin && Scene::instance())
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
    }

    void AbstractDialog::setDefaultButton(SystemUiButton *button) {
        m_default = button;
        Q_EMIT defaultButtonChanged(button);
    }

    void AbstractDialog::appendButton(SystemUiButton *button) {
        button->setParent(this);
        m_buttons << button;
        Q_EMIT buttonsChanged();
    }

    QQmlListProperty<QObject> AbstractDialog::buttonsList() {
        return QQmlListProperty<QObject>(
            this, nullptr,
            [](QQmlListProperty<QObject> *list, QObject *object) {
                if (auto *button = qobject_cast<SystemUiButton *>(object))
                    static_cast<AbstractDialog *>(list->object)->appendButton(button);
            },
            [](QQmlListProperty<QObject> *list) -> qsizetype {
                return static_cast<AbstractDialog *>(list->object)->m_buttons.size();
            },
            [](QQmlListProperty<QObject> *list, qsizetype i) -> QObject * {
                return static_cast<AbstractDialog *>(list->object)->m_buttons.value(i);
            },
            nullptr);
    }

    QVariantList AbstractDialog::shownButtons() const {
        QVariantList shown;
        for (SystemUiButton *button :
             QList<SystemUiButton *>{m_cancel, m_custom} + m_buttons + QList{m_confirm})
            if (!button->label().isEmpty() && button->enabled())
                shown << QVariant::fromValue<QObject *>(button);
        return shown;
    }

    void AbstractDialog::show() {
        if (m_skin)
            return;
        m_result = SystemUiResult::None;
        m_picked = nullptr;
        cascades::Runtime::keep(this);
        aboutToShow();
        QQuickItem *skin =
            createSkin("DialogSkin", this, Scene::instance()->window()->contentItem());
        m_skin = skin;
        Scene::instance()->addOverlay(skin, [this] { dismiss(); });
    }

    SystemUiResult::Type AbstractDialog::exec() {
        QEventLoop loop;
        connect(this, &AbstractDialog::finished, &loop, &QEventLoop::quit);
        show();
        loop.exec();
        return m_result;
    }

    void AbstractDialog::press(QObject *button) {
        auto *pressed = static_cast<SystemUiButton *>(button);
        finish(pressed == m_confirm    ? SystemUiResult::ConfirmButtonSelection :
                   pressed == m_cancel ? SystemUiResult::CancelButtonSelection :
                   pressed == m_custom ? SystemUiResult::CustomButtonSelection :
                                         SystemUiResult::ButtonSelection,
               pressed);
    }

    void AbstractDialog::dismiss() {
        // Back is Cancel where there is one; a dialog without one stays.
        if (!m_cancel->label().isEmpty())
            finish(SystemUiResult::CancelButtonSelection, m_cancel);
        else if (dismissAutomatically())
            finish(SystemUiResult::CancelButtonSelection);
    }

    void AbstractDialog::cancel() {
        if (m_skin)
            finish(SystemUiResult::None);
    }

    void AbstractDialog::finish(SystemUiResult::Type result, SystemUiButton *button) {
        m_picked = button;
        m_result = result;
        if (m_skin)
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
        m_skin = nullptr;
        Q_EMIT resultChanged(result);
        Q_EMIT finished(result);
    }

    SystemDialog::SystemDialog(QObject *parent)
        : AbstractDialog(tr("OK"), tr("Cancel"), parent) {}
    SystemDialog::SystemDialog(const QString &confirm, QObject *parent)
        : AbstractDialog(confirm, {}, parent) {}
    SystemDialog::SystemDialog(const QString &confirm, const QString &cancel, QObject *parent)
        : AbstractDialog(confirm, cancel, parent) {}
    SystemDialog::SystemDialog(const QString &confirm, const QString &custom, const QString &cancel,
                               QObject *parent)
        : AbstractDialog(confirm, cancel, parent) {
        customButton()->setLabel(custom);
    }

    SystemPrompt::SystemPrompt(QObject *parent)
        : AbstractDialog(tr("OK"), tr("Cancel"), parent)
        , m_field(new SystemUiInputField(this)) {}

    SystemCredentialsPrompt::SystemCredentialsPrompt(QObject *parent)
        : AbstractDialog(tr("OK"), tr("Cancel"), parent)
        , m_user(new SystemUiInputField(this))
        , m_password(new SystemUiInputField(this)) {
        m_password->setInputMode(SystemUiInputMode::Password);
    }

    SystemListDialog::SystemListDialog(QObject *parent)
        : AbstractDialog(tr("OK"), tr("Cancel"), parent) {}
    SystemListDialog::SystemListDialog(const QString &confirm, QObject *parent)
        : AbstractDialog(confirm, {}, parent) {}
    SystemListDialog::SystemListDialog(const QString &confirm, const QString &cancel,
                                       QObject *parent)
        : AbstractDialog(confirm, cancel, parent) {}

    void SystemListDialog::appendItem(const QString &label, bool enabled, bool selected) {
        m_rows << Row{label, QStringLiteral("item"), enabled, selected};
        Q_EMIT itemsChanged();
    }

    void SystemListDialog::appendHeader(const QString &label) {
        m_rows << Row{label, QStringLiteral("header"), false, false};
        Q_EMIT itemsChanged();
    }

    void SystemListDialog::appendSeparator() {
        m_rows << Row{{}, QStringLiteral("separator"), false, false};
        Q_EMIT itemsChanged();
    }

    void SystemListDialog::clearList() {
        m_rows.clear();
        Q_EMIT itemsChanged();
    }

    QList<int> SystemListDialog::selectedIndices() const {
        QList<int> chosen;
        int        index = 0;
        for (const Row &row : m_rows)
            if (row.kind == u"item") {
                if (row.selected)
                    chosen << index;
                ++index;
            }
        return chosen;
    }

    QVariantList SystemListDialog::selectedIndicesVariant() const {
        const QList<int> chosen = selectedIndices();
        return {chosen.begin(), chosen.end()};
    }

    QVariantList SystemListDialog::items() const {
        QVariantList items;
        for (const Row &row : m_rows)
            items << QVariantMap{{QStringLiteral("text"), row.text},
                                 {QStringLiteral("kind"), row.kind},
                                 {QStringLiteral("enabled"), row.enabled},
                                 {QStringLiteral("selected"), row.selected}};
        return items;
    }

    void SystemListDialog::pick(int index) {
        const bool several = selectionMode() == ListSelectionMode::Multiple;
        for (int i = 0; i < m_rows.size(); ++i)
            if (i == index)
                m_rows[i].selected = several ? !m_rows[i].selected : true;
            else if (!several)
                m_rows[i].selected = false;
        Q_EMIT itemsChanged();
        if (dismissOnSelection() || selectionMode() == ListSelectionMode::None)
            finish(SystemUiResult::ItemSelection);
    }

    SystemProgressDialog::SystemProgressDialog(QObject *parent)
        : AbstractDialog(tr("OK"), tr("Cancel"), parent) {}
    SystemProgressDialog::SystemProgressDialog(const QString &confirm, const QString &cancel,
                                               QObject *parent)
        : AbstractDialog(confirm, cancel, parent) {}

    SystemToast::SystemToast(QObject *parent)
        : QObject(parent)
        , m_button(new SystemUiButton(this)) {}

    SystemToast::~SystemToast() {
        if (m_skin && Scene::instance())
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
    }

    void SystemToast::show() {
        // Shown again, it starts over.
        if (m_skin)
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
        cascades::Runtime::keep(this);
        QQuickItem *skin =
            createSkin("ToastSkin", this, Scene::instance()->window()->contentItem());
        m_skin = skin;
        Scene::instance()->addOverlay(skin, {});
    }

    SystemUiResult::Type SystemToast::exec() {
        QEventLoop loop;
        connect(this, &SystemToast::finished, &loop, &QEventLoop::quit);
        show();
        loop.exec();
        return m_result;
    }

    void SystemToast::cancel() {
        if (m_skin)
            end(SystemUiResult::None);
    }

    void SystemToast::end(int result) {
        m_result = SystemUiResult::Type(result);
        if (m_skin)
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
        m_skin = nullptr;
        Q_EMIT resultChanged(m_result);
        Q_EMIT finished(m_result);
    }

}
