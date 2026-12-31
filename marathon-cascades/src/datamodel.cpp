#include <bb/cascades/datamodel.h>
#include "runtime.h"

#include <QFile>
#include <QJSValue>
#include <QXmlStreamReader>

namespace bb::cascades {

    QVariant plainVariant(const QVariant &value) {
        return value.metaType() == QMetaType::fromType<QJSValue>() ?
            value.value<QJSValue>().toVariant() :
            value;
    }

    DataModel::DataModel(QObject *parent)
        : UIObject(parent) {}

    QString DataModel::itemType(const QVariantList &) {
        return {};
    }

    // --- ArrayDataModel ---

    int ArrayDataModel::childCount(const QVariantList &indexPath) {
        return indexPath.isEmpty() ? m_items.size() : 0;
    }

    bool ArrayDataModel::hasChildren(const QVariantList &indexPath) {
        return childCount(indexPath) > 0;
    }

    QVariant ArrayDataModel::data(const QVariantList &indexPath) {
        return indexPath.size() == 1 ? m_items.value(indexPath.first().toInt()) : QVariant();
    }

    int ArrayDataModel::indexOf(const QVariant &item) const {
        return m_items.indexOf(plainVariant(item));
    }

    void ArrayDataModel::append(const QVariant &item) {
        const QVariant plain = plainVariant(item);
        if (plain.metaType() == QMetaType::fromType<QVariantList>())
            append(plain.toList());
        else
            insert(m_items.size(), plain);
    }

    void ArrayDataModel::append(const QVariantList &items) {
        if (items.isEmpty())
            return;
        m_items += items;
        Q_EMIT itemsChanged(DataModelChangeType::AddRemove);
    }

    void ArrayDataModel::insert(int index, const QVariant &item) {
        const QVariant plain = plainVariant(item);
        index                = qBound(0, index, m_items.size());
        if (plain.metaType() == QMetaType::fromType<QVariantList>()) {
            const QVariantList items = plain.toList();
            for (qsizetype i = 0; i < items.size(); ++i)
                m_items.insert(index + i, items[i]);
            Q_EMIT itemsChanged(DataModelChangeType::AddRemove);
            return;
        }
        m_items.insert(index, plain);
        Q_EMIT itemAdded({index});
    }

    void ArrayDataModel::replace(int index, const QVariant &item) {
        if (index < 0 || index >= m_items.size())
            return;
        m_items[index] = plainVariant(item);
        Q_EMIT itemUpdated({index});
    }

    void ArrayDataModel::removeAt(int index) {
        if (index < 0 || index >= m_items.size())
            return;
        m_items.removeAt(index);
        Q_EMIT itemRemoved({index});
    }

    void ArrayDataModel::move(int from, int to) {
        m_items.move(from, to);
        Q_EMIT itemsChanged(DataModelChangeType::AddRemove);
    }

    void ArrayDataModel::swap(int first, int second) {
        m_items.swapItemsAt(first, second);
        Q_EMIT itemUpdated({first});
        Q_EMIT itemUpdated({second});
    }

    void ArrayDataModel::clear() {
        if (m_items.isEmpty())
            return;
        m_items.clear();
        Q_EMIT itemsChanged(DataModelChangeType::Init);
    }

    // --- GroupDataModel ---

    QVariant GroupDataModel::value(const QVariant &item, const QString &key) const {
        if (const auto *object = item.value<QObject *>())
            return object->property(key.toUtf8().constData());
        return item.toMap().value(key);
    }

    int GroupDataModel::compare(const QVariant &a, const QVariant &b) const {
        for (const QString &key : m_keys) {
            const QVariant x = value(a, key), y = value(b, key);
            int            order;
            if (x.metaType() == QMetaType::fromType<QString>() || x.metaType() != y.metaType()) {
                order = x.toString().compare(y.toString(), Qt::CaseInsensitive);
            } else {
                const QPartialOrdering partial = QVariant::compare(x, y);
                order                          = partial == QPartialOrdering::Less ? -1 :
                    partial == QPartialOrdering::Greater                           ? 1 :
                                                                                     0;
            }
            if (order)
                return m_ascending ? order : -order;
        }
        return 0;
    }

    QString GroupDataModel::groupOf(const QVariant &item) const {
        if (m_grouping == ItemGrouping::None || m_keys.isEmpty())
            return {};
        const QString key = value(item, m_keys.first()).toString();
        return m_grouping == ItemGrouping::ByFirstChar ? key.left(1).toUpper() : key;
    }

    QVariantList GroupDataModel::path(int group, int item) const {
        return m_grouping == ItemGrouping::None ? QVariantList{item} : QVariantList{group, item};
    }

    std::pair<int, int> GroupDataModel::locate(const QVariantList &indexPath) const {
        std::pair<int, int> at(-1, -1);
        if (m_grouping == ItemGrouping::None && indexPath.size() == 1)
            at = {0, indexPath[0].toInt()};
        else if (m_grouping != ItemGrouping::None && indexPath.size() == 2)
            at = {indexPath[0].toInt(), indexPath[1].toInt()};
        const bool there = at.first >= 0 && at.first < m_groups.size() && at.second >= 0 &&
            at.second < m_groups[at.first].items.size();
        return there ? at : std::pair(-1, -1);
    }

