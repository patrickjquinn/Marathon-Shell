#ifndef BB_CASCADES_CONTROLS_H
#define BB_CASCADES_CONTROLS_H

#include <bb/cascades/container.h>
#include <bb/cascades/textstyle.h>
#include <QDateTime>

namespace bb::cascades {

    class PictureItem;
    class TextItem;

    class BB_EXPORT LabelTextFitProperties : public BaseObject {
        Q_OBJECT
        BB_PROP(float, minFontSizeValue, MinFontSizeValue, 0);
        BB_PROP(float, maxFontSizeValue, MaxFontSizeValue, 0);
        BB_PROP(bb::cascades::LabelAutoSizeFitMode::Type, mode, Mode,
                LabelAutoSizeFitMode::Default);

      public:
        explicit LabelTextFitProperties(QObject *parent)
            : BaseObject(parent) {}
    };

    class BB_EXPORT LabelAutoSizeProperties : public BaseObject {
        Q_OBJECT
        BB_PROP(int, maxLineCount, MaxLineCount, 0);

      public:
        explicit LabelAutoSizeProperties(QObject *parent)
            : BaseObject(parent) {}
    };

    class BB_EXPORT TextContentProperties : public BaseObject {
        Q_OBJECT
        BB_PROP(bb::cascades::TextContentFlag::Types, flags, Flags, {});

      public:
        explicit TextContentProperties(QObject *parent)
            : BaseObject(parent) {}
    };

    class BB_EXPORT ActiveTextTriggeredEvent : public QObject {
        Q_OBJECT
        Q_PROPERTY(QUrl href READ href CONSTANT)
        Q_PROPERTY(QString string READ string CONSTANT)
      public:
        explicit ActiveTextTriggeredEvent(const QUrl &href)
            : m_href(href) {}
        QUrl href() const {
            return m_href;
        }
        QString string() const {
            return m_href.toString();
        }
        // Keeps the link from being opened.
        Q_INVOKABLE void abort() {
            m_aborted = true;
        }
        bool isAborted() const {
            return m_aborted;
        }

      private:
        QUrl m_href;
        bool m_aborted = false;
    };

    class BB_EXPORT ActiveTextHandler : public BaseObject {
        Q_OBJECT
      public:
        explicit ActiveTextHandler(QObject *parent = nullptr)
            : BaseObject(parent) {}
      Q_SIGNALS:
        void triggered(bb::cascades::ActiveTextTriggeredEvent *event);
    };

    class BB_EXPORT Label : public Control {
        Q_OBJECT
        BB_LAYOUT_PROP(QString, text, Text, {});
        BB_LAYOUT_PROP(bb::cascades::TextFormat::Type, textFormat, TextFormat, TextFormat::Auto);
        BB_LAYOUT_PROP(bool, multiline, Multiline, false);
        Q_PROPERTY(bb::cascades::TextStyleDefinition *textStyle READ textStyle CONSTANT)
        Q_PROPERTY(bb::cascades::LabelTextFitProperties *textFit READ textFit CONSTANT)
        Q_PROPERTY(bb::cascades::LabelAutoSizeProperties *autoSize READ autoSize CONSTANT)
        Q_PROPERTY(bb::cascades::TextContentProperties *content READ content CONSTANT)
        BB_OBJECT_PROP(bb::cascades::ActiveTextHandler, activeTextHandler, ActiveTextHandler);

      public:
        explicit Label(QObject *parent = nullptr);

        TextStyleDefinition *textStyle() const {
            return m_style;
        }
        LabelTextFitProperties *textFit() const {
            return m_fit;
        }
        LabelAutoSizeProperties *autoSize() const {
            return m_autoSize;
        }
        TextContentProperties *content() const {
            return m_content;
        }

      protected:
        QSizeF contentSize(const QSizeF &available) override;
        void   arrange(const QSizeF &size) override;

      private:
        void                     restyle();
        void                     follow(QPointF at);

        TextItem                *m_item;
        TextStyleDefinition     *m_style;
        LabelTextFitProperties  *m_fit;
        LabelAutoSizeProperties *m_autoSize;
        TextContentProperties   *m_content;

