#pragma once

#include <bb/cascades/color.h>
#include <QQuickItem>
#include <QtQml/qqml.h>

namespace bb::cascades {

    namespace Picture {
        // The size a picture has on its own, read from its header.
        QSize naturalSize(const QUrl &file);
        // The decoded picture, cached. A size shrinks it to cover that size.
        QImage load(const QUrl &file, const QSize &cover = {});
        // A paint drawn at a size: stretched, tiled or sliced.
        QImage background(const ImagePaint &paint, const QObject *from, const QSize &size);
        // An icon in one tone, in another colour; anything else as it is.
        QImage tinted(const QImage &image, const QColor &color);
    }

    // Shows a picture. Files are decoded off the GUI thread unless small.
    class PictureItem : public QQuickItem {
        Q_OBJECT
        QML_NAMED_ELEMENT(Picture)
        Q_PROPERTY(QUrl source READ source WRITE setSource NOTIFY sourceChanged)
        Q_PROPERTY(QVariant image READ image WRITE setImage NOTIFY sourceChanged)
        Q_PROPERTY(QColor tint READ tint WRITE setTint NOTIFY tintChanged)
        Q_PROPERTY(bool ready READ isReady NOTIFY loaded)

      public:
        explicit PictureItem(QQuickItem *parent = nullptr);

        QUrl source() const {
            return m_source;
        }
        void     setSource(const QUrl &source);
        QVariant image() const {
            return m_image;
        }
        void   setImage(const QVariant &image);
        QColor tint() const {
            return m_tint;
        }
        // Recolours an icon in one tone.
        void setTint(const QColor &tint);
        // Multiplies every pixel, whatever the picture.
        void setFilter(const QColor &filter);
        void setScaling(ScalingMethod::Type scaling);
        bool isReady() const {
            return !m_pixels.isNull();
        }
        QSize naturalSize() const {
            return m_natural;
        }

      Q_SIGNALS:
        void sourceChanged();
        void tintChanged();
        void loaded();

      protected:
        void     updatePolish() override;
        QSGNode *updatePaintNode(QSGNode *old, UpdatePaintNodeData *) override;
        void     geometryChange(const QRectF &now, const QRectF &before) override;
        void     itemChange(ItemChange change, const ItemChangeData &data) override;

      private:
        void                show(const QImage &pixels);
        void                setNatural(const QSize &size);

        QUrl                m_source, m_file;
        QVariant            m_image;
        QColor              m_tint, m_filter;
        ScalingMethod::Type m_scaling = ScalingMethod::AspectFit;
        QSize               m_natural, m_wanted;
        QImage              m_pixels;
        int                 m_request = 0;
        bool                m_changed = false;
    };

}
