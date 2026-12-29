#include "style.h"
#include "runtime.h"

#include <QFontDatabase>
#include <QGuiApplication>
#include <QQmlComponent>
#include <QQmlProperty>
#include <QScreen>

namespace bb::cascades {

    namespace {
        // What a control reads of Silica's Theme.
        constexpr auto Theme = R"(import QtQuick
import Sailfish.Silica 1.0
QtObject {
    property bool dark: Theme.colorScheme === Theme.LightOnDark
    property color accent: Theme.highlightColor
    property string fontFamily: Theme.fontFamily
    property bool reduceMotion: Theme.reduceMotion
    property bool pagedScrolling: Theme.pagedScrolling
    readonly property size cover: Theme.coverSizeLarge
    readonly property var all: [dark, accent, fontFamily, reduceMotion, pagedScrolling]
})";

        qreal          channel(qreal c) {
            return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4);
        }
        qreal luminance(const QColor &c) {
            return 0.2126 * channel(c.redF()) + 0.7152 * channel(c.greenF()) +
                0.0722 * channel(c.blueF());
        }
        qreal contrast(const QColor &a, const QColor &b) {
            const qreal x = luminance(a), y = luminance(b);
            return (qMax(x, y) + 0.05) / (qMin(x, y) + 0.05);
        }
        QColor withAlpha(QColor c, qreal alpha) {
            c.setAlphaF(alpha);
            return c;
        }
    }

    Style *Style::instance() {
        static auto *style = new Style;
        return style;
    }

    Style::Style()
        : QObject(qApp)
        , m_accent(QStringLiteral("#1de9b6")) {
        // The shell gives its own apps physical pixels and the screen's
        // density; a scaled window has logical pixels of 1/160 inch already.
        bool  known = false;
        qreal dpi   = qEnvironmentVariable("MARATHON_DPI", qEnvironmentVariable("KEEL_SHELL_DPI"))
                          .toDouble(&known);
        const auto *screen = QGuiApplication::primaryScreen();
        if (qgetenv("MARATHON_FORCE_DPI").toDouble() > 0)
            dpi = qgetenv("MARATHON_FORCE_DPI").toDouble();
        else if (!known)
            dpi = screen->devicePixelRatio() > 1 ? 160 : qMax(160., screen->physicalDotsPerInch());
        m_du         = qMax(3., qRound(dpi / 160 * 4 * 2) / 2.);
        m_fontFamily = QFontDatabase::hasFamily(QStringLiteral("Source Sans 3")) ?
            QStringLiteral("Source Sans 3") :
            QGuiApplication::font().family();

        QQmlComponent component(Runtime::engine());
        component.setData(Theme, QUrl());
        m_theme = component.isReady() ? component.create() : nullptr;
        if (m_theme) {
            m_theme->setParent(this);
            QQmlProperty(m_theme, QStringLiteral("all"))
                .connectNotifySignal(this, SLOT(followTheme()));
            followTheme();
        }
        const QString theme = qEnvironmentVariable("CASCADES_THEME").section(u'?', 0, 0);
        if (!theme.isEmpty() && theme != u"default")
            chooseDark(theme == u"dark");
    }

    void Style::followTheme() {
        if (!m_chosen)
            m_dark = m_theme->property("dark").toBool();
        m_accent         = m_theme->property("accent").value<QColor>();
        m_fontFamily     = m_theme->property("fontFamily").toString();
        m_reduceMotion   = m_theme->property("reduceMotion").toBool();
        m_pagedScrolling = m_theme->property("pagedScrolling").toBool();
        Q_EMIT changed();
    }

    void Style::chooseDark(bool dark) {
        m_chosen = true;
        if (m_dark == dark)
            return;
        m_dark = dark;
        Q_EMIT changed();
    }

    void Style::choosePrimary(const QColor &primary) {
        m_primary = primary;
        Q_EMIT changed();
    }

    void Style::setDu(qreal du) {
        m_du = du;
        Q_EMIT changed();
    }

    qreal Style::line() const {
        return qMax(1, qRound(m_du / 8));
    }

    qreal Style::points(qreal points) const {
        return qRound(points * m_du / 2);
    }

    QSize Style::coverSize() const {
        if (m_theme)
            return m_theme->property("cover").toSizeF().toSize();
        const int width = QGuiApplication::primaryScreen()->size().width() * 2 / 5;
        return {width, width * 8 / 5};
    }

    int Style::fontWeight() const {
        return QFont::Light;
    }

    QColor Style::background() const {
        return m_dark ? QColor(0x04, 0x04, 0x04) : QColor(0xf5, 0xf5, 0xf6);
    }

    QColor Style::surface() const {
        return m_dark ? QColor(0x16, 0x17, 0x18) : QColor(0xff, 0xff, 0xff);
    }

    QColor Style::raised() const {
        return m_dark ? QColor(0x28, 0x28, 0x29) : QColor(0xff, 0xff, 0xff);
    }

    QColor Style::text() const {
        return m_dark ? QColor(0xf5, 0xf5, 0xf5) : QColor(0x12, 0x12, 0x13);
    }

    QColor Style::secondaryText() const {
        return m_dark ? QColor(0x9a, 0x9a, 0x9a) : QColor(0x60, 0x60, 0x64);
    }

    QColor Style::hintText() const {
        return m_dark ? QColor(0x8a, 0x8a, 0x8a) : QColor(0x70, 0x70, 0x75);
    }

    QColor Style::accent() const {
        // Moved in lightness until it can be read on the background.
        float  h, s, l;
        QColor accent = m_primary.isValid() ? m_primary : m_accent;
        accent.getHslF(&h, &s, &l);
        while (contrast(accent, background()) < 4.5 && l > 0.02 && l < 0.98) {
            l += m_dark ? 0.02 : -0.02;
            accent = QColor::fromHslF(qMax(0.f, h), s, l);
        }
        return accent;
    }

    QColor Style::onAccent() const {
        return contrast(accent(), Qt::black) > contrast(accent(), Qt::white) ? Qt::black :
                                                                               Qt::white;
    }

    QColor Style::error() const {
        return m_dark ? QColor(0xff, 0x6b, 0x6b) : QColor(0xc6, 0x28, 0x28);
    }

    QColor Style::fill() const {
        return withAlpha(m_dark ? Qt::white : Qt::black, m_dark ? 0.10 : 0.07);
    }

    QColor Style::pressedFill() const {
        return withAlpha(accent(), 0.30);
    }

    QColor Style::accentFill() const {
        return withAlpha(accent(), 0.22);
    }

    QColor Style::divider() const {
        return withAlpha(m_dark ? Qt::white : Qt::black, m_dark ? 0.12 : 0.13);
    }

    QColor Style::scrim() const {
        return withAlpha(Qt::black, 0.6);
    }

}