        BB_BUILDER(Label, Control){
            BB_BUILDER_BODY(Control) BB_BUILD(text, const QString &, setText)
                BB_BUILD(multiline, bool, setMultiline)
                    BB_BUILD(format, TextFormat::Type, setTextFormat) BuilderType &
            textStyle(const TextStyle &style){this->instance().textStyle()->setBase(style);
        return this->builder();
    }
};
BB_BUILDER_END(Label);
static Builder create(const QString &text = {}) {
    return Builder(new Label).text(text);
}
}
;

class BB_EXPORT ImageView : public Control {
    Q_OBJECT
    Q_PROPERTY(QUrl imageSource READ imageSource WRITE setImageSource RESET resetImageSource NOTIFY
                   imageSourceChanged)
    Q_PROPERTY(
        QVariant image READ imageVariant WRITE setImageVariant RESET resetImage NOTIFY imageChanged)
    Q_PROPERTY(bb::cascades::ScalingMethod::Type scalingMethod READ scalingMethod WRITE
                   setScalingMethod NOTIFY scalingMethodChanged)
    BB_PROP(bb::cascades::ImageViewLoadEffect::Type, loadEffect, LoadEffect,
            ImageViewLoadEffect::Default);
    Q_PROPERTY(QVariant filterColor READ filterColorVariant WRITE setFilterColorVariant RESET
                   resetFilterColor NOTIFY filterColorChanged)

  public:
    explicit ImageView(QObject *parent = nullptr);

    QUrl                imageSource() const;
    Image               image() const;
    QVariant            imageVariant() const;
    void                setImageVariant(const QVariant &image);
    ScalingMethod::Type scalingMethod() const {
        return m_scaling;
    }
    Color filterColor() const {
        return m_filter;
    }
    void     setFilterColor(const Color &color);
    QVariant filterColorVariant() const {
        return QVariant::fromValue(m_filter);
    }
    void setFilterColorVariant(const QVariant &color) {
        setFilterColor(Paint::fromVariant(color).color());
    }

  public Q_SLOTS:
    void setImageSource(const QUrl &source);
    void resetImageSource() {
        setImageSource({});
    }
    void setImage(const bb::cascades::Image &image);
    void resetImage() {
        setImage({});
    }
    void resetFilterColor() {
        setFilterColor({});
    }
    void setScalingMethod(bb::cascades::ScalingMethod::Type method);

  Q_SIGNALS:
    void imageSourceChanged(const QUrl &imageSource);
    void imageChanged(const QVariant &image);
    void scalingMethodChanged(bb::cascades::ScalingMethod::Type scalingMethod);
    void filterColorChanged(const QVariant &filterColor);

  protected:
    QSizeF contentSize(const QSizeF &available) override;
    void   arrange(const QSizeF &size) override;

  private:
    PictureItem        *m_picture;
    ScalingMethod::Type m_scaling = ScalingMethod::Fill;
    Color               m_filter;

    BB_BUILDER(ImageView, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(imageSource, const QUrl &, setImageSource)
            BB_BUILD(image, const Image &, setImage)
                BB_BUILD(scalingMethod, ScalingMethod::Type, setScalingMethod)
                    BB_BUILD(loadEffect, ImageViewLoadEffect::Type, setLoadEffect)
                        BB_BUILD(filterColor, const Color &, setFilterColor)
    };
    BB_BUILDER_END(ImageView);
    static Builder create() {
        return Builder(new ImageView);
    }
    static Builder create(const QUrl &source) {
        return Builder(new ImageView).imageSource(source);
    }
};

class BB_EXPORT AbstractButton : public SkinnedControl {
    Q_OBJECT
    BB_PROP(QString, text, Text, {});
    BB_PROP(QUrl, imageSource, ImageSource, {});
    BB_PROP(QVariant, image, ImageVariant, {});

  public:
    void setImage(const Image &image) {
        setImageVariant(QVariant::fromValue(image));
    }
    bool takesTaps() const override {
        return true;
    }
    void activate() override;

  protected:
    using SkinnedControl::SkinnedControl;

  Q_SIGNALS:
    void clicked();

    BB_BUILDER(AbstractButton, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(text, const QString &, setText)
            BB_BUILD(imageSource, const QUrl &, setImageSource)
                BB_BUILD(image, const Image &, setImage) BB_BUILD_SIGNAL(onClicked, clicked())
    };
};

class BB_EXPORT Button : public AbstractButton {
    Q_OBJECT
    BB_PROP(bb::cascades::ControlAppearance::Type, appearance, Appearance,
            ControlAppearance::Default);
    BB_PROP(QVariant, color, ColorVariant, {});

