#include "picture.h"
#include "runtime.h"

#include <QCache>
#include <QFile>
#include <QFileInfo>
#include <QImageReader>
#include <QMutex>
#include <QPainter>
#include <QPointer>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QSGImageNode>
#include <QThreadPool>

namespace bb::cascades {

    namespace {
        constexpr int           CacheBytes = 32 << 20;
        constexpr int           DecodeHere = 160 * 160;

        QMutex                  mutex;
        QCache<QString, QImage> cache(CacheBytes);

        // A nine-slice picture's metadata: an .amd file naming the picture.
        struct Slices {
            QUrl     picture;
            QMargins margins;
        };

        Slices slices(const QUrl &file) {
            if (!file.path().endsWith(u".amd"))
                return {file, {}};
            QFile amd(file.toLocalFile());
            if (!amd.open(QIODevice::ReadOnly))
                return {};
            const QString                   text = QString::fromUtf8(amd.readAll());
            static const QRegularExpression source(QStringLiteral("source:\\s*\"([^\"]+)\""));
            static const QRegularExpression margins(
                QStringLiteral("sliceMargins:\\s*(\\d+)\\s+(\\d+)\\s+(\\d+)\\s+(\\d+)"));
            const auto cut = margins.match(text);
            return {file.resolved(QUrl(source.match(text).captured(1))),
                    {cut.captured(1).toInt(), cut.captured(3).toInt(), cut.captured(2).toInt(),
                     cut.captured(4).toInt()}};
        }

        void drawSliced(QPainter &painter, const QImage &image, const QSize &size,
                        const QMargins &m) {
            const int sx[] = {0, m.left(), image.width() - m.right(), image.width()};
            const int sy[] = {0, m.top(), image.height() - m.bottom(), image.height()};
            const int tx[] = {0, m.left(), size.width() - m.right(), size.width()};
            const int ty[] = {0, m.top(), size.height() - m.bottom(), size.height()};
            for (int row = 0; row < 3; ++row)
                for (int column = 0; column < 3; ++column)
                    painter.drawImage(QRect(QPoint(tx[column], ty[row]),
                                            QPoint(tx[column + 1] - 1, ty[row + 1] - 1)),
                                      image,
                                      QRect(QPoint(sx[column], sy[row]),
                                            QPoint(sx[column + 1] - 1, sy[row + 1] - 1)));
        }
    }

    QSize Picture::naturalSize(const QUrl &file) {
        QImageReader reader(slices(file).picture.toLocalFile());
        const QSize  size = reader.size();
        return reader.transformation() & QImageIOHandler::TransformationRotate90 ?
            size.transposed() :
            size;
    }

    QImage Picture::load(const QUrl &file, const QSize &cover) {
        const QString path  = slices(file).picture.toLocalFile();
        const auto    stamp = QFileInfo(path).lastModified().toMSecsSinceEpoch();
        const QString key   = QStringLiteral("%1 %2 %3x%4")
                                  .arg(path, QString::number(stamp), QString::number(cover.width()),
                                       QString::number(cover.height()));
        {
            QMutexLocker lock(&mutex);
            if (const QImage *image = cache.object(key))
                return *image;
        }
        QImageReader reader(path);
        reader.setAutoTransform(true);
        if (!cover.isEmpty() && reader.size().isValid())
            reader.setScaledSize(reader.size()
                                     .scaled(cover, Qt::KeepAspectRatioByExpanding)
                                     .boundedTo(reader.size()));
        const QImage image = reader.read();
        if (image.isNull()) {
            qCWarning(lcCascades).noquote()
                << "cannot read the picture" << path << reader.errorString();
            return image;
        }
        QMutexLocker lock(&mutex);
        cache.insert(key, new QImage(image), qMax<qsizetype>(1, image.sizeInBytes()));
        return image;
    }