    int GroupDataModel::childCount(const QVariantList &indexPath) {
        if (indexPath.isEmpty())
            return m_grouping == ItemGrouping::None ? size() : m_groups.size();
        if (indexPath.size() == 1 && m_grouping != ItemGrouping::None) {
            const int group = indexPath.first().toInt();
            return group >= 0 && group < m_groups.size() ? m_groups[group].items.size() : 0;
        }
        return 0;
    }

    bool GroupDataModel::hasChildren(const QVariantList &indexPath) {
        return childCount(indexPath) > 0;
    }

    QVariant GroupDataModel::data(const QVariantList &indexPath) {
        const auto [group, item] = locate(indexPath);
        if (group >= 0)
            return m_groups[group].items[item];
        const int header = indexPath.value(0, -1).toInt();
        if (indexPath.size() == 1 && m_grouping != ItemGrouping::None && header >= 0 &&
            header < m_groups.size())
            return m_groups[header].name;
        return {};
    }

    QString GroupDataModel::itemType(const QVariantList &indexPath) {
        return indexPath.size() == 1 && m_grouping != ItemGrouping::None ?
            QStringLiteral("header") :
            QStringLiteral("item");
    }

    void GroupDataModel::setSortingKeys(const QStringList &keys) {
        if (m_keys == keys)
            return;
        m_keys = keys;
        rebuild();
        Q_EMIT sortingKeysChanged(keys);
    }

    void GroupDataModel::setSortedAscending(bool ascending) {
        if (m_ascending == ascending)
            return;
        m_ascending = ascending;
        rebuild();
        Q_EMIT sortedAscendingChanged(ascending);
    }

    void GroupDataModel::setGrouping(ItemGrouping::Type grouping) {
        if (m_grouping == grouping)
            return;
        const QVariantList items = all();
        m_groups.clear();
        m_grouping = grouping;
        insertList(items);
        Q_EMIT groupingChanged(grouping);
    }

    QVariantList GroupDataModel::all() const {
        QVariantList items;
        for (const Group &group : m_groups)
            items += group.items;
        return items;
    }

    void GroupDataModel::rebuild() {
        const QVariantList items = all();
        m_groups.clear();
        insertList(items);
    }

    std::pair<int, int> GroupDataModel::place(const QVariant &item, bool *newGroup) {
        const QString name  = groupOf(item);
        auto          group = std::lower_bound(m_groups.begin(), m_groups.end(), item,
                                               [&](const Group &g, const QVariant &i) {
                                          return g.name.compare(name, Qt::CaseInsensitive) != 0 &&
                                              compare(g.items.first(), i) < 0;
                                               });
        *newGroup = group == m_groups.end() || group->name.compare(name, Qt::CaseInsensitive) != 0;
        if (*newGroup)
            group = m_groups.insert(group, Group{name, {}});
        const auto at = std::upper_bound(
            group->items.begin(), group->items.end(), item,
            [this](const QVariant &a, const QVariant &b) { return compare(a, b) < 0; });
        const int index = at - group->items.begin();
        group->items.insert(index, item);
        return {int(group - m_groups.begin()), index};
    }

    void GroupDataModel::insert(const QVariant &item) {
        const QVariant plain = plainVariant(item);
        bool           newGroup;
        const auto [group, index] = place(plain, &newGroup);
        if (newGroup && m_grouping != ItemGrouping::None)
            Q_EMIT itemAdded({group});
        Q_EMIT itemAdded(path(group, index));
    }

    void GroupDataModel::insertList(const QVariantList &items) {
        bool newGroup;
        for (const QVariant &item : items)
            place(plainVariant(item), &newGroup);
        Q_EMIT itemsChanged(DataModelChangeType::AddRemove);
    }

    QVariantList GroupDataModel::findExact(const QVariant &item) const {
        const QVariant plain = plainVariant(item);
        for (qsizetype group = 0; group < m_groups.size(); ++group)
            if (const qsizetype index = m_groups[group].items.indexOf(plain); index >= 0)
                return path(group, index);
        return {};
    }

    QVariantList GroupDataModel::find(const QVariant &wanted) const {
        const QVariant plain = plainVariant(wanted);
        QVariantMap    keys  = plain.toMap();
        if (const QVariantList values = plain.toList(); keys.isEmpty())
            for (qsizetype i = 0; i < qMin(values.size(), m_keys.size()); ++i)
                keys[m_keys[i]] = values[i];
        if (keys.isEmpty())
            return findExact(plain);
        for (qsizetype group = 0; group < m_groups.size(); ++group)
            for (qsizetype i = 0; i < m_groups[group].items.size(); ++i) {
                const QVariant &item = m_groups[group].items[i];
                if (std::all_of(keys.keyValueBegin(), keys.keyValueEnd(), [&](const auto &key) {
                        return value(item, key.first) == key.second;
                    }))
                    return path(group, i);
            }
        return {};
    }

    bool GroupDataModel::remove(const QVariant &item) {
        return removeAt(findExact(item));
    }

