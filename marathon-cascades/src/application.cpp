#include <bb/cascades/application.h>
#include "node.h"
#include "runtime.h"
#include "scene.h"
#include "style.h"

#include <QDir>
#include <QEvent>
#include <QFileInfo>
#include <QLoggingCategory>
#include <QMetaMethod>
#include <QQuickItem>
#include <QQuickWindow>
#include <QScreen>
#include <QSettings>
#include <QStandardPaths>
#include <QXmlStreamReader>

namespace bb {

    namespace {
        struct Descriptor {
            QString id, title, version, author;
        };

        // The descriptor BlackBerry 10 packages are made from, kept with the
        // app's files.
        const Descriptor &descriptor() {
            static const Descriptor read = [] {
                Descriptor d;
                QString    build;
                QFile file(cascades::Runtime::appDir() + QStringLiteral("/bar-descriptor.xml"));
                if (file.open(QIODevice::ReadOnly)) {
                    QXmlStreamReader xml(&file);
                    while (!xml.atEnd()) {
                        if (xml.readNext() != QXmlStreamReader::StartElement)
                            continue;
                        const QStringView name = xml.name();
                        if (name == u"id")
                            d.id = xml.readElementText();
                        else if (name == u"name" && d.title.isEmpty())
                            d.title = xml.readElementText(QXmlStreamReader::IncludeChildElements)
                                          .trimmed();
                        else if (name == u"versionNumber")
                            d.version = xml.readElementText();
                        else if (name == u"buildId")
                            build = xml.readElementText();
                        else if (name == u"author")
                            d.author = xml.readElementText();
                    }
                }
                if (!build.isEmpty())
                    d.version += u'.' + build;
                const QString program =
                    QFileInfo(QCoreApplication::applicationFilePath()).fileName();
                if (d.id.isEmpty())
                    d.id = program;
                if (d.title.isEmpty())
                    d.title = program;
                return d;
            }();
            return read;
        }
    }

    Application::Application(int &argc, char **argv)
        : QGuiApplication(argc, argv) {}

    void Application::requestExit() {
        if (m_autoExit || m_leaving) {
            quit();
            return;
        }
        m_leaving = true;
        Q_EMIT manualExit();
    }

    void Application::setAutoExit(bool autoExit) {
        if (m_autoExit == autoExit)
            return;
        m_autoExit = autoExit;
        Q_EMIT autoExitChanged(autoExit);
    }

    void Application::extendTerminationTimeout(int) {
        cascades::Runtime::unsupported("Application::extendTerminationTimeout");
    }

    void Application::setState(ProcessState::Type state) {
        if (m_state == state)
            return;
        m_state = state;
        Q_EMIT processStateChanged(state);
    }

    bool Application::event(QEvent *event) {
        if (event->type() == QEvent::Quit && !m_autoExit && !m_leaving) {
            // The app saves what it has to, then quits.
            m_leaving = true;
            Q_EMIT manualExit();
            event->ignore();
            return true;
        }
        if (event->type() == QEvent::ApplicationStateChange)
            setState(applicationState() == Qt::ApplicationActive ? ProcessState::Foreground :
                                                                   ProcessState::Background);
        return QGuiApplication::event(event);
    }

    ApplicationInfo::ApplicationInfo(QObject *parent)
        : QObject(parent)
        , m_title(descriptor().title)
        , m_version(descriptor().version)
        , m_id(descriptor().id)
        , m_author(descriptor().author) {}

}

namespace bb::cascades {

    ColorTheme::ColorTheme(QObject *parent)
        : QObject(parent) {
        connect(Style::instance(), &Style::changed, this, &ColorTheme::changed);
    }

    VisualStyle::Type ColorTheme::style() const {
        return Style::instance()->dark() ? VisualStyle::Dark : VisualStyle::Bright;
    }

    Color ColorTheme::primary() const {
        return Style::instance()->accent();
    }

    ThemeSupport::ThemeSupport(QObject *parent)
        : QObject(parent)
        , m_theme(new Theme(this)) {
        connect(Style::instance(), &Style::changed, this, [this] { Q_EMIT themeChanged(m_theme); });
    }

    void ThemeSupport::setVisualStyle(VisualStyle::Type style) {
        Style::instance()->chooseDark(style == VisualStyle::Dark);
    }

    void ThemeSupport::setPrimaryColor(const Color &primary, const Color &) {
        Style::instance()->choosePrimary(primary.toQColor());
    }

    Window::Window(QObject *parent)
        : QObject(parent)
        , m_window(new QQuickWindow) {
        m_window->setTitle(bb::ApplicationInfo().title());
        new Scene(m_window);
    }

