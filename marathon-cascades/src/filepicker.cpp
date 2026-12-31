#include <bb/cascades/pickers/filepicker.h>
#include "runtime.h"
#include "scene.h"

#include <QDateTime>
#include <QDir>
#include <QMimeDatabase>
#include <QQuickWindow>

namespace bb::cascades::pickers {

    namespace {
        // The user's folders, by their links in the app's own directory.
        QStringList placesFor(int type) {
            QStringList names;
            if (type & FileType::Picture)
                names << QStringLiteral("photos");
            if (type & FileType::Video)
                names << QStringLiteral("videos");
            if (type & FileType::Music)
                names << QStringLiteral("music");
            if (type & (FileType::Document | FileType::Other))
                names << QStringLiteral("documents");
            names << QStringLiteral("downloads");
            QStringList paths;
            for (const QString &name : std::as_const(names))
                if (const QString path =
                        QFileInfo(QStringLiteral("shared/") + name).canonicalFilePath();
                    !path.isEmpty() && !paths.contains(path))
                    paths << path;
            return paths;
        }

        bool ofType(const QString &file, int type) {
            if (!type || type & FileType::Other)
                return true;
            const QString mime =
                QMimeDatabase().mimeTypeForFile(file, QMimeDatabase::MatchExtension).name();
            return (type & FileType::Picture && mime.startsWith(u"image/")) ||
                (type & FileType::Video && mime.startsWith(u"video/")) ||
                (type & FileType::Music && mime.startsWith(u"audio/")) ||
                (type & FileType::Document &&
                 (mime.startsWith(u"text/") || mime.startsWith(u"application/")));
        }
    }

    FilePicker::~FilePicker() {
        if (m_skin && Scene::instance())
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
    }

    QString FilePicker::folder() const {
        return isInPlace() ? QDir(m_folder).dirName() : QString();
    }

    void FilePicker::open() {
        if (m_skin)
            return;
        Runtime::keep(this);
        m_chosen.clear();
        m_folder.clear();
        list();
        // One place alone needs no choice of place.
        if (m_entries.size() == 1)
            enter(m_entries.first().toMap().value(QStringLiteral("path")).toString());
        QQuickItem *skin =
            Runtime::createSkin("FilePickerSkin", this, Scene::instance()->window()->contentItem());
        m_skin = skin;
        Scene::instance()->addOverlay(skin, [this] {
            if (isInPlace())
                up();
            else
                dismiss();
        });
        Q_EMIT pickerOpened();
    }

    QStringList FilePicker::patterns() const {
        return filter();
    }

    void FilePicker::list() {
        m_entries.clear();
        const auto entry = [this](const QFileInfo &info, bool folder) {
            m_entries << QVariantMap{
                {QStringLiteral("name"), info.fileName()},
                {QStringLiteral("path"), info.absoluteFilePath()},
                {QStringLiteral("folder"), folder},
                {QStringLiteral("date"), info.lastModified()},
                {QStringLiteral("picture"),
                 !folder &&
                     QMimeDatabase()
                         .mimeTypeForFile(info, QMimeDatabase::MatchExtension)
                         .name()
                         .startsWith(u"image/")},
                {QStringLiteral("chosen"), m_chosen.contains(info.absoluteFilePath())}};
        };
        if (!isInPlace()) {
            QStringList places;
            for (const QString &directory : directories())
                places << Runtime::resolve(QUrl::fromLocalFile(directory)).toLocalFile();
            places.removeIf([](const QString &place) { return !QFileInfo::exists(place); });
            for (const QString &place : places.isEmpty() ? placesFor(type()) : places)
                entry(QFileInfo(place), true);
            Q_EMIT listed();
            return;
        }
        const QDir      dir(m_folder);
        QDir::SortFlags sort = sortBy() == FilePickerSortFlag::Date ? QDir::Time :
            sortBy() == FilePickerSortFlag::Size                    ? QDir::Size :
            sortBy() == FilePickerSortFlag::Suffix                  ? QDir::Type :
                                                                      QDir::Name | QDir::IgnoreCase;
        if (sortOrder() == FilePickerSortOrder::Descending)
            sort |= QDir::Reversed;
        for (const QFileInfo &info :
             dir.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name | QDir::IgnoreCase))
            entry(info, true);
        for (const QFileInfo &info : dir.entryInfoList(patterns(), QDir::Files, sort))
            if (ofType(info.filePath(), type()))
                entry(info, false);
        Q_EMIT listed();
    }

    void FilePicker::enter(const QString &path) {
        if (!isInPlace())
            m_place = path;
        m_folder = path;
        list();
    }

    void FilePicker::up() {
        m_folder = m_folder == m_place ? QString() : QFileInfo(m_folder).path();
        list();
    }

    void FilePicker::pick(const QString &path) {
        if (mode() == FilePickerMode::PickerMultiple) {
            if (!m_chosen.removeOne(path))
                m_chosen << path;
            list();
            return;
        }
        m_chosen = {path};
        close();
        Q_EMIT fileSelected(m_chosen);
    }

    void FilePicker::accept(const QString &fileName) {
        if (mode() == FilePickerMode::Saver || mode() == FilePickerMode::SaverMultiple) {
            m_chosen.clear();
            QStringList names = defaultSaveFileNames();
            if (!fileName.isEmpty())
                names = {fileName};
            if (names.isEmpty())
                names = {QString()};
            for (const QString &name : std::as_const(names))
                m_chosen << (name.isEmpty() ? m_folder : m_folder + u'/' + name);
        }
        close();
        Q_EMIT fileSelected(m_chosen);
    }

    void FilePicker::dismiss() {
        if (!m_skin)
            return;
        close();
        Q_EMIT canceled();
    }

    void FilePicker::close() {
        if (m_skin)
            Scene::instance()->removeOverlay(qobject_cast<QQuickItem *>(m_skin));
        m_skin = nullptr;
        Q_EMIT pickerClosed();
    }

}