  public:
    explicit Button(QObject *parent = nullptr);
    void setColor(const Color &color) {
        setColorVariant(QVariant::fromValue(color));
    }

    BB_BUILDER(Button, AbstractButton) {
        BB_BUILDER_BODY(AbstractButton) BB_BUILD(appearance, ControlAppearance::Type, setAppearance)
    };
    BB_BUILDER_END(Button);
    static Builder create(const QString &text = {}) {
        return Builder(new Button).text(text);
    }
};

class BB_EXPORT ImageButton : public AbstractButton {
    Q_OBJECT
    BB_PROP(QUrl, defaultImageSource, DefaultImageSource, {});
    BB_PROP(QUrl, pressedImageSource, PressedImageSource, {});
    BB_PROP(QUrl, disabledImageSource, DisabledImageSource, {});
    BB_PROP(QVariant, defaultImage, DefaultImage, {});
    BB_PROP(QVariant, pressedImage, PressedImage, {});
    BB_PROP(QVariant, disabledImage, DisabledImage, {});

  public:
    explicit ImageButton(QObject *parent = nullptr);

    BB_BUILDER(ImageButton, AbstractButton) {
        BB_BUILDER_BODY(AbstractButton) BB_BUILD(defaultImage, const QUrl &, setDefaultImageSource)
            BB_BUILD(pressedImage, const QUrl &, setPressedImageSource)
                BB_BUILD(disabledImage, const QUrl &, setDisabledImageSource)
                    BB_BUILD(defaultImageSource, const QUrl &, setDefaultImageSource)
                        BB_BUILD(pressedImageSource, const QUrl &, setPressedImageSource)
                            BB_BUILD(disabledImageSource, const QUrl &, setDisabledImageSource)
    };
    BB_BUILDER_END(ImageButton);
    BB_CREATE(ImageButton)
};

class BB_EXPORT AbstractToggleButton : public SkinnedControl {
    Q_OBJECT
    BB_PROP(bool, checked, Checked, false);

  public:
    bool isChecked() const {
        return checked();
    }
    bool takesTaps() const override {
        return true;
    }
    void activate() override;

  protected:
    using SkinnedControl::SkinnedControl;

    BB_BUILDER(AbstractToggleButton, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(checked, bool, setChecked)
            BB_BUILD_SIGNAL(onCheckedChanged, checkedChanged(bool))
    };
};

class BB_EXPORT ToggleButton : public AbstractToggleButton {
    Q_OBJECT
  public:
    explicit ToggleButton(QObject *parent = nullptr);

    BB_BUILDER(ToggleButton, AbstractToggleButton) { BB_BUILDER_BODY(AbstractToggleButton) };
    BB_BUILDER_END(ToggleButton);
    BB_CREATE(ToggleButton)
};

class BB_EXPORT CheckBox : public AbstractToggleButton {
    Q_OBJECT
    BB_PROP(QString, text, Text, {});

  public:
    explicit CheckBox(QObject *parent = nullptr);

    BB_BUILDER(CheckBox, AbstractToggleButton) {
        BB_BUILDER_BODY(AbstractToggleButton) BB_BUILD(text, const QString &, setText)
    };
    BB_BUILDER_END(CheckBox);
    BB_CREATE(CheckBox)
};

class BB_EXPORT ImageToggleButton : public AbstractToggleButton {
    Q_OBJECT
    BB_PROP(QUrl, imageSourceDefault, ImageSourceDefault, {});
    BB_PROP(QUrl, imageSourceChecked, ImageSourceChecked, {});
    BB_PROP(QUrl, imageSourcePressedUnchecked, ImageSourcePressedUnchecked, {});
    BB_PROP(QUrl, imageSourcePressedChecked, ImageSourcePressedChecked, {});
    BB_PROP(QUrl, imageSourceDisabledUnchecked, ImageSourceDisabledUnchecked, {});
    BB_PROP(QUrl, imageSourceDisabledChecked, ImageSourceDisabledChecked, {});

  public:
    explicit ImageToggleButton(QObject *parent = nullptr);