    void Window::show() {
        if (m_window->isVisible())
            return;
        const QStringList size = qEnvironmentVariable("CASCADES_SIZE").split(u'x');
        if (size.size() == 2)
            m_window->resize(size[0].toInt(), size[1].toInt());
        else if (qEnvironmentVariableIsSet("MARATHON_SHELL_PID") ||
                 qEnvironmentVariableIsSet("KEEL_SHELL") ||
                 m_window->screen()->size().width() < 1100) {
            m_window->showMaximized();
            return;
        } else {
            m_window->resize(540, 960);
        }
        m_window->show();
    }

    QString Window::groupId() const {
        return bb::ApplicationInfo().id();
    }

    void Window::setScreenIdleMode(ScreenIdleMode::Type mode) {
        if (m_idle == mode)
            return;
        m_idle = mode;
        if (!m_keepAwake) {
            QQmlComponent component(Runtime::engine());
            component.setData("import Nemo.KeepAlive 1.2\nDisplayBlanking {}", QUrl());
            m_keepAwake = component.isReady() ? component.create() : nullptr;
            if (m_keepAwake)
                m_keepAwake->setParent(this);
            else
                Runtime::unsupported("Window::screenIdleMode without Keel's Nemo.KeepAlive");
        }
        if (m_keepAwake)
            m_keepAwake->setProperty("preventBlanking", mode == ScreenIdleMode::KeepAwake);
        Q_EMIT screenIdleModeChanged(mode);
    }

    void SceneCover::setContent(Control *content) {
        if (m_content == content)
            return;
        m_content = content;
        if (content)
            content->setParent(this);
        Q_EMIT contentChanged(content);
        Q_EMIT shownChanged();
    }

    void MultiCover::add(SceneCover *cover) {
        cover->setParent(this);
        m_covers << cover;
        Q_EMIT shownChanged();
    }

    void MultiCover::add(SceneCover *cover, CoverDetailLevel::Type level) {
        qobject_cast<MultiCoverProperties *>(qmlAttachedPropertiesObject<MultiCover>(cover, true))
            ->setLevel(level);
        add(cover);
    }

    QQmlListProperty<QObject> MultiCover::coversList() {
        return listProperty<MultiCover, SceneCover, &MultiCover::add, &MultiCover::covers>(this);
    }

    Control *MultiCover::shown() const {
        for (SceneCover *cover : m_covers) {
            const auto *properties = qobject_cast<MultiCoverProperties *>(
                qmlAttachedPropertiesObject<MultiCover>(cover, false));
            if (!properties || properties->level() == CoverDetailLevel::High)
                return cover->content();
        }
        return m_covers.isEmpty() ? nullptr : m_covers.first()->content();
    }

    namespace {
        // The working directory and home of a BlackBerry 10 app: app/native,
        // data, and shared/ with the user's own folders.
        void enterSandbox() {
            const QString id   = bb::ApplicationInfo().id();
            const QString home = QDir::homePath();
            for (const auto &[variable, usual] : {std::pair("XDG_CONFIG_HOME", "/.config"),
                                                  std::pair("XDG_DATA_HOME", "/.local/share"),
                                                  std::pair("XDG_CACHE_HOME", "/.cache"),
                                                  std::pair("XDG_STATE_HOME", "/.local/state")})
                if (!qEnvironmentVariableIsSet(variable))
                    qputenv(variable, (home + QLatin1String(usual)).toUtf8());
            const QDir root(qEnvironmentVariable(
                "CASCADES_HOME",
                QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + u'/' +
                    id.section(u'.', 0, -2) + u'/' + id.section(u'.', -1)));
            const auto link = [&root](const QString &target, const QString &name) {
                const QString path = root.filePath(name);
                if (QFile::symLinkTarget(path) == target)
                    return;
                QFile::remove(path);
                if (!QFile::link(target, path))
                    qCWarning(lcCascades).noquote() << "cannot link" << path << "to" << target;
            };
            if (!root.mkpath(QStringLiteral("data")) || !root.mkpath(QStringLiteral("shared")) ||
                !root.mkpath(QStringLiteral("app")) || !root.mkpath(QStringLiteral("tmp"))) {
                qCWarning(lcCascades).noquote() << "cannot make the app's directory" << root.path();
                return;
            }
            link(Runtime::appDir(), QStringLiteral("app/native"));
            for (const auto &[name, place] :
                 {std::pair("documents", QStandardPaths::DocumentsLocation),
                  std::pair("photos", QStandardPaths::PicturesLocation),
                  std::pair("camera", QStandardPaths::PicturesLocation),
                  std::pair("music", QStandardPaths::MusicLocation),
                  std::pair("videos", QStandardPaths::MoviesLocation),
                  std::pair("downloads", QStandardPaths::DownloadLocation),
                  std::pair("misc", QStandardPaths::DocumentsLocation)})
                link(QStandardPaths::writableLocation(place),
                     QStringLiteral("shared/") + QLatin1String(name));
            QDir::setCurrent(root.path());
            // With the app's data, as there: a sandbox keeps nothing else.
            QSettings::setPath(QSettings::NativeFormat, QSettings::UserScope,
                               root.filePath(QStringLiteral("data/Settings")));
            qputenv("HOME", root.filePath(QStringLiteral("data")).toUtf8());
        }

