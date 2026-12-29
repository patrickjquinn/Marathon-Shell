#include <bb/cascades/controls.h>
#include "input.h"
#include "picture.h"
#include "runtime.h"
#include "style.h"
#include "textitem.h"

#include <QAccessible>
#include <QDesktopServices>

namespace bb::cascades {

    Label::Label(QObject *parent)
        : Control(parent)
        , m_item(new TextItem(item()))
        , m_style(new TextStyleDefinition(this))
        , m_fit(new LabelTextFitProperties(this))
        , m_autoSize(new LabelAutoSizeProperties(this))
        , m_content(new TextContentProperties(this)) {
        setDefaultMargins(1, 0.5);
        const auto restyled = [this] { restyle(); };
        connect(m_style, &TextStyleDefinition::styleChanged, this, restyled);
        connect(m_fit, &LabelTextFitProperties::maxFontSizeValueChanged, this, restyled);
        connect(m_autoSize, &LabelAutoSizeProperties::maxLineCountChanged, this, restyled);
        connect(this, &Label::textChanged, this, restyled);
        connect(this, &Label::textFormatChanged, this, restyled);
        connect(this, &Label::multilineChanged, this, restyled);
        connect(this, &Label::enabledChanged, this, restyled);
        connect(Style::instance(), &Style::changed, this, restyled);
        restyle();
        if (QAccessible::isActive())
            Runtime::createSkin("SpokenSkin", this, item());
    }

    void Label::restyle() {
        TextStyle style = m_style->style();
        if (!isEnabled())
            style.setColor(Style::instance()->hintText());
        if (m_fit->maxFontSizeValue() > 0 && style.fontSize() == FontSize::Default) {
            style.setFontSize(FontSize::PointValue);
            style.setFontSizeValue(qMin(8.f, m_fit->maxFontSizeValue()));
        }
        m_item->setStyle(style);
        m_item->setText(text(), textFormat());
        m_item->setMaximumLines(multiline() ? m_autoSize->maxLineCount() : 1);
        if (m_item->isHtml() && gestureHandlers().isEmpty())
            onTap(this, [this](QPointF at) { follow(at); });
        invalidateLayout();
    }

    void Label::follow(QPointF at) {
        const QUrl link(m_item->linkAt(at));
        if (link.isEmpty())
            return;
        ActiveTextTriggeredEvent event(link);
        if (activeTextHandler())
            Q_EMIT activeTextHandler()->triggered(&event);
        if (!event.isAborted())
            QDesktopServices::openUrl(link);
    }

    QSizeF Label::contentSize(const QSizeF &available) {
        return m_item->sizeIn(available.width());
    }

    void Label::arrange(const QSizeF &size) {
        m_item->setSize({size.width(), size.height()});
        const qreal tall = m_item->sizeIn(size.width()).height();
        // Text sits in the middle of a taller label.
        m_item->setY(qMax(0., (size.height() - tall) / 2));
    }

    ImageView::ImageView(QObject *parent)
        : Control(parent)
        , m_picture(new PictureItem(item())) {
        m_picture->setScaling(m_scaling);
        connect(m_picture, &QQuickItem::implicitWidthChanged, this, &ImageView::invalidateLayout);
        connect(m_picture, &QQuickItem::implicitHeightChanged, this, &ImageView::invalidateLayout);
    }

    QUrl ImageView::imageSource() const {
        return m_picture->source();
    }

    void ImageView::setImageSource(const QUrl &source) {
        if (imageSource() == source)
            return;
        // Relative to the QML file this view is written in.
        const QQmlContext *context = qmlContext(this);
        m_picture->setSource(context && source.isRelative() ? Runtime::resolve(source, this) :
                                                              source);
        Q_EMIT imageSourceChanged(source);
    }

    Image ImageView::image() const {
        return m_picture->image().value<Image>();
    }

    QVariant ImageView::imageVariant() const {
        return m_picture->image();
    }

    void ImageView::setImage(const Image &image) {
        m_picture->setImage(image.isNull() ? QVariant() : QVariant::fromValue(image));
        Q_EMIT imageChanged(imageVariant());
    }

    void ImageView::setImageVariant(const QVariant &image) {
        setImage(image.value<Image>());
    }