    BB_BUILDER(ImageToggleButton, AbstractToggleButton) {
        BB_BUILDER_BODY(AbstractToggleButton)
            BB_BUILD(imageDefault, const QUrl &, setImageSourceDefault)
                BB_BUILD(imageChecked, const QUrl &, setImageSourceChecked)
    };
    BB_BUILDER_END(ImageToggleButton);
    BB_CREATE(ImageToggleButton)
};

class BB_EXPORT Option : public UIObject {
    Q_OBJECT
    BB_PROP(QString, text, Text, {});
    BB_PROP(QString, description, Description, {});
    BB_PROP(QUrl, imageSource, ImageSource, {});
    BB_PROP(QVariant, image, ImageVariant, {});
    BB_PROP(QVariant, value, Value, {});
    BB_PROP(bool, selected, Selected, false);
    BB_PROP(bool, enabled, Enabled, true);

  public:
    explicit Option(QObject *parent = nullptr)
        : UIObject(parent) {}
    bool isSelected() const {
        return selected();
    }

    BB_BUILDER(Option, UIObject) {
        BB_BUILDER_BODY(UIObject) BB_BUILD(text, const QString &, setText)
            BB_BUILD(description, const QString &, setDescription)
                BB_BUILD(imageSource, const QUrl &, setImageSource)
                    BB_BUILD(value, const QVariant &, setValue)
                        BB_BUILD(selected, bool, setSelected) BB_BUILD(enabled, bool, setEnabled)
    };
    BB_BUILDER_END(Option);
    BB_CREATE(Option)
};

// One choice out of a list of Options.
class BB_EXPORT AbstractOptionControl : public SkinnedControl {
    Q_OBJECT
    Q_PROPERTY(QQmlListProperty<QObject> options READ optionsList NOTIFY optionsChanged)
    Q_PROPERTY(int selectedIndex READ selectedIndex WRITE setSelectedIndex RESET resetSelectedIndex
                   NOTIFY selectedIndexChanged)
    Q_PROPERTY(bb::cascades::Option *selectedOption READ selectedOption WRITE setSelectedOption
                   NOTIFY selectedOptionChanged)
    Q_PROPERTY(QVariant selectedValue READ selectedValue NOTIFY selectedValueChanged)
    Q_CLASSINFO("DefaultProperty", "options")

  public:
    QQmlListProperty<QObject> optionsList();
    QList<Option *>           options() const {
        return m_options;
    }
    Q_INVOKABLE void add(bb::cascades::Option *option);
    Q_INVOKABLE void insert(int index, bb::cascades::Option *option);
    Q_INVOKABLE bool remove(bb::cascades::Option *option);
    Q_INVOKABLE void removeAll();
    Q_INVOKABLE int  count() const {
        return m_options.size();
    }
    Q_INVOKABLE bb::cascades::Option *at(int index) const {
        return m_options.value(index);
    }
    Q_INVOKABLE bool isOptionSelected() const {
        return m_selected;
    }
    int selectedIndex() const {
        return m_options.indexOf(m_selected);
    }
    Option *selectedOption() const {
        return m_selected;
    }
    QVariant selectedValue() const {
        return m_selected ? m_selected->value() : QVariant();
    }
    void componentComplete() override;
    bool takesTaps() const override {
        return true;
    }

  public Q_SLOTS:
    void setSelectedIndex(int index);
    void resetSelectedIndex() {
        setSelectedIndex(-1);
    }
    void setSelectedOption(bb::cascades::Option *option);

  Q_SIGNALS:
    void optionsChanged();
    void selectedIndexChanged(int selectedIndex);
    void selectedOptionChanged(bb::cascades::Option *selectedOption);
    void selectedValueChanged(const QVariant &selectedValue);

  protected:
    explicit AbstractOptionControl(const char *skin, QObject *parent)
        : SkinnedControl(skin, parent) {}
    void classBegin() override {
        m_loading = true;
    }

  private:
    void             tell();
    void             follow(Option *option);

    QList<Option *>  m_options;
    QPointer<Option> m_selected, m_told;
    bool             m_loading = false;
    bool             m_picking = false;

    BB_BUILDER(AbstractOptionControl, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(add, Option *, add)
            BB_BUILD_SIGNAL(onSelectedIndexChanged, selectedIndexChanged(int))
                BB_BUILD_SIGNAL(onSelectedOptionChanged,
                                selectedOptionChanged(bb::cascades::Option *))
                    BB_BUILD_SIGNAL(onSelectedValueChanged, selectedValueChanged(QVariant))
    };
};

class BB_EXPORT DropDown : public AbstractOptionControl {
    Q_OBJECT
    BB_PROP(QString, title, Title, {});
    BB_PROP(bool, expanded, Expanded, false);

