#pragma once

#include <QColor>
#include <QJSEngine>
#include <QEasingCurve>
#include <QObject>
#include <QSize>
#include <QtQml/qqml.h>

namespace bb::cascades {

    // Marathon's look for the controls: Silica's Theme where Keel is
    // installed, Marathon's default ambience elsewhere.
    class Style : public QObject {
        Q_OBJECT
        QML_ELEMENT
        QML_SINGLETON
        Q_PROPERTY(bool dark READ dark NOTIFY changed)
        Q_PROPERTY(qreal du READ du NOTIFY changed)
        Q_PROPERTY(qreal line READ line NOTIFY changed)
        Q_PROPERTY(bool reduceMotion READ reduceMotion NOTIFY changed)
        Q_PROPERTY(bool pagedScrolling READ pagedScrolling NOTIFY changed)
        Q_PROPERTY(QColor background READ background NOTIFY changed)
        Q_PROPERTY(QColor surface READ surface NOTIFY changed)
        Q_PROPERTY(QColor raised READ raised NOTIFY changed)
        Q_PROPERTY(QColor text READ text NOTIFY changed)
        Q_PROPERTY(QColor secondaryText READ secondaryText NOTIFY changed)
        Q_PROPERTY(QColor hintText READ hintText NOTIFY changed)
        Q_PROPERTY(QColor accent READ accent NOTIFY changed)
        Q_PROPERTY(QColor onAccent READ onAccent NOTIFY changed)
        Q_PROPERTY(QColor error READ error NOTIFY changed)
        Q_PROPERTY(QColor fill READ fill NOTIFY changed)
        Q_PROPERTY(QColor pressedFill READ pressedFill NOTIFY changed)
        Q_PROPERTY(QColor accentFill READ accentFill NOTIFY changed)
        Q_PROPERTY(QColor divider READ divider NOTIFY changed)
        Q_PROPERTY(QColor scrim READ scrim NOTIFY changed)
        Q_PROPERTY(QString fontFamily READ fontFamily NOTIFY changed)
        Q_PROPERTY(int fontWeight READ fontWeight NOTIFY changed)
        Q_PROPERTY(qreal smallText READ smallText NOTIFY changed)
        Q_PROPERTY(qreal bodyText READ bodyText NOTIFY changed)
        Q_PROPERTY(qreal titleText READ titleText NOTIFY changed)

      public:
        static Style *instance();
        static Style *create(QQmlEngine *, QJSEngine *) {
            QJSEngine::setObjectOwnership(instance(), QJSEngine::CppOwnership);
            return instance();
        }

        bool dark() const {
            return m_dark;
        }
        // The app's own choice (Application.themeSupport), over the ambience's.
        void  chooseDark(bool dark);
        void  choosePrimary(const QColor &primary);

        qreal du() const {
            return m_du;
        }
        qreal line() const;
        bool  reduceMotion() const {
            return m_reduceMotion;
        }
        bool pagedScrolling() const {
            return m_pagedScrolling;
        }
        QColor  background() const;
        QColor  surface() const;
        QColor  raised() const;
        QColor  text() const;
        QColor  secondaryText() const;
        QColor  hintText() const;
        QColor  accent() const;
        QColor  onAccent() const;
        QColor  error() const;
        QColor  fill() const;
        QColor  pressedFill() const;
        QColor  accentFill() const;
        QColor  divider() const;
        QColor  scrim() const;
        QString fontFamily() const {
            return m_fontFamily;
        }
        int fontWeight() const;
        // A size in points, eight of which are body text.
        qreal points(qreal points) const;
        qreal smallText() const {
            return points(6.8);
        }
        qreal bodyText() const {
            return points(8);
        }
        qreal titleText() const {
            return points(9);
        }

        // The size of a card in the task switcher.
        QSize coverSize() const;

        // A duration: none where motion is reduced (an e-paper screen too).
        Q_INVOKABLE int ms(int milliseconds) const {
            return m_reduceMotion ? 0 : milliseconds;
        }

      Q_SIGNALS:
        void changed();

      private:
        Style();
        Q_SLOT void followTheme();
        void        setScale(qreal scale);

        QObject    *m_theme          = nullptr;
        bool        m_dark           = true;
        bool        m_scaleFromTheme = false;
        bool        m_chosen         = false;
        bool        m_reduceMotion   = false;
        bool        m_pagedScrolling = false;
        qreal       m_du             = 8;
        QColor      m_accent, m_primary;
        QString     m_fontFamily;
    };

}