    void ImageView::setScalingMethod(ScalingMethod::Type method) {
        if (m_scaling == method)
            return;
        m_scaling = method;
        m_picture->setScaling(method);
        invalidateLayout();
        Q_EMIT scalingMethodChanged(method);
    }

    void ImageView::setFilterColor(const Color &color) {
        m_filter = color;
        m_picture->setFilter(color.toQColor());
        Q_EMIT filterColorChanged(filterColorVariant());
    }

    QSizeF ImageView::contentSize(const QSizeF &available) {
        QSizeF size(m_picture->implicitWidth(), m_picture->implicitHeight());
        if (size.isEmpty())
            return {0, 0};
        // One given side, or too little room, takes the other with it.
        if (preferredWidth() > 0 && preferredHeight() <= 0)
            return {preferredWidth(), size.height() * preferredWidth() / size.width()};
        if (preferredHeight() > 0 && preferredWidth() <= 0)
            return {size.width() * preferredHeight() / size.height(), preferredHeight()};
        if (size.width() > available.width() || size.height() > available.height())
            size.scale(available,
                       m_scaling == ScalingMethod::Fill ? Qt::IgnoreAspectRatio :
                                                          Qt::KeepAspectRatio);
        return size;
    }

    void ImageView::arrange(const QSizeF &size) {
        m_picture->setSize(size);
    }

    void AbstractButton::activate() {
        if (isEnabled())
            Q_EMIT clicked();
    }

    Button::Button(QObject *parent)
        : AbstractButton("ButtonSkin", parent) {
        setDefaultMargins(1, 1);
    }

    ImageButton::ImageButton(QObject *parent)
        : AbstractButton("ImageButtonSkin", parent) {}

    void AbstractToggleButton::activate() {
        if (isEnabled())
            setChecked(!checked());
    }

    ToggleButton::ToggleButton(QObject *parent)
        : AbstractToggleButton("ToggleButtonSkin", parent) {
        setDefaultMargins(1, 1);
    }

    CheckBox::CheckBox(QObject *parent)
        : AbstractToggleButton("CheckBoxSkin", parent) {
        setDefaultMargins(1, 1);
    }

    ImageToggleButton::ImageToggleButton(QObject *parent)
        : AbstractToggleButton("ImageToggleButtonSkin", parent) {}

    QQmlListProperty<QObject> AbstractOptionControl::optionsList() {
        return listProperty<AbstractOptionControl, Option, &AbstractOptionControl::add,
                            &AbstractOptionControl::options>(this);
    }

    void AbstractOptionControl::add(Option *option) {
        insert(m_options.size(), option);
    }

    void AbstractOptionControl::insert(int index, Option *option) {
        if (!option)
            return;
        option->setParent(this);
        m_options.insert(qBound(0, index, m_options.size()), option);
        connect(option, &Option::selectedChanged, this, [this, option] { follow(option); });
        connect(option, &QObject::destroyed, this, [this](QObject *gone) {
            m_options.removeIf([gone](QObject *o) { return o == gone; });
            Q_EMIT optionsChanged();
            tell();
        });
        if (option->selected())
            follow(option);
        Q_EMIT optionsChanged();
    }

    bool AbstractOptionControl::remove(Option *option) {
        if (!m_options.removeOne(option))
            return false;
        disconnect(option, nullptr, this, nullptr);
        option->setParent(nullptr);
        if (m_selected == option)
            m_selected = nullptr;
        Q_EMIT optionsChanged();
        tell();
        return true;
    }

    void AbstractOptionControl::removeAll() {
        for (Option *option : std::exchange(m_options, {})) {
            disconnect(option, nullptr, this, nullptr);
            option->deleteLater();
        }
        m_selected = nullptr;
        Q_EMIT optionsChanged();
        tell();
    }

    void AbstractOptionControl::setSelectedIndex(int index) {
        setSelectedOption(m_options.value(index));
    }

    void AbstractOptionControl::setSelectedOption(Option *option) {
        if (m_selected == option)
            return;
        m_picking  = true;
        m_selected = option;
        for (Option *other : std::as_const(m_options))
            other->setSelected(other == option);
        m_picking = false;
        tell();
    }

    void AbstractOptionControl::follow(Option *option) {
        if (m_picking)
            return;
        if (option->selected()) {
            setSelectedOption(option);
        } else if (m_selected == option) {
            m_selected = nullptr;
            // Another option's binding is often about to take its place.
            QMetaObject::invokeMethod(this, &AbstractOptionControl::tell, Qt::QueuedConnection);
        }
    }

