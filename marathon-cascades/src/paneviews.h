#pragma once

#include <bb/cascades/pane.h>

class QVariantAnimation;

namespace bb::cascades {

    class ListView;

    // The bar at the foot of a page: back or tabs, actions, the signature
    // action and the button of the overflow menu.
    class ActionBarView : public SkinnedControl {
        Q_OBJECT
        Q_PROPERTY(QVariantList actions READ actions NOTIFY rebuilt)
        Q_PROPERTY(QObject *signature READ signature NOTIFY rebuilt)
        Q_PROPERTY(bool hasMenu READ hasMenu NOTIFY rebuilt)
        Q_PROPERTY(bool hasBack READ hasBack NOTIFY rebuilt)
        Q_PROPERTY(QObject *backAction READ backAction NOTIFY rebuilt)
        Q_PROPERTY(QObject *activeTab READ activeTab NOTIFY rebuilt)
        Q_PROPERTY(QVariantList tabs READ tabs NOTIFY rebuilt)
        Q_PROPERTY(bb::cascades::MultiSelectHandler *selecting READ selecting NOTIFY rebuilt)

      public:
        explicit ActionBarView(Page *page);

        // Sorts the page's actions into the bar for its width.
        void rebuild(qreal width);
        // Whether the bar has anything to show.
        bool         isNeeded() const;
        QVariantList actions() const {
            return m_actions;
        }
        QObject *signature() const {
            return m_signature;
        }
        bool hasMenu() const {
            return !m_overflow.isEmpty() || m_appMenu;
        }
        bool hasBack() const {
            return m_navigation;
        }
        QObject            *backAction() const;
        QObject            *activeTab() const;
        QVariantList        tabs() const;
        MultiSelectHandler *selecting() const {
            return m_selecting;
        }
        void             setSelecting(MultiSelectHandler *handler);

        Q_INVOKABLE void trigger(QObject *action);
        Q_INVOKABLE void goBack();
        Q_INVOKABLE void openMenu();
        Q_INVOKABLE void openTabs();
        Q_INVOKABLE void pickTab(QObject *tab);
        Q_INVOKABLE void stopSelecting();

      Q_SIGNALS:
        void rebuilt();

      private:
        Page                        *m_page;
        QVariantList                 m_actions, m_overflow;
        QPointer<QObject>            m_signature;
        bool                         m_appMenu = false;
        QPointer<NavigationPane>     m_navigation;
        QPointer<TabbedPane>         m_tabbed;
        QPointer<MultiSelectHandler> m_selecting;
    };

    // A title bar: its title, its actions, its segments or its own content.
    class TitleBarView : public SkinnedControl {
        Q_OBJECT
      public:
        explicit TitleBarView(TitleBar *bar);

      protected:
        QSizeF contentSize(const QSizeF &available) override;
        void   arrange(const QSizeF &size) override;

      private:
        Control  *inner() const;
        void      adopt();
        TitleBar *m_bar;
    };

    class PageView : public Control {
        Q_OBJECT
      public:
        void           setPage(Page *page);
        ActionBarView *actionBar() const {
            return m_actionBar;
        }

      protected:
        void arrange(const QSizeF &size) override;

      private:
        Page          *m_page      = nullptr;
        ActionBarView *m_actionBar = nullptr;
    };

    class NavigationView : public Control {
        Q_OBJECT
      public:
        NavigationView();
        void setPane(NavigationPane *pane) {
            m_pane = pane;
        }
        // Slides from one page to another; back is the way a pop goes.
        void show(Page *from, Page *to, bool back, std::function<void()> ended);
        void settle();

      protected:
        void arrange(const QSizeF &size) override;

      private:
        void                        progress(qreal amount);
        void                        follow(TouchEvent *event);

        NavigationPane             *m_pane = nullptr;
        QPointer<Page>              m_upper, m_lower;
        QPointer<QVariantAnimation> m_running;
        std::function<void()>       m_ended;
        bool                        m_peeking = false;
        qreal                       m_from    = -1;
    };

    class TabbedView : public Control {
        Q_OBJECT
      public:
        QPointer<Control> shown;

      protected:
        void arrange(const QSizeF &size) override;
    };

}