    QImage Picture::background(const ImagePaint &paint, const QObject *from, const QSize &size) {
        const QUrl   file = Runtime::resolve(paint.imageSource(), from);
        const Slices cut  = slices(file);
        const QImage source =
            paint.image().toQImage().isNull() ? load(file) : paint.image().toQImage();
        if (source.isNull() || size.isEmpty())
            return {};
        QImage   out(size, QImage::Format_ARGB32_Premultiplied);
        QPainter painter;
        out.fill(Qt::transparent);
        painter.begin(&out);
        painter.setRenderHint(QPainter::SmoothPixmapTransform);
        const auto repeat = paint.repeatPattern();
        if (!cut.margins.isNull()) {
            drawSliced(painter, source, size, cut.margins);
        } else if (repeat == RepeatPattern::Fill) {
            painter.drawImage(QRect({}, size), source);
        } else {
            const int right  = repeat == RepeatPattern::Y ? source.width() : size.width();
            const int bottom = repeat == RepeatPattern::X ? source.height() : size.height();
            for (int y = 0; y < bottom; y += source.height())
                for (int x = 0; x < right; x += source.width())
                    painter.drawImage(x, y, source);
        }
        painter.end();
        return out;
    }

    QImage Picture::tinted(const QImage &image, const QColor &color) {
        QImage out   = image.convertToFormat(QImage::Format_ARGB32);
        int    first = -1;
        for (int y = 0; y < out.height(); ++y) {
            const auto *line = reinterpret_cast<const QRgb *>(out.constScanLine(y));
            for (int x = 0; x < out.width(); ++x) {
                if (qAlpha(line[x]) < 40)
                    continue;
                const int grey = qGray(line[x]);
                if (qAbs(qRed(line[x]) - grey) + qAbs(qBlue(line[x]) - grey) > 24 ||
                    (first >= 0 && qAbs(grey - first) > 48))
                    return image;
                if (first < 0)
                    first = grey;
            }
        }
        for (int y = 0; y < out.height(); ++y) {
            auto *line = reinterpret_cast<QRgb *>(out.scanLine(y));
            for (int x = 0; x < out.width(); ++x)
                line[x] = qRgba(color.red(), color.green(), color.blue(),
                                qAlpha(line[x]) * color.alpha() / 255);
        }
        return out;
    }

    PictureItem::PictureItem(QQuickItem *parent)
        : QQuickItem(parent) {
        setFlag(ItemHasContents);
    }

    void PictureItem::setSource(const QUrl &source) {
        if (m_source == source && m_image.isNull())
            return;
        m_source = source;
        m_image.clear();
        m_file   = Runtime::resolve(source, this);
        m_wanted = {};
        ++m_request;
        setNatural(m_file.isEmpty() ? QSize() : Picture::naturalSize(m_file));
        show({});
        if (m_natural.isValid())
            polish();
        else if (!m_file.isEmpty())
            qCWarning(lcCascades).noquote() << "no such picture:" << source.toString();
        Q_EMIT sourceChanged();
    }

    void PictureItem::setImage(const QVariant &image) {
        const auto shown = image.value<Image>();
        if (!shown.source().isEmpty()) {
            setSource(shown.source());
            return;
        }
        // No image leaves a source as it is.
        if (shown.isNull() && m_image.isNull())
            return;
        m_image = image;
        m_source.clear();
        m_file.clear();
        ++m_request;
        setNatural(shown.toQImage().size());
        show(shown.toQImage());
        Q_EMIT sourceChanged();
    }

    void PictureItem::setTint(const QColor &tint) {
        if (m_tint == tint)
            return;
        m_tint    = tint;
        m_changed = true;
        update();
        Q_EMIT tintChanged();
    }

    void PictureItem::setFilter(const QColor &filter) {
        m_filter  = filter;
        m_changed = true;
        update();
    }

    void PictureItem::setScaling(ScalingMethod::Type scaling) {
        m_scaling = scaling;
        polish();
        update();
    }

    void PictureItem::setNatural(const QSize &size) {
        m_natural = size;
        const qreal ratio =
            !m_file.isEmpty() || !window() ? 1 : window()->effectiveDevicePixelRatio();
        setImplicitSize(qMax(0, size.width()) / ratio, qMax(0, size.height()) / ratio);
    }

