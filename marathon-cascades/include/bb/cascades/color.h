#ifndef BB_CASCADES_COLOR_H
#define BB_CASCADES_COLOR_H

#include <bb/ImageData>
#include <bb/cascades/enums.h>
#include <QByteArray>
#include <QColor>
#include <QImage>
#include <QPointer>
#include <QSize>

namespace bb::cascades {

    class BB_EXPORT Color {
        Q_GADGET
        Q_PROPERTY(float red READ red)
        Q_PROPERTY(float green READ green)
        Q_PROPERTY(float blue READ blue)
        Q_PROPERTY(float alpha READ alpha)

      public:
        Color() = default;
        Color(const QColor &color)
            : m_color(color) {}

        static Color fromARGB(unsigned int argb) {
            return QColor::fromRgba(argb);
        }
        static Color fromRGBA(float r, float g, float b, float a = 1) {
            return QColor::fromRgbF(r, g, b, a);
        }

        float red() const {
            return m_color.redF();
        }
        float green() const {
            return m_color.greenF();
        }
        float blue() const {
            return m_color.blueF();
        }
        float alpha() const {
            return m_color.alphaF();
        }
        bool isValid() const {
            return m_color.isValid();
        }
        QColor toQColor() const {
            return m_color;
        }
        Q_INVOKABLE QString toString() const {
            return m_color.name(QColor::HexArgb);
        }
        bool operator==(const Color &other) const {
            return m_color == other.m_color;
        }
        bool operator!=(const Color &other) const {
            return !(*this == other);
        }

        static const Color White, Black, Gray, LightGray, DarkGray, Red, DarkRed, Green, DarkGreen,
            Blue, DarkBlue, Yellow, DarkYellow, Cyan, DarkCyan, Magenta, DarkMagenta, Transparent;

      private:
        QColor m_color;
    };

    // Encoded bytes, or pixels, for ImageView.image and friends.
    class BB_EXPORT Image {
        Q_GADGET
        Q_PROPERTY(QUrl source READ source)
      public:
        Image() = default;
        Image(const QUrl &url)
            : m_source(url) {}
        Image(const QString &url)
            : m_source(url) {}
        Image(const char *url)
            : m_source(QString::fromUtf8(url)) {}
        Image(const QByteArray &encoded)
            : m_image(QImage::fromData(encoded)) {}
        Image(const bb::ImageData &pixels)
            : m_image(pixels.toQImage()) {}
        Image(const QImage &image)
            : m_image(image) {}

        QUrl source() const {
            return m_source;
        }
        QImage toQImage() const {
            return m_image;
        }
        bool isNull() const {
            return m_source.isEmpty() && m_image.isNull();
        }
        bool operator==(const Image &other) const {
            return m_source == other.m_source && m_image.cacheKey() == other.m_image.cacheKey();
        }

      private:
        QUrl   m_source;
        QImage m_image;
    };

    class BB_EXPORT ImagePaint {
        Q_GADGET
      public:
        ImagePaint() = default;
        ImagePaint(const QUrl &source, RepeatPattern::Type repeat = RepeatPattern::Fill)
            : m_image(source)
            , m_repeat(repeat) {}
        ImagePaint(const Image &image, RepeatPattern::Type repeat = RepeatPattern::Fill)
            : m_image(image)
            , m_repeat(repeat) {}

        Image image() const {
            return m_image;
        }
        QUrl imageSource() const {
            return m_image.source();
        }
        RepeatPattern::Type repeatPattern() const {
            return m_repeat;
        }
        bool operator==(const ImagePaint &other) const {
            return m_image == other.m_image && m_repeat == other.m_repeat;
        }

      private:
        Image               m_image;
        RepeatPattern::Type m_repeat = RepeatPattern::Fill;
    };

    // A container's background: a colour or a picture.
    class BB_EXPORT Paint {
        Q_GADGET
      public:
        Paint() = default;
        Paint(const Color &color)
            : m_color(color) {}
        Paint(const ImagePaint &image)
            : m_image(image) {}

        // From what QML assigns: a Color, a colour name or an ImagePaintDefinition.
        static Paint fromVariant(const QVariant &value);

        Color        color() const {
            return m_color;
        }
        ImagePaint imagePaint() const {
            return m_image;
        }
        bool operator==(const Paint &other) const {
            return m_color == other.m_color && m_image == other.m_image;
        }

      private:
        Color      m_color;
        ImagePaint m_image;
    };

}

#endif
