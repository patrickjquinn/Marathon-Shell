#include "runtime.h"
#include <bb/cascades/object.h>

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QQmlComponent>
#include <QRegularExpression>
#include <QScreen>

#include "style.h"

Q_LOGGING_CATEGORY(lcCascades, "marathon.cascades")

namespace bb::cascades {

    namespace {
        class Assets : public QQmlAbstractUrlInterceptor {
          public:
            QUrl intercept(const QUrl &url, DataType) override {
                return url.scheme() == u"asset" ? Runtime::resolve(url) : url;
            }
        };

        // The variants BlackBerry 10 picks a file from: by screen, then by theme.
        QStringList variants() {
            const QSize       screen = QGuiApplication::primaryScreen()->size();
            const bool        square = screen.width() * 10 > screen.height() * 8;
            const QStringList sizes  = square ?
                QStringList{QStringLiteral("1440x1440"), QStringLiteral("720x720")} :
                QStringList{QStringLiteral("720x1280"), QStringLiteral("768x1280")};
            const QString     theme =
                Style::instance()->dark() ? QStringLiteral("dark") : QStringLiteral("bright");
            QStringList out;
            // "mindw80h120du": for screens of at least so many design units.
            static const QStringList sized = [] {
                const QRegularExpression name(QStringLiteral("^mindw([0-9]+)h([0-9]+)du$"));
                const QSizeF             units =
                    QGuiApplication::primaryScreen()->size() / Style::instance()->du();
                QMap<int, QString> fits;
                for (const QString &dir :
                     QDir(Runtime::appDir() + QStringLiteral("/assets")).entryList(QDir::Dirs))
                    if (const auto match = name.match(dir); match.hasMatch()) {
                        const int width  = match.captured(1).toInt(),
                                  height = match.captured(2).toInt();
                        if (width <= units.width() && height <= units.height())
                            fits.insert(-width * height, dir);
                    }
                return fits.values();
            }();
            for (const QString &size : sized)
                out << size + u'/' + theme << size;
            for (const QString &size : sizes)
                out << size + u'/' + theme << size;
            return out << theme;
        }
    }

    QQmlEngine *Runtime::engine() {
        static QQmlEngine *engine = [] {
            registerTypes();
            static Assets assets;
            auto         *engine = new QQmlEngine(qApp);
            engine->addUrlInterceptor(&assets);
            return engine;
        }();
        return engine;
    }

    UIConfig *Runtime::ui() {
        static auto *config = [] {
            auto *config = new UIConfig(engine());
            QQmlEngine::setObjectOwnership(config, QQmlEngine::CppOwnership);
            return config;
        }();
        return config;
    }

    QString Runtime::appDir() {
        static const QString dir = [] {
            const QString     binary = QCoreApplication::applicationDirPath();
            const QStringList places = {
                qEnvironmentVariable("CASCADES_APP_DIR"), binary + QStringLiteral("/app/native"),
                binary,
                binary + QStringLiteral("/../share/") +
                    QFileInfo(QCoreApplication::applicationFilePath()).fileName(),
                QDir::currentPath()};
            for (const QString &place : places)
                if (!place.isEmpty() && QFileInfo::exists(place + QStringLiteral("/assets")))
                    return QDir::cleanPath(QDir(place).absolutePath());
            qCWarning(lcCascades) << "no assets directory in any of" << places;
            return binary;
        }();
        return dir;
    }

    QUrl Runtime::resolve(const QUrl &given, const QObject *from) {
        if (given.isEmpty())
            return given;
        QUrl url = given;
        if (url.isRelative()) {
            const QQmlContext *context = from ? qmlContext(from) : nullptr;
            if (url.path().startsWith(u'/'))
                url = QUrl::fromLocalFile(url.path());
            else if (context)
                url = context->baseUrl().resolved(url);
            else
                url = QUrl(QStringLiteral("asset:///") + given.toString());
        }
        const QString assets = appDir() + QStringLiteral("/assets/");
        QString       path;
        if (url.scheme() == u"asset")
            path = QDir::cleanPath(url.path()).mid(1);
        else if (url.isLocalFile() && url.toLocalFile().startsWith(assets))
            path = url.toLocalFile().mid(assets.size());
        else if (url.isLocalFile() && url.path().startsWith(u"/accounts/1000/shared/"))
            return QUrl::fromLocalFile(QDir::current().absoluteFilePath(url.path().mid(15)));
        else
            return url;
        for (const QString &variant : variants())
            if (const QString file = assets + variant + u'/' + path; QFileInfo::exists(file))
                return QUrl::fromLocalFile(file);
        return QUrl::fromLocalFile(assets + path);
    }

    QQuickItem *Runtime::createSkin(const char *name, QObject *control, QQuickItem *parent) {
        static QHash<QByteArray, QQmlComponent *> components;
        QQmlComponent                           *&component = components[name];
        if (!component)
            component =
                new QQmlComponent(engine(),
                                  QUrl(QStringLiteral("qrc:/qt/qml/Marathon/Cascades/%1.qml")
                                           .arg(QString::fromLatin1(name))),
                                  engine());
        auto *item = qobject_cast<QQuickItem *>(component->createWithInitialProperties(
            {{QStringLiteral("control"), QVariant::fromValue(control)}}));
        if (!item)
            qFatal("%s", qPrintable(component->errorString()));
        item->setParent(parent);
        item->setParentItem(parent);
        return item;
    }

    void Runtime::keep(QObject *object) {
        if (!object->parent())
            object->setParent(qApp);
    }

    void Runtime::unsupported(const char *what) {
        static QSet<QByteArray> told;
        if (told.contains(what))
            return;
        told << what;
        qCWarning(lcCascades) << what << "is not supported on Marathon";
    }

}
