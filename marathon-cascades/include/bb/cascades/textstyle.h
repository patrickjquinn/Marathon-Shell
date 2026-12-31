#ifndef BB_CASCADES_TEXTSTYLE_H
#define BB_CASCADES_TEXTSTYLE_H

#include <bb/cascades/color.h>
#include <bb/cascades/object.h>
#include <QFont>
#include <optional>

namespace bb::cascades {

    // What a text looks like. Anything not set comes from the control.
    class BB_EXPORT TextStyle {
        Q_GADGET
      public:
        std::optional<Color> color() const {
            return m_color;
        }
        void setColor(const Color &color) {
            m_color = color;
        }
        QString fontFamily() const {
            return m_fontFamily;
        }
        void setFontFamily(const QString &family) {
            m_fontFamily = family;
        }
        FontWeight::Type fontWeight() const {
            return m_fontWeight;
        }
        void setFontWeight(FontWeight::Type weight) {
            m_fontWeight = weight;
        }
        FontStyle::Type fontStyle() const {
            return m_fontStyle;
        }
        void setFontStyle(FontStyle::Type style) {
            m_fontStyle = style;
        }
        FontSize::Type fontSize() const {
            return m_fontSize;
        }
        void setFontSize(FontSize::Type size) {
            m_fontSize = size;
        }
        float fontSizeValue() const {
            return m_fontSizeValue;
        }
        void setFontSizeValue(float value) {
            m_fontSizeValue = value;
        }
        TextAlign::Type textAlign() const {
            return m_textAlign;
        }
        void setTextAlign(TextAlign::Type align) {
            m_textAlign = align;
        }
        float lineHeight() const {
            return m_lineHeight;
        }
        void setLineHeight(float height) {
            m_lineHeight = height;
        }
        float letterSpacing() const {
            return m_letterSpacing;
        }
        void setLetterSpacing(float spacing) {
            m_letterSpacing = spacing;
        }

        // Every setting here, and the base's where there is none.
        TextStyle over(const TextStyle &base) const;
        QFont     font() const;
        bool      operator==(const TextStyle &other) const;

      private:
        std::optional<Color> m_color;
        QString              m_fontFamily;
        FontWeight::Type     m_fontWeight    = FontWeight::Default;
        FontStyle::Type      m_fontStyle     = FontStyle::Default;
        FontSize::Type       m_fontSize      = FontSize::Default;
        float                m_fontSizeValue = 0;
        TextAlign::Type      m_textAlign     = TextAlign::Default;
        float                m_lineHeight    = 0;
        float                m_letterSpacing = 0;
    };

    class BB_EXPORT TextStyleDefinition : public BaseObject {
        Q_OBJECT
        BB_PROP(bb::cascades::TextStyle, base, Base, {});
        Q_PROPERTY(QVariant color READ colorVariant WRITE setColorVariant RESET resetColor NOTIFY
                       styleChanged)
        BB_PROP(QString, fontFamily, FontFamily, {});
        BB_PROP(bb::cascades::FontWeight::Type, fontWeight, FontWeight, FontWeight::Default);
        BB_PROP(bb::cascades::FontStyle::Type, fontStyle, FontStyle, FontStyle::Default);
        BB_PROP(bb::cascades::FontSize::Type, fontSize, FontSize, FontSize::Default);
        BB_PROP(float, fontSizeValue, FontSizeValue, 0);
        BB_PROP(bb::cascades::TextAlign::Type, textAlign, TextAlign, TextAlign::Default);
        BB_PROP(float, lineHeight, LineHeight, 0);
        BB_PROP(float, letterSpacing, LetterSpacing, 0);
        Q_PROPERTY(bb::cascades::TextStyle style READ style NOTIFY styleChanged)

      public:
        explicit TextStyleDefinition(QObject *parent = nullptr);

        static TextStyleDefinition *create() {
            return new TextStyleDefinition;
        }
        Color    color() const;
        void     setColor(const Color &color);
        void     resetColor();
        QVariant colorVariant() const;
        void     setColorVariant(const QVariant &color);

        // The base with this definition's own settings over it.
        TextStyle style() const;
        void      setStyle(const TextStyle &style);

      Q_SIGNALS:
        void styleChanged();

      private:
        std::optional<Color> m_color;
    };

    class BB_EXPORT SystemDefaults {
      public:
        class BB_EXPORT TextStyles {
          public:
            static TextStyle bigText();
            static TextStyle titleText();
            static TextStyle primaryText();
            static TextStyle subtitleText();
            static TextStyle bodyText();
            static TextStyle smallText();
        };
    };

}

#endif
