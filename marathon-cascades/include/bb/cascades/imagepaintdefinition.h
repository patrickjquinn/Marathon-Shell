#ifndef BB_CASCADES_IMAGEPAINTDEFINITION_H
#define BB_CASCADES_IMAGEPAINTDEFINITION_H

#include <bb/cascades/object.h>

namespace bb::cascades {

    class BB_EXPORT ImagePaintDefinition : public UIObject {
        Q_OBJECT
        BB_PROP(QUrl, imageSource, ImageSource, {});
        BB_PROP(bb::cascades::RepeatPattern::Type, repeatPattern, RepeatPattern,
                RepeatPattern::Fill);
        Q_PROPERTY(bb::cascades::ImagePaint imagePaint READ imagePaint NOTIFY imagePaintChanged)

      public:
        explicit ImagePaintDefinition(QObject *parent = nullptr);
        ImagePaint imagePaint() const;

      Q_SIGNALS:
        void imagePaintChanged();
    };

    BB_ENUM(ResourceState, Unspecified, Loading, Loaded, Error);

    // Reads a picture ahead of the views that show it.
    class BB_EXPORT ImageTracker : public UIObject {
        Q_OBJECT
        Q_PROPERTY(QUrl imageSource READ imageSource WRITE setImageSource NOTIFY imageSourceChanged)
        Q_PROPERTY(bb::cascades::Image image READ image NOTIFY stateChanged)
        Q_PROPERTY(bb::cascades::ResourceState::Type state READ state NOTIFY stateChanged)
        Q_PROPERTY(int width READ width NOTIFY stateChanged)
        Q_PROPERTY(int height READ height NOTIFY stateChanged)

      public:
        explicit ImageTracker(QObject *parent = nullptr)
            : UIObject(parent) {}
        explicit ImageTracker(const QUrl &source, QObject *parent = nullptr);
        QUrl imageSource() const {
            return m_source;
        }
        void  setImageSource(const QUrl &source);
        Image image() const {
            return m_source;
        }
        ResourceState::Type state() const {
            return m_state;
        }
        int width() const {
            return m_size.width();
        }
        int height() const {
            return m_size.height();
        }

      Q_SIGNALS:
        void imageSourceChanged(const QUrl &imageSource);
        void stateChanged(bb::cascades::ResourceState::Type state);

      private:
        QUrl                m_source;
        QSize               m_size{0, 0};
        ResourceState::Type m_state = ResourceState::Unspecified;
    };

}

#endif
