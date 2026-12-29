#ifndef BB_CASCADES_ACTION_H
#define BB_CASCADES_ACTION_H

#include <bb/cascades/event.h>
#include <QtQml/qqml.h>

namespace bb::cascades {

    class ListView;

    class BB_EXPORT AbstractActionItem : public UIObject {
        Q_OBJECT
        BB_PROP(QString, title, Title, {});
        BB_PROP(bool, enabled, Enabled, true);
        Q_PROPERTY(QQmlListProperty<QObject> shortcuts READ shortcutsList CONSTANT)

      public:
        explicit AbstractActionItem(QObject *parent = nullptr)
            : UIObject(parent) {}

        bool isEnabled() const {
            return enabled();
        }
        QList<AbstractShortcut *> shortcuts() const {
            return m_shortcuts;
        }
        void                      addShortcut(AbstractShortcut *shortcut);
        QQmlListProperty<QObject> shortcutsList();
        // Runs the action, if it is enabled.
        Q_INVOKABLE virtual void trigger();

      Q_SIGNALS:
        void triggered();

      private:
        QList<AbstractShortcut *> m_shortcuts;

        BB_BUILDER(AbstractActionItem, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(title, const QString &, setTitle)
                BB_BUILD(enabled, bool, setEnabled)
                    BB_BUILD(addShortcut, AbstractShortcut *, addShortcut)
                        BB_BUILD(shortcut, AbstractShortcut *, addShortcut)
                            BB_BUILD_SIGNAL(onTriggered, triggered())
        };
    };

    class BB_EXPORT ActionItem : public AbstractActionItem {
        Q_OBJECT
        BB_PROP(QUrl, imageSource, ImageSource, {});
        BB_PROP(QVariant, image, ImageVariant, {});

      public:
        explicit ActionItem(QObject *parent = nullptr)
            : AbstractActionItem(parent) {}
        void setImage(const Image &image);

        BB_BUILDER(ActionItem, AbstractActionItem) {
            BB_BUILDER_BODY(AbstractActionItem) BB_BUILD(imageSource, const QUrl &, setImageSource)
                BB_BUILD(image, const Image &, setImage)
        };
        BB_BUILDER_END(ActionItem);
        BB_CREATE(ActionItem)
    };

    // Shown last and in the colour of a warning.
    class BB_EXPORT DeleteActionItem : public ActionItem {
        Q_OBJECT
      public:
        explicit DeleteActionItem(QObject *parent = nullptr);

        BB_BUILDER(DeleteActionItem, ActionItem) { BB_BUILDER_BODY(ActionItem) };
        BB_BUILDER_END(DeleteActionItem);
        BB_CREATE(DeleteActionItem)
    };

    class BB_EXPORT SettingsActionItem : public ActionItem {
        Q_OBJECT
      public:
        explicit SettingsActionItem(QObject *parent = nullptr);

        BB_BUILDER(SettingsActionItem, ActionItem) { BB_BUILDER_BODY(ActionItem) };
        BB_BUILDER_END(SettingsActionItem);
        BB_CREATE(SettingsActionItem)
    };

    class BB_EXPORT HelpActionItem : public ActionItem {
        Q_OBJECT
      public:
        explicit HelpActionItem(QObject *parent = nullptr);

        BB_BUILDER(HelpActionItem, ActionItem) { BB_BUILDER_BODY(ActionItem) };
        BB_BUILDER_END(HelpActionItem);
        BB_CREATE(HelpActionItem)
    };

    // The bar shown while several list items are chosen.
    class BB_EXPORT MultiSelectHandler : public UIObject {
        Q_OBJECT
        BB_PROP(bool, active, Active, false);
        BB_PROP(QString, status, Status, {});
        Q_PROPERTY(QQmlListProperty<QObject> actions READ actionsList CONSTANT)
        Q_CLASSINFO("DefaultProperty", "actions")

      public:
        explicit MultiSelectHandler(QObject *parent = nullptr);
        bool isActive() const {
            return active();
        }
        QList<AbstractActionItem *> actions() const {
            return m_actions;
        }
        void                      addAction(AbstractActionItem *action);
        QQmlListProperty<QObject> actionsList();
        void                      cancel();

      Q_SIGNALS:
        void canceled();

      private:
        QList<AbstractActionItem *> m_actions;
    };

    class BB_EXPORT MultiSelectActionItem : public ActionItem {
        Q_OBJECT
        BB_OBJECT_PROP(bb::cascades::MultiSelectHandler, multiSelectHandler, MultiSelectHandler);

      public:
        explicit MultiSelectActionItem(QObject *parent = nullptr);
        void trigger() override;

        BB_BUILDER(MultiSelectActionItem, ActionItem) {
            BB_BUILDER_BODY(ActionItem)
                BB_BUILD(handler, MultiSelectHandler *, setMultiSelectHandler)
        };
        BB_BUILDER_END(MultiSelectActionItem);
        BB_CREATE(MultiSelectActionItem)
    };

