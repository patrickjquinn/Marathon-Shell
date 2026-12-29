#ifndef BB_CASCADES_PICKERS_FILEPICKER_H
#define BB_CASCADES_PICKERS_FILEPICKER_H

#include <bb/cascades/object.h>
#include <QStringList>

namespace bb::cascades::pickers {

    class BB_EXPORT FileType {
        Q_GADGET
      public:
        enum Type {
            Picture  = 1,
            Document = 2,
            Music    = 4,
            Video    = 8,
            Other    = 16
        };
        Q_DECLARE_FLAGS(Types, Type)
        Q_FLAG(Types)
    };
    Q_DECLARE_OPERATORS_FOR_FLAGS(FileType::Types)

    BB_ENUM(FilePickerMode, Picker, Saver, PickerMultiple, SaverMultiple);
    BB_ENUM(FilePickerViewMode, Default, ListView, GridView);
    BB_ENUM(FilePickerSortFlag, Default, Name, Date, Suffix, Size);
    BB_ENUM(FilePickerSortOrder, Default, Ascending, Descending);
    BB_ENUM(FilePickerError, None, InvalidParameter, CanceledByUser);

    // Finds files in the user's folders, those the app may read, over the
    // app's own window.
    class BB_EXPORT FilePicker : public UIObject {
        Q_OBJECT
        BB_PROP(QString, title, Title, {});
        BB_PROP(int, type, TypeValue, FileType::Other);
        BB_PROP(int, defaultType, DefaultTypeValue, 0);
        BB_PROP(bb::cascades::pickers::FilePickerMode::Type, mode, Mode, FilePickerMode::Picker);
        BB_PROP(bb::cascades::pickers::FilePickerViewMode::Type, viewMode, ViewMode,
                FilePickerViewMode::Default);
        BB_PROP(bb::cascades::pickers::FilePickerSortFlag::Type, sortBy, SortBy,
                FilePickerSortFlag::Default);
        BB_PROP(bb::cascades::pickers::FilePickerSortOrder::Type, sortOrder, SortOrder,
                FilePickerSortOrder::Default);
        BB_PROP(QStringList, filter, Filter, {});
        BB_PROP(QStringList, directories, Directories, {});
        BB_PROP(QStringList, defaultSaveFileNames, DefaultSaveFileNames, {});
        BB_PROP(bool, imageCropEnabled, ImageCropEnabled, false);
        Q_PROPERTY(QString folder READ folder NOTIFY listed)
        Q_PROPERTY(bool inPlace READ isInPlace NOTIFY listed)
        Q_PROPERTY(QVariantList entries READ entries NOTIFY listed)
        Q_PROPERTY(int chosen READ chosenCount NOTIFY listed)

      public:
        explicit FilePicker(QObject *parent = nullptr)
            : UIObject(parent) {}
        ~FilePicker() override;
        void setType(FileType::Types types) {
            setTypeValue(types.toInt());
        }
        void setDefaultType(FileType::Type type) {
            setDefaultTypeValue(type);
        }
        QStringList selectedFiles() const {
            return m_chosen;
        }

        // For the skin.
        QString folder() const;
        bool    isInPlace() const {
            return !m_folder.isEmpty();
        }
        QVariantList entries() const {
            return m_entries;
        }
        int chosenCount() const {
            return m_chosen.size();
        }
        Q_INVOKABLE void enter(const QString &path);
        Q_INVOKABLE void up();
        Q_INVOKABLE void pick(const QString &path);
        Q_INVOKABLE void accept(const QString &fileName = {});
        Q_INVOKABLE void dismiss();

      public Q_SLOTS:
        void open();
        void cancel() {
            dismiss();
        }

      Q_SIGNALS:
        void fileSelected(const QStringList &selectedFiles);
        void canceled();
        void pickerOpened();
        void pickerClosed();
        void listed();

      private:
        void              list();
        void              close();
        QStringList       patterns() const;
        QString           m_place, m_folder;
        QVariantList      m_entries;
        QStringList       m_chosen;
        QPointer<QObject> m_skin;
    };

}

#endif
