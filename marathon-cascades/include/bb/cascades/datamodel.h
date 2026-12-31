#ifndef BB_CASCADES_DATAMODEL_H
#define BB_CASCADES_DATAMODEL_H

#include <bb/cascades/object.h>
#include <QSharedPointer>
#include <QStringList>
#include <QVariantMap>

namespace bb::cascades {

    // Items by index path: [3], or [2, 0] for the first item under a header.
    class BB_EXPORT DataModel : public UIObject {
        Q_OBJECT
      public:
        class IndexMapper {
          public:
            virtual ~IndexMapper()                                            = default;
            virtual bool newIndexPath(QVariantList *newIndexPath, int *replacementIndex,
                                      const QVariantList &oldIndexPath) const = 0;
        };

        explicit DataModel(QObject *parent = nullptr);

        Q_INVOKABLE virtual int      childCount(const QVariantList &indexPath)  = 0;
        Q_INVOKABLE virtual bool     hasChildren(const QVariantList &indexPath) = 0;
        Q_INVOKABLE virtual QVariant data(const QVariantList &indexPath)        = 0;
        Q_INVOKABLE virtual QString  itemType(const QVariantList &indexPath);

      Q_SIGNALS:
        void itemAdded(QVariantList indexPath);
        void itemUpdated(QVariantList indexPath);
        void itemRemoved(QVariantList indexPath);
        void itemsChanged(bb::cascades::DataModelChangeType::Type changeType =
                              bb::cascades::DataModelChangeType::Init,
                          QSharedPointer<bb::cascades::DataModel::IndexMapper> indexMapper = {});
    };

    // The items as they are in C++, whatever QML handed over.
    BB_EXPORT QVariant plainVariant(const QVariant &value);

    class BB_EXPORT ArrayDataModel : public DataModel {
        Q_OBJECT
      public:
        explicit ArrayDataModel(QObject *parent = nullptr)
            : DataModel(parent) {}
        explicit ArrayDataModel(const QVariantList &items, QObject *parent = nullptr)
            : DataModel(parent)
            , m_items(items) {}

        int             childCount(const QVariantList &indexPath) override;
        bool            hasChildren(const QVariantList &indexPath) override;
        QVariant        data(const QVariantList &indexPath) override;

        Q_INVOKABLE int size() const {
            return m_items.size();
        }
        Q_INVOKABLE bool isEmpty() const {
            return m_items.isEmpty();
        }
        Q_INVOKABLE QVariant value(int index) const {
            return m_items.value(index);
        }
        Q_INVOKABLE int indexOf(const QVariant &item) const;
        // A list is added item by item.
        Q_INVOKABLE void append(const QVariant &item);
        void             append(const QVariantList &items);
        void             append(QObject *item) {
            append(QVariant::fromValue(item));
        }
        Q_INVOKABLE void insert(int index, const QVariant &item);
        Q_INVOKABLE void replace(int index, const QVariant &item);
        Q_INVOKABLE void removeAt(int index);
        Q_INVOKABLE void move(int from, int to);
        Q_INVOKABLE void swap(int first, int second);
        Q_INVOKABLE void clear();

      private:
        QVariantList m_items;
    };

    // Maps or objects kept in order, under headers when grouped.
    class BB_EXPORT GroupDataModel : public DataModel {
        Q_OBJECT
        Q_PROPERTY(
            QStringList sortingKeys READ sortingKeys WRITE setSortingKeys NOTIFY sortingKeysChanged)
        Q_PROPERTY(bool sortedAscending READ sortedAscending WRITE setSortedAscending NOTIFY
                       sortedAscendingChanged)
        Q_PROPERTY(bb::cascades::ItemGrouping::Type grouping READ grouping WRITE setGrouping NOTIFY
                       groupingChanged)

      public:
        explicit GroupDataModel(QObject *parent = nullptr)
            : DataModel(parent) {}
        explicit GroupDataModel(const QStringList &sortingKeys, QObject *parent = nullptr)
            : DataModel(parent)
            , m_keys(sortingKeys) {}

        int         childCount(const QVariantList &indexPath) override;
        bool        hasChildren(const QVariantList &indexPath) override;
        QVariant    data(const QVariantList &indexPath) override;
        QString     itemType(const QVariantList &indexPath) override;

        QStringList sortingKeys() const {
            return m_keys;
        }
        void setSortingKeys(const QStringList &keys);
        bool sortedAscending() const {
            return m_ascending;
        }
        void               setSortedAscending(bool ascending);
        ItemGrouping::Type grouping() const {
            return m_grouping;
        }
        void             setGrouping(bb::cascades::ItemGrouping::Type grouping);

