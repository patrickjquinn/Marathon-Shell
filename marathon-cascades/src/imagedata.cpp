#include <bb/imagedata.h>

namespace bb {

    ImageData::ImageData(PixelFormat::Type format, int width, int height, int bytesPerLine)
        : m_bytes(qsizetype(bytesPerLine ? bytesPerLine : width * 4) * height, 0)
        , m_format(format)
        , m_width(width)
        , m_height(height)
        , m_bytesPerLine(bytesPerLine ? bytesPerLine : width * 4) {}

    ImageData ImageData::fromPixels(const unsigned char *pixels, PixelFormat::Type format,
                                    int width, int height, int bytesPerLine) {
        ImageData data(format, width, height, bytesPerLine);
        data.m_bytes =
            QByteArray(reinterpret_cast<const char *>(pixels), qsizetype(bytesPerLine) * height);
        return data;
    }

    unsigned char *ImageData::pixels() {
        return reinterpret_cast<unsigned char *>(m_bytes.data());
    }

    const unsigned char *ImageData::constPixels() const {
        return reinterpret_cast<const unsigned char *>(m_bytes.constData());
    }

    PixelFormat::Type ImageData::format() const {
        return m_format;
    }

    int ImageData::width() const {
        return m_width;
    }

    int ImageData::height() const {
        return m_height;
    }

    int ImageData::bytesPerLine() const {
        return m_bytesPerLine;
    }

    bool ImageData::isValid() const {
        return m_format != PixelFormat::Undefined && !m_bytes.isEmpty();
    }

    QImage ImageData::toQImage() const {
        if (!isValid())
            return {};
        // Copied: the picture outlives this buffer.
        return QImage(constPixels(), m_width, m_height, m_bytesPerLine,
                      m_format == PixelFormat::RGBX ? QImage::Format_RGBX8888 :
                                                      QImage::Format_RGBA8888_Premultiplied)
            .copy();
    }

}