        class CoverView : public Control {
          public:
            QPointer<Control> content;

          protected:
            void arrange(const QSizeF &size) override {
                if (content)
                    content->setFrame({{0, 0}, size});
            }
        };
    }

    Application::Application(int &argc, char **argv)
        : bb::Application(argc, argv) {
        // Cascades' handlers take their parameters by injection, by design.
        QLoggingCategory::setFilterRules(QStringLiteral("qt.qml.context.warning=false"));
        const bb::ApplicationInfo info;
        setDesktopFileName(info.id());
        setApplicationName(info.id().section(u'.', -1));
        setApplicationVersion(info.version());
        enterSandbox();
        m_themes = new ThemeSupport(this);
        m_window = new Window(this);
        connect(this, &QGuiApplication::applicationStateChanged, this,
                [this](Qt::ApplicationState state) {
                    switch (state) {
                        case Qt::ApplicationActive: Q_EMIT fullscreen(); break;
                        case Qt::ApplicationInactive: Q_EMIT thumbnail(); break;
                        case Qt::ApplicationHidden:
                        case Qt::ApplicationSuspended: Q_EMIT invisible(); break;
                    }
                });
    }

    Application::~Application() {
        delete m_coverWindow;
        // Its items go while the engine they were made in is there.
        delete m_window->quickWindow();
    }

    Application *Application::instance() {
        return static_cast<Application *>(QCoreApplication::instance());
    }

    AbstractPane *Application::scene() const {
        return Scene::instance()->pane();
    }

    void Application::setScene(AbstractPane *scene) {
        Scene::instance()->setPane(scene);
        Q_EMIT sceneChanged(scene);
        if (scene)
            m_window->show();
    }

    void Application::setMenu(MenuDefinition *menu) {
        menu->setParent(this);
        Scene::instance()->setMenu(menu);
    }

    void Application::setMenuEnabled(bool enabled) {
        if (m_menuEnabled == enabled)
            return;
        m_menuEnabled = enabled;
        Scene::instance()->setMenuEnabled(enabled);
        Q_EMIT menuEnabledChanged(enabled);
    }

    void Application::minimize() {
        m_window->quickWindow()->showMinimized();
    }

    void Application::setIconBadge(int) {
        Runtime::unsupported("Application::setIconBadge");
    }

    void Application::setCover(AbstractCover *cover) {
        if (m_cover == cover)
            return;
        m_cover = cover;
        if (cover) {
            if (!cover->parent())
                cover->setParent(this);
            connect(cover, &AbstractCover::shownChanged, this, &Application::showCover);
        }
        showCover();
        Q_EMIT coverChanged(cover);
    }

    void Application::showCover() {
        // Only a shell that puts covers on its cards takes the second window.
        const QString title = qEnvironmentVariable("KEEL_SHELL_COVER_TITLE");
        if (title.isEmpty() || qEnvironmentVariable("KEEL_SHELL_COVER_ENABLED") == u"0" ||
            !m_cover || !m_cover->shown())
            return;
        delete m_coverWindow;
        m_coverWindow = new QQuickWindow;
        // A picture on the card: the keyboard stays with the app.
        m_coverWindow->setFlags(Qt::WindowDoesNotAcceptFocus | Qt::WindowTransparentForInput);
        m_coverWindow->setTitle(title + u':' + bb::ApplicationInfo().title());
        m_coverWindow->setColor(Style::instance()->background());
        auto *view = new CoverView;
        view->setParent(m_coverWindow);
        view->content = m_cover->shown();
        view->content->item()->setParentItem(view->item());
        view->item()->setParentItem(m_coverWindow->contentItem());
        m_coverWindow->resize(Style::instance()->coverSize());
        // The shell sizes the window to its card.
        QQuickItem *root = m_coverWindow->contentItem();
        const auto  fill = [view, root] { view->item()->setSize(root->size()); };
        connect(root, &QQuickItem::widthChanged, view, fill);
        connect(root, &QQuickItem::heightChanged, view, fill);
        fill();
        m_coverWindow->show();
    }

    void Application::connectNotify(const QMetaMethod &signal) {
        if (signal == QMetaMethod::fromSignal(&Application::asleep) ||
            signal == QMetaMethod::fromSignal(&Application::awake))
            Runtime::unsupported(
                "Application::asleep and awake (thumbnail comes when the phone locks)");
        else if (signal == QMetaMethod::fromSignal(&Application::swipeDown))
            Runtime::unsupported("Application::swipeDown");
        bb::Application::connectNotify(signal);
    }

