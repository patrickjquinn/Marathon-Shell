#ifndef BB_IMAGEDATA_H
#define BB_IMAGEDATA_H

#include <bb/global.h>
#include <QImage>

namespace bb {

    BB_ENUM(PixelFormat, Undefined, RGBA_Premultiplied, RGBX);

    // An owned buffer of RGBA bytes.
    class BB_EXPORT ImageData {
      public:
        ImageData() = default;
        ImageData(PixelFormat::Type format, int width, int height, int bytesPerLine = 0);

        static ImageData     fromPixels(const unsigned char *pixels, PixelFormat::Type format,
                                        int width, int height, int bytesPerLine);

        unsigned char       *pixels();
        const unsigned char *constPixels() const;
        PixelFormat::Type    format() const;
        int                  width() const;
        int                  height() const;
        int                  bytesPerLine() const;
        bool                 isValid() const;
        QImage               toQImage() const;

      private:
        QByteArray        m_bytes;
        PixelFormat::Type m_format       = PixelFormat::Undefined;
        int               m_width        = 0;
        int               m_height       = 0;
        int               m_bytesPerLine = 0;
    };

}

#endif
