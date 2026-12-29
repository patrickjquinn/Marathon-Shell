#ifndef BB_CASCADES_APPLICATION_H
#define BB_CASCADES_APPLICATION_H

#include <bb/application.h>
#include <bb/cascades/pane.h>

class QQmlContext;
class QQmlEngine;
class QQuickWindow;

// The names of Qt 4's QML classes, for code that spells them.
using QDeclarativeEngine    = QQmlEngine;
using QDeclarativeContext   = QQmlContext;
using QDeclarativeComponent = QQmlComponent;
using QDeclarativeError     = QQmlError;

namespace bb::cascades {

    class Theme;

    class BB_EXPORT ColorTheme : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::VisualStyle::Type style READ style NOTIFY changed)
        Q_PROPERTY(bb::cascades::Color primary READ primary NOTIFY changed)
        Q_PROPERTY(bb::cascades::Color primaryBase READ primary NOTIFY changed)

      public:
        explicit ColorTheme(QObject *parent);
        VisualStyle::Type style() const;
        Color             primary() const;
        Color             primaryBase() const {
            return primary();
        }
      Q_SIGNALS:
        void changed();
    };

    class BB_EXPORT Theme : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::ColorTheme *colorTheme READ colorTheme CONSTANT)
      public:
        explicit Theme(QObject *parent)
            : QObject(parent)
            , m_colors(new ColorTheme(this)) {}
        ColorTheme *colorTheme() const {
            return m_colors;
        }

      private:
        ColorTheme *m_colors;
    };

    class BB_EXPORT ThemeSupport : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::Theme *theme READ theme NOTIFY themeChanged)
      public:
        explicit ThemeSupport(QObject *parent);
        Theme *theme() const {
            return m_theme;
        }
        Q_INVOKABLE void setVisualStyle(bb::cascades::VisualStyle::Type style);
        void             setPrimaryColor(const Color &primary, const Color &primaryBase = {});
        void setVisualStyleAndPrimaryColor(VisualStyle::Type style, const Color &primary,
                                           const Color &primaryBase = {}) {
            setVisualStyle(style);
            setPrimaryColor(primary, primaryBase);
        }
      Q_SIGNALS:
        void themeChanged(bb::cascades::Theme *theme);

      private:
        Theme *m_theme;
    };

    class BB_EXPORT Window : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::ScreenIdleMode::Type screenIdleMode READ screenIdleMode WRITE
                       setScreenIdleMode NOTIFY screenIdleModeChanged)
        Q_PROPERTY(QString groupId READ groupId CONSTANT)
      public:
        explicit Window(QObject *parent);
        // The window Qt Quick draws the app in.
        QQuickWindow *quickWindow() const {
            return m_window;
        }
        ScreenIdleMode::Type screenIdleMode() const {
            return m_idle;
        }
        void    setScreenIdleMode(bb::cascades::ScreenIdleMode::Type mode);
        QString groupId() const;
        void    show();

      Q_SIGNALS:
        void screenIdleModeChanged(bb::cascades::ScreenIdleMode::Type screenIdleMode);

      private:
        QQuickWindow        *m_window;
        ScreenIdleMode::Type m_idle      = ScreenIdleMode::Normal;
        QObject             *m_keepAwake = nullptr;
    };

    class BB_EXPORT AbstractCover : public UIObject {
        Q_OBJECT
      public:
        explicit AbstractCover(QObject *parent = nullptr)
            : UIObject(parent) {}
        // What the cover shows now.
        virtual Control *shown() const = 0;
      Q_SIGNALS:
        void shownChanged();
    };

    // The app's card in the task switcher.
    class BB_EXPORT SceneCover : public AbstractCover {
        Q_OBJECT
        Q_PROPERTY(
            bb::cascades::Control *content READ content WRITE setContent NOTIFY contentChanged)
        Q_CLASSINFO("DefaultProperty", "content")
      public:
        explicit SceneCover(QObject *parent = nullptr)
            : AbstractCover(parent) {}
        Control *content() const {
            return m_content;
        }
        void     setContent(bb::cascades::Control *content);
        Control *shown() const override {
            return m_content;
        }
      Q_SIGNALS:
        void contentChanged(bb::cascades::Control *content);

      private:
        QPointer<Control> m_content;

        BB_BUILDER(SceneCover, UIObject) {
            BB_BUILDER_BODY(UIObject) BB_BUILD(content, Control *, setContent)
        };
        BB_BUILDER_END(SceneCover);
        BB_CREATE(SceneCover)
    };

    BB_ENUM(CoverDetailLevel, High, Medium);

    class BB_EXPORT MultiCoverProperties : public QObject {
        Q_OBJECT
        BB_PROP(bb::cascades::CoverDetailLevel::Type, level, Level, CoverDetailLevel::High);

      public:
        explicit MultiCoverProperties(QObject *parent)
            : QObject(parent) {}
    };

    // Covers of several details; the switcher's cards have room for High.
    class BB_EXPORT MultiCover : public AbstractCover {
        Q_OBJECT
        QML_ATTACHED(MultiCoverProperties)
        Q_PROPERTY(QQmlListProperty<QObject> covers READ coversList CONSTANT)
        Q_CLASSINFO("DefaultProperty", "covers")
      public:
        explicit MultiCover(QObject *parent = nullptr)
            : AbstractCover(parent) {}
        static MultiCoverProperties *qmlAttachedProperties(QObject *object) {
            return new MultiCoverProperties(object);
        }
        QList<SceneCover *> covers() const {
            return m_covers;
        }
        void                      add(SceneCover *cover);
        void                      add(SceneCover *cover, CoverDetailLevel::Type level);
        QQmlListProperty<QObject> coversList();
        Control                  *shown() const override;

      private:
        QList<SceneCover *> m_covers;
    };

    class BB_EXPORT Application : public bb::Application {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::AbstractPane *scene READ scene WRITE setScene NOTIFY sceneChanged)
        Q_PROPERTY(bb::cascades::AbstractCover *cover READ cover WRITE setCover NOTIFY coverChanged)
        Q_PROPERTY(bb::cascades::ThemeSupport *themeSupport READ themeSupport CONSTANT)
        Q_PROPERTY(bb::cascades::Window *mainWindow READ mainWindow CONSTANT)
        Q_PROPERTY(
            bool menuEnabled READ isMenuEnabled WRITE setMenuEnabled NOTIFY menuEnabledChanged)
        Q_PROPERTY(bool autoExit READ isAutoExit WRITE setAutoExit NOTIFY autoExitChanged)

      public:
        Application(int &argc, char **argv);
        ~Application() override;

        static Application *instance();

        AbstractPane       *scene() const;
        Q_INVOKABLE void    setScene(bb::cascades::AbstractPane *scene);
        AbstractCover      *cover() const {
            return m_cover;
        }
        Q_INVOKABLE void setCover(bb::cascades::AbstractCover *cover);
        ThemeSupport    *themeSupport() const {
            return m_themes;
        }
        Window *mainWindow() const {
            return m_window;
        }
        void setMenu(MenuDefinition *menu);
        bool isMenuEnabled() const {
            return m_menuEnabled;
        }
        void             setMenuEnabled(bool enabled);
        Q_INVOKABLE void minimize();
        // The number on the app's icon, which Marathon's home grid does not show.
        void setIconBadge(int badge);

      Q_SIGNALS:
        void sceneChanged(bb::cascades::AbstractPane *scene);
        void coverChanged(bb::cascades::AbstractCover *cover);
        void menuEnabledChanged(bool menuEnabled);
        // In front; as a card in the task switcher; out of sight.
        void fullscreen();
        void thumbnail();
        void invisible();
        void asleep();
        void awake();
        void swipeDown();

      protected:
        void connectNotify(const QMetaMethod &signal) override;

      private:
        void                    showCover();

        ThemeSupport           *m_themes;
        Window                 *m_window;
        QPointer<AbstractCover> m_cover;
        QPointer<QQuickWindow>  m_coverWindow;
        bool                    m_menuEnabled = true;
    };

    // A QML file and the context its objects are made in.
    class BB_EXPORT QmlDocument : public QObject {
        Q_OBJECT
        Q_PROPERTY(bool hasErrors READ hasErrors NOTIFY hasErrorsChanged)
      public:
        class BB_EXPORT Builder {
          public:
            explicit Builder(const QString &source)
                : m_source(source) {}
            Builder &parent(QObject *parent) {
                m_parent = parent;
                return *this;
            }
            Builder &load(bool load) {
                m_load = load;
                return *this;
            }
            operator QmlDocument *() const;

          private:
            QString  m_source;
            QObject *m_parent = nullptr;
            bool     m_load   = true;
        };
        static Builder create(const QString &source = {}) {
            return Builder(source);
        }

        explicit QmlDocument(QObject *parent = nullptr);

        bool                 load(const QString &source);
        bool                 hasErrors() const;
        QList<QQmlError>     errors() const;
        void                 setContextProperty(const QString &name, QObject *object);
        void                 setContextProperty(const QString &name, const QVariant &value);
        QDeclarativeContext *documentContext() const {
            return m_context;
        }
        static QDeclarativeEngine *defaultDeclarativeEngine();

        template <class T>
        T *createRootObject() {
            QObject *root  = createObject();
            T       *typed = qobject_cast<T *>(root);
            if (!typed)
                delete root;
            return typed;
        }

      Q_SIGNALS:
        void hasErrorsChanged(bool hasErrors);

      private:
        QObject       *createObject();
        QQmlContext   *m_context;
        QQmlComponent *m_component = nullptr;
    };

    class BB_EXPORT OrientationSupport : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::SupportedDisplayOrientation::Type supportedDisplayOrientation READ
                       supportedDisplayOrientation WRITE setSupportedDisplayOrientation NOTIFY
                           supportedDisplayOrientationChanged)
        Q_PROPERTY(bb::cascades::UIOrientation::Type orientation READ orientation NOTIFY
                       orientationChanged)
        Q_PROPERTY(bb::cascades::DisplayDirection::Type displayDirection READ displayDirection
                       NOTIFY displayDirectionChanged)
      public:
        static OrientationSupport        *instance();
        SupportedDisplayOrientation::Type supportedDisplayOrientation() const {
            return m_supported;
        }
        void
        setSupportedDisplayOrientation(bb::cascades::SupportedDisplayOrientation::Type orientation);
        UIOrientation::Type    orientation() const;
        DisplayDirection::Type displayDirection() const;
        Q_INVOKABLE bool       requestDisplayDirection(int) {
            return false;
        }

      Q_SIGNALS:
        void supportedDisplayOrientationChanged(bb::cascades::SupportedDisplayOrientation::Type);
        void orientationAboutToChange(bb::cascades::UIOrientation::Type uiOrientation);
        void orientationChanged(bb::cascades::UIOrientation::Type uiOrientation);
        void displayDirectionChanged(bb::cascades::DisplayDirection::Type displayDirection);
        void rotationCompleted();

      private:
        OrientationSupport();
        SupportedDisplayOrientation::Type m_supported = SupportedDisplayOrientation::All;
        UIOrientation::Type               m_last;
    };

    class BB_EXPORT OrientationHandler : public BaseObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::UIOrientation::Type orientation READ orientation NOTIFY
                       orientationChanged)
      public:
        explicit OrientationHandler(QObject *parent = nullptr);
        UIOrientation::Type orientation() const {
            return OrientationSupport::instance()->orientation();
        }
      Q_SIGNALS:
        void orientationAboutToChange(bb::cascades::UIOrientation::Type uiOrientation);
        void uiOrientationChanging(bb::cascades::UIOrientation::Type uiOrientation);
        void orientationChanged(bb::cascades::UIOrientation::Type uiOrientation);
    };

    // Tells of a change of the phone's language, for the app's translator.
    class BB_EXPORT LocaleHandler : public QObject {
        Q_OBJECT
      public:
        explicit LocaleHandler(QObject *parent = nullptr);
        QLocale locale() const {
            return QLocale();
        }

      protected:
        bool eventFilter(QObject *watched, QEvent *event) override;

      Q_SIGNALS:
        void systemLanguageChanged();
        void localeOrRegionChanged();
        void measurementSystemChanged();
    };

}

QML_DECLARE_TYPEINFO(bb::cascades::MultiCover, QML_HAS_ATTACHED_PROPERTIES)

#endif
