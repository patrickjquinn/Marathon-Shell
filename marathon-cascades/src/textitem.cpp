#include "textitem.h"
#include "style.h"

#include <QAbstractTextDocumentLayout>
#include <QFontMetricsF>
#include <QQuickWindow>
#include <QSGTextNode>
#include <QTextDocument>

namespace bb::cascades {

    TextItem::TextItem(QQuickItem *parent)
        : QQuickItem(parent) {
        setFlag(ItemHasContents);
    }

    TextItem::~TextItem() = default;

    void TextItem::changed() {
        m_width = -1;
        update();
    }

    void TextItem::setText(const QString &text, TextFormat::Type format) {
        m_text   = text;
        m_format = format;
        changed();
    }

    void TextItem::setStyle(const TextStyle &style) {
        m_style = style;
        changed();
    }

    void TextItem::setMaximumLines(int lines) {
        m_maximumLines = lines;
        changed();
    }

    bool TextItem::isHtml() const {
        return m_format == TextFormat::Html ||
            (m_format == TextFormat::Auto &&
             QStringView(m_text).trimmed().startsWith(u"<html", Qt::CaseInsensitive));
    }

    QSizeF TextItem::sizeIn(qreal width) {
        layOut(width);
        return m_size;
    }

    void TextItem::layOut(qreal width) {
        if (width == m_width)
            return;
        m_width = width;

        Qt::Alignment align = Qt::AlignLeft;
        if (m_style.textAlign() == TextAlign::Center)
            align = Qt::AlignHCenter;
        else if (m_style.textAlign() == TextAlign::Right)
            align = Qt::AlignRight;
        else if (m_style.textAlign() == TextAlign::Justify)
            align = Qt::AlignJustify;
        QTextOption option(align);
        option.setWrapMode(m_maximumLines == 1 ? QTextOption::NoWrap :
                                                 QTextOption::WrapAtWordBoundaryOrAnywhere);

        if (isHtml()) {
            m_document = std::make_unique<QTextDocument>();
            m_document->setDocumentMargin(0);
            m_document->setDefaultFont(m_style.font());
            m_document->setDefaultTextOption(option);
            m_document->setDefaultStyleSheet(
                QStringLiteral("a { color: %1 }").arg(Style::instance()->accent().name()));
            m_document->setHtml(m_text);
            m_document->setTextWidth(width);
            m_size = {qMin(width, std::ceil(m_document->idealWidth())),
                      m_document->size().height()};
            return;
        }
        m_document.reset();

        QString text = m_text;
        text.replace(u'\n', QChar::LineSeparator);
        const QFontMetricsF metrics(m_style.font());
        const qreal         stretch = m_style.lineHeight() > 0 ? m_style.lineHeight() : 1;
        if (m_maximumLines == 1)
            text = metrics.elidedText(text.section(QChar::LineSeparator, 0, 0), Qt::ElideRight,
                                      width + 1);

        qreal wide = 0, y = 0;
        // Again, shortened, when the lines run out before the text does.
        for (bool whole = false; !whole;) {
            whole = true;
            wide = y = 0;
            m_layout.clearLayout();
            m_layout.setFont(m_style.font());
            m_layout.setTextOption(option);
            m_layout.setText(text);
            m_layout.beginLayout();
            int count = 0;
            for (QTextLine line = m_layout.createLine(); line.isValid();
                 line           = m_layout.createLine()) {
                line.setLineWidth(width);
                line.setPosition({0, y});
                wide = qMax(wide, line.naturalTextWidth());
                y += line.height() * stretch;
                const int end = line.textStart() + line.textLength();
                if (++count == m_maximumLines && end < text.size()) {
                    text = text.left(line.textStart()) +
                        metrics.elidedText(
                            text.mid(line.textStart()).replace(QChar::LineSeparator, u' '),
                            Qt::ElideRight, width);
                    whole = false;
                    break;
                }
            }
            m_layout.endLayout();
        }
        m_size = {qMin(width, std::ceil(wide)), std::ceil(y)};
    }

    QString TextItem::linkAt(QPointF at) const {
        return m_document ? m_document->documentLayout()->anchorAt(at) : QString();
    }

    void TextItem::geometryChange(const QRectF &now, const QRectF &before) {
        QQuickItem::geometryChange(now, before);
        if (now.width() != before.width())
            update();
    }

    QSGNode *TextItem::updatePaintNode(QSGNode *old, UpdatePaintNodeData *) {
        if (m_text.isEmpty()) {
            delete old;
            return nullptr;
        }
        auto *node = static_cast<QSGTextNode *>(old);
        if (!node)
            node = window()->createTextNode();
        layOut(width());
        node->clear();
        node->setColor(m_style.color().value_or(Style::instance()->text()).toQColor());
        node->setLinkColor(Style::instance()->accent());
        node->setViewport(boundingRect().adjusted(-width(), 0, width(), 0));
        if (m_document)
            node->addTextDocument({}, m_document.get());
        else
            node->addTextLayout({}, &m_layout);
        return node;
    }

}
