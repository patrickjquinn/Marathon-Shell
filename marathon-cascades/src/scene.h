#pragma once

#include <bb/cascades/pane.h>

class QQuickWindow;

namespace bb::cascades {

    class Input;

    // A drawer of actions or tabs over the scene.
    class Drawer : public QObject {
        Q_OBJECT
        Q_PROPERTY(QString title MEMBER title CONSTANT)
        Q_PROPERTY(QString subtitle MEMBER subtitle CONSTANT)
        Q_PROPERTY(QVariantList items MEMBER items CONSTANT)
        // Below a line: the app's own menu.
        Q_PROPERTY(QVariantList more MEMBER more CONSTANT)
        Q_PROPERTY(QObject *current MEMBER current CONSTANT)
        Q_PROPERTY(bool left MEMBER left CONSTANT)

      public:
        QString          title, subtitle;
        QVariantList     items, more;
        QObject         *current = nullptr;
        bool             left    = false;
        Q_INVOKABLE void pick(QObject *action);
        Q_INVOKABLE void dismiss();
      Q_SIGNALS:
        void picked(QObject *action);
        void dismissed();
    };

    // The contents of the app's window: its pane, the sheets over it, and the
    // menus, dialogs and toasts over those.
    class Scene : public QObject {
        Q_OBJECT
      public:
        explicit Scene(QQuickWindow *window);

        static Scene *instance();

        QQuickWindow *window() const {
            return m_window;
        }
        AbstractPane *pane() const {
            return m_pane;
        }
        void setPane(AbstractPane *pane);
        void setMenu(MenuDefinition *menu) {
            m_menu = menu;
        }
        MenuDefinition *menu() const;
        void            setMenuEnabled(bool enabled) {
            m_menuEnabled = enabled;
        }

        void open(Sheet *sheet);
        void close(Sheet *sheet);

        // Puts an item over everything, the size of the window. Back, or the
        // item's own `dismissed`, runs `dismiss`; a null one lets back through.
        void addOverlay(QQuickItem *item, std::function<void()> dismiss);
        void removeOverlay(QQuickItem *item);

        void openDrawer(Drawer *drawer);
        void openContextMenu(Control *control);
        // One step back: an overlay, a page, a sheet. False when there is none.
        bool goBack();
        bool handleKey(QKeyEvent *event);

        // The pane in front: the scene's, or the topmost sheet's.
        AbstractPane *front() const;

      private:
        class Layers;
        class KeySink;
        struct Overlay {
            QPointer<QQuickItem>  item;
            std::function<void()> dismiss;
            QPointer<QQuickItem>  focus;
        };

        QList<AbstractShortcut *> activeShortcuts() const;

        QQuickWindow             *m_window;
        KeySink                  *m_sink;
        Layers                   *m_layers;
        Input                    *m_input;
        QPointer<AbstractPane>    m_pane;
        QPointer<MenuDefinition>  m_menu;
        bool                      m_menuEnabled = true;
        QList<QPointer<Sheet>>    m_sheets;
        QList<Overlay>            m_overlays;
    };

}