    bool GroupDataModel::removeAt(const QVariantList &indexPath) {
        const auto [group, index] = locate(indexPath);
        if (group < 0)
            return false;
        m_groups[group].items.removeAt(index);
        const bool empty = m_groups[group].items.isEmpty();
        if (empty)
            m_groups.removeAt(group);
        Q_EMIT itemRemoved(empty && m_grouping != ItemGrouping::None ? QVariantList{group} :
                                                                       indexPath);
        return true;
    }

    bool GroupDataModel::updateItem(const QVariantList &indexPath, const QVariant &item) {
        const auto [group, index] = locate(indexPath);
        if (group < 0)
            return false;
        const QVariant plain = plainVariant(item);
        if (compare(m_groups[group].items[index], plain) == 0) {
            m_groups[group].items[index] = plain;
            Q_EMIT itemUpdated(indexPath);
            return true;
        }
        removeAt(indexPath);
        insert(plain);
        return true;
    }

    void GroupDataModel::clear() {
        if (m_groups.isEmpty())
            return;
        m_groups.clear();
        Q_EMIT itemsChanged(DataModelChangeType::Init);
    }

    int GroupDataModel::size() const {
        int count = 0;
        for (const Group &group : m_groups)
            count += group.items.size();
        return count;
    }

    QVariantList GroupDataModel::first() const {
        return isEmpty() ? QVariantList() : path(0, 0);
    }

    QVariantList GroupDataModel::last() const {
        return isEmpty() ? QVariantList() :
                           path(m_groups.size() - 1, m_groups.last().items.size() - 1);
    }

    QVariantList GroupDataModel::after(const QVariantList &indexPath) const {
        const auto [group, index] = locate(indexPath);
        if (group < 0)
            return {};
        if (index + 1 < m_groups[group].items.size())
            return path(group, index + 1);
        return group + 1 < m_groups.size() ? path(group + 1, 0) : QVariantList();
    }

    QVariantList GroupDataModel::before(const QVariantList &indexPath) const {
        const auto [group, index] = locate(indexPath);
        if (group < 0)
            return {};
        if (index > 0)
            return path(group, index - 1);
        return group > 0 ? path(group - 1, m_groups[group - 1].items.size() - 1) : QVariantList();
    }

    QList<QVariantMap> GroupDataModel::toListOfMaps() const {
        QList<QVariantMap> maps;
        for (const QVariant &item : all())
            maps << item.toMap();
        return maps;
    }

    QList<QObject *> GroupDataModel::toListOfObjects() const {
        QList<QObject *> objects;
        for (const QVariant &item : all())
            objects << item.value<QObject *>();
        return objects;
    }

    // --- XmlDataModel ---

    void XmlDataModel::setSource(const QUrl &source) {
        if (m_source == source)
            return;
        m_source = source;
        m_root   = {};
        QFile file(Runtime::resolve(source, this).toLocalFile());
        if (!file.open(QIODevice::ReadOnly))
            qCWarning(lcCascades).noquote()
                << "cannot read" << file.fileName() << file.errorString();
        QXmlStreamReader xml(&file);
        QList<Node>      open;
        while (!xml.atEnd()) {
            switch (xml.readNext()) {
                case QXmlStreamReader::StartElement: {
                    Node node{xml.name().toString(), {}, {}};
                    for (const QXmlStreamAttribute &attribute : xml.attributes())
                        node.data.insert(attribute.name().toString(), attribute.value().toString());
                    open << node;
                    break;
                }
                case QXmlStreamReader::Characters:
                    if (!xml.isWhitespace() && !open.isEmpty())
                        open.last().data[QStringLiteral(".data")] = xml.text().toString();
                    break;
                case QXmlStreamReader::EndElement: {
                    const Node node = open.takeLast();
                    if (open.isEmpty())
                        m_root = node;
                    else
                        open.last().children << node;
                    break;
                }
                default: break;
            }
        }
        if (xml.hasError())
            qCWarning(lcCascades).noquote()
                << file.fileName() << xml.lineNumber() << xml.errorString();
        Q_EMIT sourceChanged(source);
        Q_EMIT itemsChanged(DataModelChangeType::Init);
    }

    const XmlDataModel::Node *XmlDataModel::node(const QVariantList &indexPath) const {
        const Node *node = &m_root;
        for (const QVariant &step : indexPath) {
            const int index = step.toInt();
            if (index < 0 || index >= node->children.size())
                return nullptr;
            node = &node->children[index];
        }
        return node;
    }

    int XmlDataModel::childCount(const QVariantList &indexPath) {
        const Node *at = node(indexPath);
        return at ? at->children.size() : 0;
    }

    bool XmlDataModel::hasChildren(const QVariantList &indexPath) {
        return childCount(indexPath) > 0;
    }

    QVariant XmlDataModel::data(const QVariantList &indexPath) {
        const Node *at = node(indexPath);
        return at ? at->data : QVariant();
    }

    QString XmlDataModel::itemType(const QVariantList &indexPath) {
        const Node *at = node(indexPath);
        return at ? at->type : QString();
    }

}