    void AbstractOptionControl::tell() {
        if (m_loading || m_told == m_selected)
            return;
        m_told = m_selected;
        Q_EMIT selectedIndexChanged(selectedIndex());
        Q_EMIT selectedOptionChanged(m_selected);
        Q_EMIT selectedValueChanged(selectedValue());
    }

    void AbstractOptionControl::componentComplete() {
        m_loading = false;
        tell();
        SkinnedControl::componentComplete();
    }

    DropDown::DropDown(QObject *parent)
        : AbstractOptionControl("DropDownSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
    }

    void DropDown::activate() {
        if (isEnabled())
            setExpanded(!expanded());
    }

    RadioGroup::RadioGroup(QObject *parent)
        : AbstractOptionControl("RadioGroupSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
    }

    SegmentedControl::SegmentedControl(QObject *parent)
        : AbstractOptionControl("SegmentedControlSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
    }

    Slider::Slider(QObject *parent)
        : SkinnedControl("SliderSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
        connect(this, &Slider::valueChanged, this, [this](float value) {
            if (m_immediate == value)
                return;
            m_immediate = value;
            Q_EMIT immediateValueChanged(value);
        });
    }

    void Slider::setImmediateValue(float value) {
        value = qBound(qMin(fromValue(), toValue()), value, qMax(fromValue(), toValue()));
        if (m_immediate == value)
            return;
        m_immediate = value;
        Q_EMIT immediateValueChanged(value);
        Q_EMIT valueChanging(value);
    }

    ProgressIndicator::ProgressIndicator(QObject *parent)
        : SkinnedControl("ProgressIndicatorSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
    }

    ActivityIndicator::ActivityIndicator(QObject *parent)
        : SkinnedControl("ActivityIndicatorSkin", parent) {
        connect(this, &ActivityIndicator::runningChanged, this, [this](bool running) {
            if (running)
                Q_EMIT started();
            else
                Q_EMIT stopped();
        });
    }

    Divider::Divider(QObject *parent)
        : SkinnedControl("DividerSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(0, 1);
    }

    Header::Header(QObject *parent)
        : SkinnedControl("HeaderSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
    }

    StandardListItem::StandardListItem(QObject *parent)
        : SkinnedControl("StandardListItemSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
    }

    CustomListItem::CustomListItem(QObject *parent)
        : Control(parent)
        , m_divider(new Divider(this)) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        m_divider->item()->setParentItem(item());
        m_divider->item()->setZ(1);
    }

    void CustomListItem::setContent(Control *content) {
        if (m_content == content)
            return;
        if (m_content)
            m_content->deleteLater();
        m_content = content;
        if (content) {
            content->setParent(this);
            content->item()->setParentItem(item());
        }
        invalidateLayout();
        Q_EMIT contentChanged(content);
    }

    QSizeF CustomListItem::contentSize(const QSizeF &available) {
        // A row of its own is at least a finger high.
        const QSizeF row(0, 11 * Style::instance()->du());
        return m_content ? m_content->measure(available).expandedTo(row) : row;
    }

    void CustomListItem::arrange(const QSizeF &size) {
        if (m_content)
            m_content->place({{0, 0}, size});
        const qreal line = dividerVisible() ? Style::instance()->line() : 0;
        m_divider->setFrame({0, size.height() - line, size.width(), line});
    }

    DateTimePicker::DateTimePicker(QObject *parent)
        : SkinnedControl("DateTimePickerSkin", parent) {
        setHorizontalAlignment(HorizontalAlignment::Fill);
        setDefaultMargins(1, 1);
    }

    void DateTimePicker::step(const QString &part, int by) {
        QDateTime to = value();
        if (part == u"day")
            to = to.addDays(by);
        else if (part == u"month")
            to = to.addMonths(by);
        else if (part == u"year")
            to = to.addYears(by);
        else if (part == u"hour")
            to = to.addSecs(3600 * by);
        else if (part == u"minute")
            to = to.addSecs(qint64(60) * minuteInterval() * by);
        if (minimum().isValid() && to < minimum())
            to = minimum();
        if (maximum().isValid() && to > maximum())
            to = maximum();
        setValue(to);
    }

}
