#include <bb/cascades/imagepaintdefinition.h>
#include "picture.h"
#include "runtime.h"
#include "style.h"

namespace bb::cascades {

    const Color Color::White       = QColor(255, 255, 255);
    const Color Color::Black       = QColor(0, 0, 0);
    const Color Color::Gray        = QColor(128, 128, 128);
    const Color Color::LightGray   = QColor(192, 192, 192);
    const Color Color::DarkGray    = QColor(100, 100, 100);
    const Color Color::Red         = QColor(255, 0, 0);
    const Color Color::DarkRed     = QColor(128, 0, 0);
    const Color Color::Green       = QColor(0, 255, 0);
    const Color Color::DarkGreen   = QColor(0, 128, 0);
    const Color Color::Blue        = QColor(0, 0, 255);
    const Color Color::DarkBlue    = QColor(0, 0, 128);
    const Color Color::Yellow      = QColor(255, 255, 0);
    const Color Color::DarkYellow  = QColor(128, 128, 0);
    const Color Color::Cyan        = QColor(0, 255, 255);
    const Color Color::DarkCyan    = QColor(0, 128, 128);
    const Color Color::Magenta     = QColor(255, 0, 255);
    const Color Color::DarkMagenta = QColor(128, 0, 128);
    const Color Color::Transparent = QColor(0, 0, 0, 0);

    Paint       Paint::fromVariant(const QVariant &value) {
        if (const auto *definition = qobject_cast<ImagePaintDefinition *>(value.value<QObject *>()))
            return definition->imagePaint();
        if (value.metaType() == QMetaType::fromType<Paint>())
            return value.value<Paint>();
        if (value.metaType() == QMetaType::fromType<ImagePaint>())
            return value.value<ImagePaint>();
        if (value.metaType() == QMetaType::fromType<Color>())
            return value.value<Color>();
        return Color(value.value<QColor>());
    }

    BaseObject::BaseObject(QObject *parent)
        : QObject(parent) {}

    void BaseObject::componentComplete() {
        Q_EMIT creationCompleted();
    }

    UIObject::UIObject(QObject *parent)
        : BaseObject(parent) {}

    UIConfig *UIObject::ui() const {
        return Runtime::ui();
    }

    AccessibilityProperties *UIObject::accessibility() {
        if (!m_accessibility) {
            m_accessibility = new AccessibilityProperties(this);
            accessibilityWanted();
        }
        return m_accessibility;
    }

    void UIObject::setAccessibility(AccessibilityProperties *accessibility) {
        if (!accessibility || m_accessibility == accessibility)
            return;
        accessibility->setParent(this);
        m_accessibility = accessibility;
        accessibilityWanted();
        Q_EMIT accessibilityChanged(accessibility);
    }

    bool AccessibilityProperties::activate() {
        bool told = false;
        for (QObject *object : std::as_const(m_specializations))
            if (auto *specialization = qobject_cast<ComponentA11ySpecialization *>(object)) {
                ComponentA11yActivationEvent event;
                QQmlEngine::setObjectOwnership(&event, QQmlEngine::CppOwnership);
                Q_EMIT specialization->activationRequested(&event);
                told = true;
            }
        return told;
    }

    void UIObject::addAttachedObject(QObject *object) {
        object->setParent(this);
        m_attachedObjects << object;
        connect(object, &QObject::destroyed, this,
                [this](QObject *gone) { m_attachedObjects.removeOne(gone); });
        Q_EMIT attachedObjectAdded(object);
    }

    QQmlListProperty<QObject> UIObject::attachedObjectsList() {
        return listProperty<UIObject, QObject, &UIObject::addAttachedObject,
                            &UIObject::attachedObjects>(this);
    }

    UIPalette::UIPalette(QObject *parent)
        : QObject(parent) {
        connect(Style::instance(), &Style::changed, this, &UIPalette::changed);
    }
    Color UIPalette::background() const {
        return Style::instance()->background();
    }
    Color UIPalette::plain() const {
        return Style::instance()->surface();
    }
    Color UIPalette::plainBase() const {
        return Style::instance()->raised();
    }
    Color UIPalette::primary() const {
        return Style::instance()->accent();
    }
    Color UIPalette::primaryBase() const {
        return Style::instance()->accent();
    }
    Color UIPalette::primaryDark() const {
        return Style::instance()->accent().darker(130);
    }
    Color UIPalette::primarySoft() const {
        return Style::instance()->accentFill();
    }
    Color UIPalette::text() const {
        return Style::instance()->text();
    }
    Color UIPalette::textOnPrimary() const {
        return Style::instance()->onAccent();
    }
    Color UIPalette::secondaryText() const {
        return Style::instance()->secondaryText();
    }

    UIConfig::UIConfig(QObject *parent)
        : QObject(parent)
        , m_palette(new UIPalette(this)) {
        connect(Style::instance(), &Style::changed, this,
                [this] { Q_EMIT dduFactorChanged(dduFactor()); });
    }

    float UIConfig::du(float units) const {
        return units * dduFactor();
    }

    float UIConfig::sdu(float units) const {
        return qRound(units * dduFactor());
    }

    float UIConfig::dduFactor() const {
        return Style::instance()->du();
    }

    ImagePaintDefinition::ImagePaintDefinition(QObject *parent)
        : UIObject(parent) {
        connect(this, &ImagePaintDefinition::imageSourceChanged, this,
                &ImagePaintDefinition::imagePaintChanged);
        connect(this, &ImagePaintDefinition::repeatPatternChanged, this,
                &ImagePaintDefinition::imagePaintChanged);
    }

    ImagePaint ImagePaintDefinition::imagePaint() const {
        return {imageSource(), repeatPattern()};
    }

    ImageTracker::ImageTracker(const QUrl &source, QObject *parent)
        : UIObject(parent) {
        setImageSource(source);
    }

    void ImageTracker::setImageSource(const QUrl &source) {
        if (m_source == source)
            return;
        m_source = source;
        m_size   = Picture::naturalSize(Runtime::resolve(source, this));
        m_state  = m_size.isValid() ? ResourceState::Loaded : ResourceState::Error;
        Q_EMIT imageSourceChanged(source);
        Q_EMIT stateChanged(m_state);
    }

}