    // --- QML documents ---

    QmlDocument::Builder::operator QmlDocument *() const {
        auto *document = new QmlDocument(m_parent);
        if (m_load && !m_source.isEmpty())
            document->load(m_source);
        return document;
    }

    QmlDocument::QmlDocument(QObject *parent)
        : QObject(parent)
        , m_context(new QQmlContext(Runtime::engine()->rootContext(), this)) {}

    bool QmlDocument::load(const QString &source) {
        delete m_component;
        m_component = new QQmlComponent(Runtime::engine(), Runtime::resolve(QUrl(source)),
                                        QQmlComponent::PreferSynchronous, this);
        for (const QQmlError &error : m_component->errors())
            qCWarning(lcCascades).noquote() << error.toString();
        Q_EMIT hasErrorsChanged(hasErrors());
        return !hasErrors();
    }

    bool QmlDocument::hasErrors() const {
        return !m_component || m_component->isError();
    }

    QList<QQmlError> QmlDocument::errors() const {
        return m_component ? m_component->errors() : QList<QQmlError>();
    }

    void QmlDocument::setContextProperty(const QString &name, QObject *object) {
        m_context->setContextProperty(name, object);
    }

    void QmlDocument::setContextProperty(const QString &name, const QVariant &value) {
        m_context->setContextProperty(name, value);
    }

    QDeclarativeEngine *QmlDocument::defaultDeclarativeEngine() {
        return Runtime::engine();
    }

    QObject *QmlDocument::createObject() {
        if (hasErrors())
            return nullptr;
        QObject *object = m_component->create(m_context);
        if (!object)
            for (const QQmlError &error : m_component->errors())
                qCWarning(lcCascades).noquote() << error.toString();
        return object;
    }

    // --- Orientation and locale ---

    OrientationSupport *OrientationSupport::instance() {
        static auto *support = new OrientationSupport;
        return support;
    }

    OrientationSupport::OrientationSupport()
        : QObject(qApp)
        , m_last(orientation()) {
        QQuickWindow *window = Scene::instance()->window();
        const auto    turned = [this] {
            const auto now = orientation();
            if (std::exchange(m_last, now) == now)
                return;
            Q_EMIT orientationAboutToChange(now);
            Q_EMIT orientationChanged(now);
            Q_EMIT displayDirectionChanged(displayDirection());
            Q_EMIT rotationCompleted();
        };
        connect(window, &QWindow::widthChanged, this, turned);
        connect(window, &QWindow::heightChanged, this, turned);
    }

    UIOrientation::Type OrientationSupport::orientation() const {
        const QSize size = Scene::instance()->window()->size();
        return size.width() > size.height() ? UIOrientation::Landscape : UIOrientation::Portrait;
    }

    DisplayDirection::Type OrientationSupport::displayDirection() const {
        const QScreen *screen = Scene::instance()->window()->screen();
        return DisplayDirection::Type(
            (360 - screen->angleBetween(screen->nativeOrientation(), screen->orientation())) % 360);
    }

    void OrientationSupport::setSupportedDisplayOrientation(
        SupportedDisplayOrientation::Type orientation) {
        m_supported = orientation;
        // The shell turns its apps by what their windows report.
        Scene::instance()->window()->reportContentOrientationChange(
            orientation == SupportedDisplayOrientation::DisplayPortrait ? Qt::PortraitOrientation :
                orientation == SupportedDisplayOrientation::DisplayLandscape ?
                                                                          Qt::LandscapeOrientation :
                                                                          Qt::PrimaryOrientation);
        Q_EMIT supportedDisplayOrientationChanged(orientation);
    }

    OrientationHandler::OrientationHandler(QObject *parent)
        : BaseObject(parent) {
        const auto *support = OrientationSupport::instance();
        connect(support, &OrientationSupport::orientationAboutToChange, this,
                &OrientationHandler::orientationAboutToChange);
        connect(support, &OrientationSupport::orientationAboutToChange, this,
                &OrientationHandler::uiOrientationChanging);
        connect(support, &OrientationSupport::orientationChanged, this,
                &OrientationHandler::orientationChanged);
    }

    LocaleHandler::LocaleHandler(QObject *parent)
        : QObject(parent) {
        qApp->installEventFilter(this);
    }

    bool LocaleHandler::eventFilter(QObject *watched, QEvent *event) {
        if (watched == qApp && event->type() == QEvent::LocaleChange) {
            Q_EMIT systemLanguageChanged();
            Q_EMIT localeOrRegionChanged();
        }
        return QObject::eventFilter(watched, event);
    }

}