        Q_INVOKABLE void insert(const QVariant &item);
        void             insert(const QVariantMap &item) {
            insert(QVariant(item));
        }
        void insert(QObject *item) {
            insert(QVariant::fromValue(item));
        }
        Q_INVOKABLE void insertList(const QVariantList &items);
        template <typename Object>
        void insertList(const QList<Object *> &items) {
            QVariantList list;
            for (Object *item : items)
                list << QVariant::fromValue(static_cast<QObject *>(item));
            insertList(list);
        }
        Q_INVOKABLE bool remove(const QVariant &item);
        Q_INVOKABLE bool removeAt(const QVariantList &indexPath);
        Q_INVOKABLE bool updateItem(const QVariantList &indexPath, const QVariant &item);
        Q_INVOKABLE void clear();
        Q_INVOKABLE int  size() const;
        Q_INVOKABLE bool isEmpty() const {
            return m_groups.isEmpty();
        }
        // The path of the first item with these values of the sorting keys, or
        // with these keys and values.
        Q_INVOKABLE QVariantList find(const QVariant &wanted) const;
        Q_INVOKABLE QVariantList findExact(const QVariant &item) const;
        Q_INVOKABLE QVariantList first() const;
        Q_INVOKABLE QVariantList last() const;
        Q_INVOKABLE QVariantList after(const QVariantList &indexPath) const;
        Q_INVOKABLE QVariantList before(const QVariantList &indexPath) const;
        QList<QVariantMap>       toListOfMaps() const;
        QList<QObject *>         toListOfObjects() const;

      Q_SIGNALS:
        void sortingKeysChanged(const QStringList &sortingKeys);
        void sortedAscendingChanged(bool sortedAscending);
        void groupingChanged(bb::cascades::ItemGrouping::Type grouping);

      private:
        struct Group {
            QString      name;
            QVariantList items;
        };
        QVariant            value(const QVariant &item, const QString &key) const;
        int                 compare(const QVariant &a, const QVariant &b) const;
        QString             groupOf(const QVariant &item) const;
        QVariantList        path(int group, int item) const;
        std::pair<int, int> locate(const QVariantList &indexPath) const;
        // Puts the item in its place and says whether that made a group.
        std::pair<int, int> place(const QVariant &item, bool *newGroup);
        void                rebuild();
        QVariantList        all() const;

        QStringList         m_keys;
        bool                m_ascending = true;
        ItemGrouping::Type  m_grouping  = ItemGrouping::ByFirstChar;
        QList<Group>        m_groups;
    };

    // An XML file: elements are items, their names the types, their
    // attributes the data.
    class BB_EXPORT XmlDataModel : public DataModel {
        Q_OBJECT
        Q_PROPERTY(QUrl source READ source WRITE setSource NOTIFY sourceChanged)

      public:
        explicit XmlDataModel(QObject *parent = nullptr)
            : DataModel(parent) {}
        int      childCount(const QVariantList &indexPath) override;
        bool     hasChildren(const QVariantList &indexPath) override;
        QVariant data(const QVariantList &indexPath) override;
        QString  itemType(const QVariantList &indexPath) override;
        QUrl     source() const {
            return m_source;
        }
        void setSource(const QUrl &source);

      Q_SIGNALS:
        void sourceChanged(const QUrl &source);

      private:
        struct Node {
            QString     type;
            QVariantMap data;
            QList<Node> children;
        };
        const Node *node(const QVariantList &indexPath) const;
        QUrl        m_source;
        Node        m_root;
    };

    // A QList as a model, for C++.
    template <typename T>
    class QListDataModel : public DataModel {
      public:
        QListDataModel() = default;
        explicit QListDataModel(const QList<T> &items)
            : m_items(items) {}

        int childCount(const QVariantList &indexPath) override {
            return indexPath.isEmpty() ? m_items.size() : 0;
        }
        bool hasChildren(const QVariantList &indexPath) override {
            return indexPath.isEmpty() && !m_items.isEmpty();
        }
        QVariant data(const QVariantList &indexPath) override {
            const int index = indexPath.value(0, -1).toInt();
            return index >= 0 && index < m_items.size() ? QVariant::fromValue(m_items[index]) :
                                                          QVariant();
        }
        void append(const T &item) {
            insert(m_items.size(), item);
        }
        void append(const QList<T> &items) {
            m_items += items;
            Q_EMIT itemsChanged(DataModelChangeType::AddRemove);
        }
        QListDataModel &operator<<(const T &item) {
            append(item);
            return *this;
        }
        QListDataModel &operator<<(const QList<T> &items) {
            append(items);
            return *this;
        }
        void insert(int index, const T &item) {
            m_items.insert(index, item);
            Q_EMIT itemAdded({index});
        }
        void replace(int index, const T &item) {
            m_items.replace(index, item);
            Q_EMIT itemUpdated({index});
        }
        void removeAt(int index) {
            m_items.removeAt(index);
            Q_EMIT itemRemoved({index});
        }
        void move(int from, int to) {
            m_items.move(from, to);
            Q_EMIT itemsChanged(DataModelChangeType::AddRemove);
        }
        void swap(int first, int second) {
            m_items.swapItemsAt(first, second);
            Q_EMIT itemUpdated({first});
            Q_EMIT itemUpdated({second});
        }
        void clear() {
            m_items.clear();
            Q_EMIT itemsChanged(DataModelChangeType::Init);
        }
        int size() const {
            return m_items.size();
        }
        bool isEmpty() const {
            return m_items.isEmpty();
        }
        const T &value(int index) const {
            return m_items.at(index);
        }

      private:
        QList<T> m_items;
    };

    using QVariantListDataModel = QListDataModel<QVariant>;
    using QStringListDataModel  = QListDataModel<QString>;
    using QMapListDataModel     = QListDataModel<QVariantMap>;
    template <typename T>
    using QObjectListDataModel = QListDataModel<T *>;

}

#endif