  public:
    explicit DropDown(QObject *parent = nullptr);
    bool isExpanded() const {
        return expanded();
    }
    void activate() override;

    BB_BUILDER(DropDown, AbstractOptionControl) {
        BB_BUILDER_BODY(AbstractOptionControl) BB_BUILD(title, const QString &, setTitle)
    };
    BB_BUILDER_END(DropDown);
    BB_CREATE(DropDown)
};

class BB_EXPORT RadioGroup : public AbstractOptionControl {
    Q_OBJECT
    BB_PROP(bool, dividersVisible, DividersVisible, true);

  public:
    explicit RadioGroup(QObject *parent = nullptr);

    BB_BUILDER(RadioGroup, AbstractOptionControl) {
        BB_BUILDER_BODY(AbstractOptionControl) BB_BUILD(dividersVisible, bool, setDividersVisible)
    };
    BB_BUILDER_END(RadioGroup);
    BB_CREATE(RadioGroup)
};

class BB_EXPORT SegmentedControl : public AbstractOptionControl {
    Q_OBJECT
  public:
    explicit SegmentedControl(QObject *parent = nullptr);

    BB_BUILDER(SegmentedControl, AbstractOptionControl) { BB_BUILDER_BODY(AbstractOptionControl) };
    BB_BUILDER_END(SegmentedControl);
    BB_CREATE(SegmentedControl)
};

class BB_EXPORT Slider : public SkinnedControl {
    Q_OBJECT
    BB_PROP(float, fromValue, FromValue, 0);
    BB_PROP(float, toValue, ToValue, 1);
    BB_PROP(float, value, Value, 0);
    Q_PROPERTY(float immediateValue READ immediateValue NOTIFY immediateValueChanged)

  public:
    explicit Slider(QObject *parent = nullptr);
    float immediateValue() const {
        return m_immediate;
    }
    // The value under the finger, before it is let go.
    Q_INVOKABLE void setImmediateValue(float value);
    void             setRange(float from, float to) {
        setFromValue(from);
        setToValue(to);
    }
    bool takesTaps() const override {
        return true;
    }

  Q_SIGNALS:
    void immediateValueChanged(float immediateValue);
    void valueChanging(float value);

  private:
    float m_immediate = 0;

    BB_BUILDER(Slider, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(from, float, setFromValue) BB_BUILD(to, float, setToValue)
            BB_BUILD(value, float, setValue) BB_BUILD_SIGNAL(onValueChanged, valueChanged(float))
                BB_BUILD_SIGNAL(onImmediateValueChanged, immediateValueChanged(float))
    };
    BB_BUILDER_END(Slider);
    BB_CREATE(Slider)
};

class BB_EXPORT ProgressIndicator : public SkinnedControl {
    Q_OBJECT
    BB_PROP(float, fromValue, FromValue, 0);
    BB_PROP(float, toValue, ToValue, 1);
    BB_PROP(float, value, Value, 0);
    BB_PROP(bb::cascades::ProgressIndicatorState::Type, state, State,
            ProgressIndicatorState::Progress);

  public:
    explicit ProgressIndicator(QObject *parent = nullptr);

    BB_BUILDER(ProgressIndicator, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(fromValue, float, setFromValue)
            BB_BUILD(toValue, float, setToValue) BB_BUILD(value, float, setValue)
                BB_BUILD(state, ProgressIndicatorState::Type, setState)
    };
    BB_BUILDER_END(ProgressIndicator);
    BB_CREATE(ProgressIndicator)
};

class BB_EXPORT ActivityIndicator : public SkinnedControl {
    Q_OBJECT
    BB_PROP(bool, running, Running, false);

  public:
    explicit ActivityIndicator(QObject *parent = nullptr);
    bool isRunning() const {
        return running();
    }
    Q_INVOKABLE void start() {
        setRunning(true);
    }
    Q_INVOKABLE void stop() {
        setRunning(false);
    }

  Q_SIGNALS:
    void started();
    void stopped();

    BB_BUILDER(ActivityIndicator, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(running, bool, setRunning)
    };
    BB_BUILDER_END(ActivityIndicator);
    BB_CREATE(ActivityIndicator)
};

class BB_EXPORT Divider : public SkinnedControl {
    Q_OBJECT
  public:
    explicit Divider(QObject *parent = nullptr);

