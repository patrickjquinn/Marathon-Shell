#include <bb/cascades/textstyle.h>
#include "style.h"

namespace bb::cascades {

    TextStyle TextStyle::over(const TextStyle &base) const {
        TextStyle out = base;
        if (m_color)
            out.m_color = m_color;
        if (!m_fontFamily.isEmpty())
            out.m_fontFamily = m_fontFamily;
        if (m_fontWeight != FontWeight::Default)
            out.m_fontWeight = m_fontWeight;
        if (m_fontStyle != FontStyle::Default)
            out.m_fontStyle = m_fontStyle;
        if (m_fontSize != FontSize::Default) {
            out.m_fontSize      = m_fontSize;
            out.m_fontSizeValue = m_fontSizeValue;
        }
        if (m_textAlign != TextAlign::Default)
            out.m_textAlign = m_textAlign;
        if (m_lineHeight > 0)
            out.m_lineHeight = m_lineHeight;
        if (m_letterSpacing != 0)
            out.m_letterSpacing = m_letterSpacing;
        return out;
    }

    bool TextStyle::operator==(const TextStyle &other) const {
        return m_color == other.m_color && m_fontFamily == other.m_fontFamily &&
            m_fontWeight == other.m_fontWeight && m_fontStyle == other.m_fontStyle &&
            m_fontSize == other.m_fontSize && m_fontSizeValue == other.m_fontSizeValue &&
            m_textAlign == other.m_textAlign && m_lineHeight == other.m_lineHeight &&
            m_letterSpacing == other.m_letterSpacing;
    }

    QFont TextStyle::font() const {
        const Style *style = Style::instance();
        QFont        font(m_fontFamily.isEmpty() ? style->fontFamily() : m_fontFamily);
        // XXSmall to XXLarge in points; Medium is body text.
        static constexpr qreal sizes[] = {8, 5.5, 6.2, 7, 8, 10, 13, 17};
        qreal                  size    = m_fontSize <= FontSize::XXLarge ? sizes[m_fontSize] : 8;
        if (m_fontSize == FontSize::PointValue && m_fontSizeValue > 0)
            size = m_fontSizeValue;
        else if (m_fontSize == FontSize::PercentageValue && m_fontSizeValue > 0)
            size = 8 * m_fontSizeValue / 100;
        font.setPixelSize(qMax(1, qRound(style->points(size))));
        if (m_fontWeight == FontWeight::Bold)
            font.setWeight(QFont::DemiBold);
        else if (m_fontWeight >= FontWeight::W100)
            font.setWeight(QFont::Weight((m_fontWeight - FontWeight::W100 + 1) * 100));
        else
            font.setWeight(QFont::Weight(style->fontWeight()));
        font.setItalic(m_fontStyle == FontStyle::Italic);
        if (m_letterSpacing != 0)
            font.setLetterSpacing(QFont::PercentageSpacing, 100 * m_letterSpacing);
        return font;
    }

    TextStyleDefinition::TextStyleDefinition(QObject *parent)
        : BaseObject(parent) {
        connect(this, &TextStyleDefinition::baseChanged, this, &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::fontFamilyChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::fontWeightChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::fontStyleChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::fontSizeChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::fontSizeValueChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::textAlignChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::lineHeightChanged, this,
                &TextStyleDefinition::styleChanged);
        connect(this, &TextStyleDefinition::letterSpacingChanged, this,
                &TextStyleDefinition::styleChanged);
    }

    Color TextStyleDefinition::color() const {
        return style().color().value_or(Style::instance()->text());
    }

    void TextStyleDefinition::setColor(const Color &color) {
        if (m_color == color)
            return;
        m_color = color;
        Q_EMIT styleChanged();
    }

    void TextStyleDefinition::resetColor() {
        m_color.reset();
        Q_EMIT styleChanged();
    }

    QVariant TextStyleDefinition::colorVariant() const {
        return QVariant::fromValue(color());
    }

    void TextStyleDefinition::setColorVariant(const QVariant &color) {
        const Color value = Paint::fromVariant(color).color();
        if (value.isValid())
            setColor(value);
        else
            resetColor();
    }

    TextStyle TextStyleDefinition::style() const {
        TextStyle own;
        if (m_color)
            own.setColor(*m_color);
        own.setFontFamily(fontFamily());
        own.setFontWeight(fontWeight());
        own.setFontStyle(fontStyle());
        // A value alone, with no unit, is in points.
        own.setFontSize(fontSize() == FontSize::Default && fontSizeValue() > 0 ?
                            FontSize::PointValue :
                            fontSize());
        own.setFontSizeValue(fontSizeValue());
        own.setTextAlign(textAlign());
        own.setLineHeight(lineHeight());
        own.setLetterSpacing(letterSpacing());
        return own.over(base());
    }

    void TextStyleDefinition::setStyle(const TextStyle &style) {
        setBase(style);
    }

    namespace {
        TextStyle sized(FontSize::Type size, FontWeight::Type weight = FontWeight::Default) {
            TextStyle style;
            style.setFontSize(size);
            style.setFontWeight(weight);
            return style;
        }
    }

    TextStyle SystemDefaults::TextStyles::bigText() {
        return sized(FontSize::XLarge, FontWeight::W200);
    }

    TextStyle SystemDefaults::TextStyles::titleText() {
        return sized(FontSize::Medium, FontWeight::Bold);
    }

    TextStyle SystemDefaults::TextStyles::primaryText() {
        TextStyle style = sized(FontSize::PointValue);
        style.setFontSizeValue(9);
        return style;
    }

    TextStyle SystemDefaults::TextStyles::subtitleText() {
        return sized(FontSize::Small);
    }

    TextStyle SystemDefaults::TextStyles::bodyText() {
        return sized(FontSize::Medium);
    }

    TextStyle SystemDefaults::TextStyles::smallText() {
        return sized(FontSize::XSmall);
    }

}