    // The actions of a long press, under a title.
    class BB_EXPORT ActionSet : public UIObject {
        Q_OBJECT
        BB_PROP(QString, title, Title, {});
        BB_PROP(QString, subtitle, Subtitle, {});
        Q_PROPERTY(QQmlListProperty<QObject> actions READ actionsList CONSTANT)
        Q_CLASSINFO("DefaultProperty", "actions")

      public:
        explicit ActionSet(QObject *parent = nullptr)
            : UIObject(parent) {}
        QList<AbstractActionItem *> actions() const {
            return m_actions;
        }
        Q_INVOKABLE void add(bb::cascades::AbstractActionItem *action);
        Q_INVOKABLE void insert(int index, bb::cascades::AbstractActionItem *action);
        Q_INVOKABLE bool remove(bb::cascades::AbstractActionItem *action);
        Q_INVOKABLE void removeAll();
        Q_INVOKABLE int  count() const {
            return m_actions.size();
        }
        Q_INVOKABLE bb::cascades::AbstractActionItem *at(int index) const {
            return m_actions.value(index);
        }
        QQmlListProperty<QObject> actionsList();

      private:
        QList<AbstractActionItem *> m_actions;

        BB_BUILDER(ActionSet, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(title, const QString &, setTitle)
                BB_BUILD(subtitle, const QString &, setSubtitle)
                    BB_BUILD(add, AbstractActionItem *, add)
        };
        BB_BUILDER_END(ActionSet);
        BB_CREATE(ActionSet)
    };

    class BB_EXPORT ContextMenuHandler : public UIObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::ContextMenuVisualState::Type visualState READ visualState NOTIFY
                       visualStateChanged)

      public:
        explicit ContextMenuHandler(QObject *parent = nullptr)
            : UIObject(parent) {}
        ContextMenuVisualState::Type visualState() const {
            return m_state;
        }
        void setVisualState(ContextMenuVisualState::Type state);

      Q_SIGNALS:
        void populating(bb::cascades::ContextMenuHandler *handler);
        void visualStateChanged(bb::cascades::ContextMenuVisualState::Type newVisualState);

      private:
        ContextMenuVisualState::Type m_state = ContextMenuVisualState::Hidden;

        BB_BUILDER(ContextMenuHandler, UIObject) { BB_BUILDER_BODY(UIObject) };
        BB_BUILDER_END(ContextMenuHandler);
        BB_CREATE(ContextMenuHandler)
    };

    class BB_EXPORT ActionBarProperties : public QObject {
        Q_OBJECT
        BB_PROP(bb::cascades::ActionBarPlacement::Type, placement, Placement,
                ActionBarPlacement::Default);

      public:
        explicit ActionBarProperties(QObject *parent)
            : QObject(parent) {}
    };

    // The attached ActionBar.placement of an action.
    class BB_EXPORT ActionBar : public QObject {
        Q_OBJECT
        QML_ATTACHED(ActionBarProperties)
      public:
        static ActionBarProperties     *qmlAttachedProperties(QObject *object);
        static ActionBarPlacement::Type placement(const QObject *action);
        static void setPlacement(QObject *action, ActionBarPlacement::Type placement);
    };

    // The app's own menu: settings, help and a few more actions.
    class BB_EXPORT MenuDefinition : public UIObject {
        Q_OBJECT
        BB_OBJECT_PROP(bb::cascades::AbstractActionItem, settingsAction, SettingsAction);
        BB_OBJECT_PROP(bb::cascades::AbstractActionItem, helpAction, HelpAction);
        Q_PROPERTY(QQmlListProperty<QObject> actions READ actionsList CONSTANT)

      public:
        explicit MenuDefinition(QObject *parent = nullptr)
            : UIObject(parent) {}
        QList<AbstractActionItem *> actions() const {
            return m_actions;
        }
        Q_INVOKABLE void          addAction(bb::cascades::AbstractActionItem *action);
        Q_INVOKABLE void          removeAction(bb::cascades::AbstractActionItem *action);
        QQmlListProperty<QObject> actionsList();

      private:
        QList<AbstractActionItem *> m_actions;
    };

    class BB_EXPORT MenuProperties : public QObject {
        Q_OBJECT
        BB_OBJECT_PROP(bb::cascades::MenuDefinition, definition, Definition);

      public:
        explicit MenuProperties(QObject *parent)
            : QObject(parent) {}
    };

    class BB_EXPORT Menu : public MenuDefinition {
        Q_OBJECT
        QML_ATTACHED(MenuProperties)
      public:
        explicit Menu(QObject *parent = nullptr)
            : MenuDefinition(parent) {}
        static MenuProperties *qmlAttachedProperties(QObject *object) {
            return new MenuProperties(object);
        }

        BB_BUILDER(Menu, MenuDefinition) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(settings, AbstractActionItem *, setSettingsAction)
                BB_BUILD(help, AbstractActionItem *, setHelpAction)
                    BB_BUILD(addAction, AbstractActionItem *, addAction)
        };
        BB_BUILDER_END(Menu);
        BB_CREATE(Menu)
    };

}

QML_DECLARE_TYPEINFO(bb::cascades::ActionBar, QML_HAS_ATTACHED_PROPERTIES)
QML_DECLARE_TYPEINFO(bb::cascades::Menu, QML_HAS_ATTACHED_PROPERTIES)

#endif