    BB_BUILDER(Divider, Control) { BB_BUILDER_BODY(Control) };
    BB_BUILDER_END(Divider);
    BB_CREATE(Divider)
};

class BB_EXPORT Header : public SkinnedControl {
    Q_OBJECT
    BB_PROP(QString, title, Title, {});
    BB_PROP(QString, subtitle, Subtitle, {});

  public:
    explicit Header(QObject *parent = nullptr);

    BB_BUILDER(Header, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(title, const QString &, setTitle)
            BB_BUILD(subtitle, const QString &, setSubtitle)
    };
    BB_BUILDER_END(Header);
    BB_CREATE(Header)
};

class BB_EXPORT StandardListItem : public SkinnedControl {
    Q_OBJECT
    BB_PROP(QString, title, Title, {});
    BB_PROP(QString, description, Description, {});
    BB_PROP(QString, status, Status, {});
    BB_PROP(QUrl, imageSource, ImageSource, {});
    BB_PROP(QVariant, image, ImageVariant, {});
    BB_PROP(bool, imageSpaceReserved, ImageSpaceReserved, false);
    BB_PROP(bb::cascades::TextFormat::Type, textFormat, TextFormat, TextFormat::Auto);

  public:
    explicit StandardListItem(QObject *parent = nullptr);
    void setImage(const Image &image) {
        setImageVariant(QVariant::fromValue(image));
    }

    BB_BUILDER(StandardListItem, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(title, const QString &, setTitle)
            BB_BUILD(description, const QString &, setDescription)
                BB_BUILD(status, const QString &, setStatus)
                    BB_BUILD(imageSource, const QUrl &, setImageSource)
                        BB_BUILD(image, const Image &, setImage)
    };
    BB_BUILDER_END(StandardListItem);
    static Builder create(const QString &title = {}) {
        return Builder(new StandardListItem).title(title);
    }
};

// Any content as a list item, with the list's divider.
class BB_EXPORT CustomListItem : public Control {
    Q_OBJECT
    Q_PROPERTY(bb::cascades::Control *content READ content WRITE setContent NOTIFY contentChanged)
    BB_LAYOUT_PROP(bool, dividerVisible, DividerVisible, true);
    BB_PROP(bb::cascades::HighlightAppearance::Type, highlightAppearance, HighlightAppearance,
            HighlightAppearance::Default);
    Q_CLASSINFO("DefaultProperty", "content")

  public:
    explicit CustomListItem(QObject *parent = nullptr);
    Control *content() const {
        return m_content;
    }
    void setContent(bb::cascades::Control *content);

  Q_SIGNALS:
    void contentChanged(bb::cascades::Control *content);

  protected:
    QSizeF contentSize(const QSizeF &available) override;
    void   arrange(const QSizeF &size) override;

  private:
    QPointer<Control> m_content;
    Divider          *m_divider;

    BB_BUILDER(CustomListItem, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(content, Control *, setContent)
            BB_BUILD(dividerVisible, bool, setDividerVisible)
    };
    BB_BUILDER_END(CustomListItem);
    BB_CREATE(CustomListItem)
};

class BB_EXPORT DateTimePicker : public SkinnedControl {
    Q_OBJECT
    BB_PROP(QString, title, Title, {});
    BB_PROP(bb::cascades::DateTimePickerMode::Type, mode, Mode, DateTimePickerMode::Date);
    BB_PROP(QDateTime, value, Value, QDateTime::currentDateTime());
    BB_PROP(QDateTime, minimum, Minimum, {});
    BB_PROP(QDateTime, maximum, Maximum, {});
    BB_PROP(int, minuteInterval, MinuteInterval, 1);
    BB_PROP(bool, expanded, Expanded, false);

  public:
    explicit DateTimePicker(QObject *parent = nullptr);
    bool isExpanded() const {
        return expanded();
    }
    // Moves the value by one step of a part ("day", "month", "year",
    // "hour", "minute"), kept in the allowed range.
    Q_INVOKABLE void step(const QString &part, int by);
    bool             takesTaps() const override {
        return true;
    }
    void activate() override {
        setExpanded(!expanded());
    }

    BB_BUILDER(DateTimePicker, Control) {
        BB_BUILDER_BODY(Control) BB_BUILD(title, const QString &, setTitle)
            BB_BUILD(mode, DateTimePickerMode::Type, setMode)
                BB_BUILD(value, const QDateTime &, setValue)
    };
    BB_BUILDER_END(DateTimePicker);
    BB_CREATE(DateTimePicker)
};
}

#endif