    void PictureItem::show(const QImage &pixels) {
        m_pixels  = pixels;
        m_changed = true;
        update();
        Q_EMIT loaded();
    }

    void PictureItem::geometryChange(const QRectF &now, const QRectF &before) {
        QQuickItem::geometryChange(now, before);
        if (now.size() != before.size()) {
            polish();
            update();
        }
    }

    void PictureItem::itemChange(ItemChange change, const ItemChangeData &data) {
        if (change == ItemSceneChange && data.window)
            polish();
        QQuickItem::itemChange(change, data);
    }

    void PictureItem::updatePolish() {
        if (m_file.isEmpty() || !m_natural.isValid() || size().isEmpty() || !window())
            return;
        // Far larger pictures than their place on screen are decoded smaller.
        const QSize place = (size() * window()->effectiveDevicePixelRatio()).toSize();
        QSize       cover;
        if (m_scaling != ScalingMethod::None && m_natural.width() > 2 * place.width() &&
            m_natural.height() > 2 * place.height())
            cover = {(place.width() / 64 + 1) * 64, (place.height() / 64 + 1) * 64};
        if (!m_pixels.isNull() && cover == m_wanted)
            return;
        m_wanted = cover;
        if (m_natural.width() * m_natural.height() <= DecodeHere) {
            show(Picture::load(m_file, cover));
            return;
        }
        QThreadPool::globalInstance()->start(
            [item = QPointer<PictureItem>(this), file = m_file, cover, request = ++m_request] {
                const QImage pixels = Picture::load(file, cover);
                QMetaObject::invokeMethod(
                    qApp,
                    [item, pixels, request] {
                        if (item && item->m_request == request)
                            item->show(pixels);
                    },
                    Qt::QueuedConnection);
            });
    }

    QSGNode *PictureItem::updatePaintNode(QSGNode *old, UpdatePaintNodeData *) {
        auto *node = static_cast<QSGImageNode *>(old);
        if (m_pixels.isNull() || size().isEmpty()) {
            delete node;
            m_changed = true;
            return nullptr;
        }
        if (!node) {
            node = window()->createImageNode();
            node->setOwnsTexture(true);
            m_changed = true;
        }
        if (m_changed) {
            QImage pixels = m_tint.isValid() ? Picture::tinted(m_pixels, m_tint) : m_pixels;
            if (m_filter.isValid()) {
                pixels = pixels.convertToFormat(QImage::Format_ARGB32_Premultiplied);
                QPainter painter(&pixels);
                painter.setCompositionMode(QPainter::CompositionMode_Multiply);
                painter.fillRect(pixels.rect(), m_filter);
                painter.setCompositionMode(QPainter::CompositionMode_DestinationIn);
                painter.drawImage(0, 0, m_pixels.scaled(pixels.size()));
            }
            node->setTexture(
                window()->createTextureFromImage(pixels, QQuickWindow::TextureHasAlphaChannel));
            m_changed = false;
        }
        const QSizeF picture(m_pixels.size());
        QRectF       target = boundingRect(), source({}, picture);
        const QSizeF shown  = m_natural.isValid() && m_scaling == ScalingMethod::None ?
            QSizeF(implicitWidth(), implicitHeight()) :
            picture.scaled(size(),
                           m_scaling == ScalingMethod::AspectFill ? Qt::KeepAspectRatioByExpanding :
                                                                    Qt::KeepAspectRatio);
        if (m_scaling != ScalingMethod::Fill) {
            const QRectF whole(
                QPointF((width() - shown.width()) / 2, (height() - shown.height()) / 2), shown);
            target         = whole & boundingRect();
            const qreal sx = picture.width() / shown.width(),
                        sy = picture.height() / shown.height();
            source         = {(target.x() - whole.x()) * sx, (target.y() - whole.y()) * sy,
                              target.width() * sx, target.height() * sy};
        }
        node->setRect(target);
        node->setSourceRect(source);
        node->setFiltering(shown == picture ? QSGTexture::Nearest : QSGTexture::Linear);
        return node;
    }

}
