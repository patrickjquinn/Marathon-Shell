#include <bb/cascades/action.h>
#include "runtime.h"

namespace bb::cascades {

    void AbstractActionItem::trigger() {
        if (isEnabled())
            Q_EMIT triggered();
    }

    void AbstractActionItem::addShortcut(AbstractShortcut *shortcut) {
        shortcut->setParent(this);
        m_shortcuts << shortcut;
    }

    QQmlListProperty<QObject> AbstractActionItem::shortcutsList() {
        return listProperty<AbstractActionItem, AbstractShortcut, &AbstractActionItem::addShortcut,
                            &AbstractActionItem::shortcuts>(this);
    }

    void ActionItem::setImage(const Image &image) {
        setImageVariant(QVariant::fromValue(image));
    }

    DeleteActionItem::DeleteActionItem(QObject *parent)
        : ActionItem(parent) {
        setTitle(tr("Delete"));
    }

    SettingsActionItem::SettingsActionItem(QObject *parent)
        : ActionItem(parent) {
        setTitle(tr("Settings"));
    }

    HelpActionItem::HelpActionItem(QObject *parent)
        : ActionItem(parent) {
        setTitle(tr("Help"));
    }

    MultiSelectHandler::MultiSelectHandler(QObject *parent)
        : UIObject(parent) {}

    void MultiSelectHandler::addAction(AbstractActionItem *action) {
        action->setParent(this);
        m_actions << action;
    }

    QQmlListProperty<QObject> MultiSelectHandler::actionsList() {
        return listProperty<MultiSelectHandler, AbstractActionItem, &MultiSelectHandler::addAction,
                            &MultiSelectHandler::actions>(this);
    }

    void MultiSelectHandler::cancel() {
        setActive(false);
        Q_EMIT canceled();
    }

    MultiSelectActionItem::MultiSelectActionItem(QObject *parent)
        : ActionItem(parent) {
        setTitle(tr("Select more"));
    }

    void MultiSelectActionItem::trigger() {
        ActionItem::trigger();
        if (multiSelectHandler())
            multiSelectHandler()->setActive(true);
    }

    void ActionSet::add(AbstractActionItem *action) {
        insert(m_actions.size(), action);
    }

    void ActionSet::insert(int index, AbstractActionItem *action) {
        action->setParent(this);
        m_actions.insert(qBound(0, index, m_actions.size()), action);
    }

    bool ActionSet::remove(AbstractActionItem *action) {
        if (!m_actions.removeOne(action))
            return false;
        action->setParent(nullptr);
        return true;
    }

    void ActionSet::removeAll() {
        qDeleteAll(std::exchange(m_actions, {}));
    }

    QQmlListProperty<QObject> ActionSet::actionsList() {
        return listProperty<ActionSet, AbstractActionItem, &ActionSet::add, &ActionSet::actions>(
            this);
    }

    void ContextMenuHandler::setVisualState(ContextMenuVisualState::Type state) {
        if (m_state == state)
            return;
        m_state = state;
        Q_EMIT visualStateChanged(state);
    }

    ActionBarProperties *ActionBar::qmlAttachedProperties(QObject *object) {
        return new ActionBarProperties(object);
    }

    ActionBarPlacement::Type ActionBar::placement(const QObject *action) {
        const auto *properties = qobject_cast<ActionBarProperties *>(
            qmlAttachedPropertiesObject<ActionBar>(action, false));
        return properties ? properties->placement() : ActionBarPlacement::Default;
    }

    void ActionBar::setPlacement(QObject *action, ActionBarPlacement::Type placement) {
        qobject_cast<ActionBarProperties *>(qmlAttachedPropertiesObject<ActionBar>(action, true))
            ->setPlacement(placement);
    }

    void MenuDefinition::addAction(AbstractActionItem *action) {
        action->setParent(this);
        m_actions << action;
    }

    void MenuDefinition::removeAction(AbstractActionItem *action) {
        m_actions.removeOne(action);
    }

    QQmlListProperty<QObject> MenuDefinition::actionsList() {
        return listProperty<MenuDefinition, AbstractActionItem, &MenuDefinition::addAction,
                            &MenuDefinition::actions>(this);
    }

}
