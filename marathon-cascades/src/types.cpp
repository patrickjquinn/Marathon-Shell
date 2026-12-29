#include <bb/cascades/animation.h>
#include <bb/cascades/application.h>
#include <bb/cascades/imagepaintdefinition.h>
#include <bb/cascades/invocation.h>
#include <bb/cascades/listview.h>
#include <bb/cascades/multimedia/camera.h>
#include <bb/cascades/pane.h>
#include <bb/cascades/pickers/filepicker.h>
#include <bb/cascades/textcontrols.h>
#include <bb/data/dataaccess.h>
#include <bb/device/device.h>
#include <bb/platform/notification.h>
#include <bb/system/clipboard.h>
#include <bb/system/dialogs.h>
#include "runtime.h"
#include "style.h"

namespace bb::cascades {

    // The Color, SystemDefaults and Application of QML. A property's name may
    // start with a capital there, as Cascades' do.
    class ColorFactory : public QObject {
        Q_OBJECT
#define COLOR(Name)                                                                                \
    Q_PROPERTY(bb::cascades::Color Name READ get##Name CONSTANT)                                   \
  public:                                                                                          \
    Color get##Name() const {                                                                      \
        return Color::Name;                                                                        \
    }                                                                                              \
                                                                                                   \
  private:
        COLOR(White)
        COLOR(Black)
        COLOR(Gray)
        COLOR(LightGray)
        COLOR(DarkGray)
        COLOR(Red)
        COLOR(DarkRed)
        COLOR(Green)
        COLOR(DarkGreen)
        COLOR(Blue)
        COLOR(DarkBlue)
        COLOR(Yellow)
        COLOR(DarkYellow)
        COLOR(Cyan)
        COLOR(DarkCyan)
        COLOR(Magenta)
        COLOR(DarkMagenta)
        COLOR(Transparent)
#undef COLOR

      public:
        Q_INVOKABLE QVariant create(const QString &code) const {
            const QColor color(code);
            if (!color.isValid())
                qCWarning(lcCascades) << "Color.create: not a colour:" << code;
            return QVariant::fromValue(Color(color));
        }
        Q_INVOKABLE QVariant create(float r, float g, float b, float a = 1) const {
            return QVariant::fromValue(Color::fromRGBA(r, g, b, a));
        }
    };

    class TextStyleFactory : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::TextStyle BigText READ big CONSTANT)
        Q_PROPERTY(bb::cascades::TextStyle TitleText READ title CONSTANT)
        Q_PROPERTY(bb::cascades::TextStyle PrimaryText READ primary CONSTANT)
        Q_PROPERTY(bb::cascades::TextStyle SubtitleText READ subtitle CONSTANT)
        Q_PROPERTY(bb::cascades::TextStyle BodyText READ body CONSTANT)
        Q_PROPERTY(bb::cascades::TextStyle NormalText READ body CONSTANT)
        Q_PROPERTY(bb::cascades::TextStyle SmallText READ small CONSTANT)

      public:
        using QObject::QObject;
        TextStyle big() const {
            return SystemDefaults::TextStyles::bigText();
        }
        TextStyle title() const {
            return SystemDefaults::TextStyles::titleText();
        }
        TextStyle primary() const {
            return SystemDefaults::TextStyles::primaryText();
        }
        TextStyle subtitle() const {
            return SystemDefaults::TextStyles::subtitleText();
        }
        TextStyle body() const {
            return SystemDefaults::TextStyles::bodyText();
        }
        TextStyle small() const {
            return SystemDefaults::TextStyles::smallText();
        }
    };

    class PaintFactory : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::Color ContainerBackground READ background NOTIFY changed)
      public:
        explicit PaintFactory(QObject *parent)
            : QObject(parent) {
            connect(Style::instance(), &Style::changed, this, &PaintFactory::changed);
        }
        Color background() const {
            return Style::instance()->background();
        }
      Q_SIGNALS:
        void changed();
    };

    class DefaultsFactory : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::TextStyleFactory *TextStyles READ styles CONSTANT)
        Q_PROPERTY(bb::cascades::PaintFactory *Paints READ paints CONSTANT)
      public:
        TextStyleFactory *styles() const {
            return m_styles;
        }
        PaintFactory *paints() const {
            return m_paints;
        }

      private:
        TextStyleFactory *m_styles = new TextStyleFactory(this);
        PaintFactory     *m_paints = new PaintFactory(this);
    };

    // qsTr("...") + Retranslate.onLanguageChanged: nothing to add to the text,
    // but a reason to read it again.
    class Retranslate : public QObject {
        Q_OBJECT
        Q_PROPERTY(QString onLanguageChanged READ nothing NOTIFY languageChanged)
        Q_PROPERTY(QString onLocaleOrLanguageChanged READ nothing NOTIFY languageChanged)
      public:
        Retranslate() {
            connect(&m_locale, &LocaleHandler::systemLanguageChanged, this,
                    &Retranslate::languageChanged);
        }
        QString nothing() const {
            return {};
        }
      Q_SIGNALS:
        void languageChanged();

      private:
        LocaleHandler m_locale;
    };

    namespace {
        constexpr auto Uri = "bb.cascades";

        template <typename T>
        void type(const char *name, const char *uri = Uri) {
            qmlRegisterType<T>(uri, 1, 0, name);
        }
        template <typename T>
        void base(const char *name) {
            qmlRegisterUncreatableType<T>(Uri, 1, 0, name, QStringLiteral("a base type"));
        }
        template <typename T>
        void holder(const char *name, const char *uri = Uri) {
            qmlRegisterUncreatableMetaObject(T::staticMetaObject, uri, 1, 0, name,
                                             QStringLiteral("an enum"));
        }
    }

    void Runtime::registerTypes() {
        QMetaType::registerConverter<Color, QColor>(&Color::toQColor);
        QMetaType::registerConverter<Color, QString>(&Color::toString);
        QMetaType::registerConverter<QColor, Color>(
            [](const QColor &color) { return Color(color); });
        QMetaType::registerConverter<QString, Color>(
            [](const QString &name) { return Color(QColor(name)); });

        qmlRegisterModule(Uri, 1, 4);

#define TYPE(T) type<T>(#T)
        TYPE(AbsoluteLayout);
        TYPE(AbsoluteLayoutProperties);
        TYPE(ActionItem);
        TYPE(ActionSet);
        TYPE(ActiveTextHandler);
        TYPE(ActivityIndicator);
        TYPE(ArrayDataModel);
        TYPE(Button);
        TYPE(CheckBox);
        TYPE(ComponentDefinition);
        TYPE(Container);
        TYPE(ComponentA11ySpecialization);
        TYPE(ContextMenuHandler);
        TYPE(ControlDelegate);
        TYPE(CustomA11yObject);
        TYPE(CustomControl);
        TYPE(CustomListItem);
        TYPE(DateTimePicker);
        TYPE(Delegate);
        TYPE(DeleteActionItem);
        TYPE(DeviceShortcut);
        TYPE(Dialog);
        TYPE(Divider);
        TYPE(DockLayout);
        TYPE(DoubleTapHandler);
        TYPE(DropDown);
        TYPE(FreeFormTitleBarKindProperties);
        TYPE(GridLayout);
        TYPE(GridListLayout);
        TYPE(GroupDataModel);
        TYPE(Header);
        TYPE(FadeTransition);
        TYPE(HelpActionItem);
        TYPE(ImageButton);
        TYPE(ImagePaintDefinition);
        TYPE(ImageToggleButton);
        TYPE(ImageTracker);
        TYPE(ImageView);
        TYPE(Invocation);
        TYPE(InvokeActionItem);
        TYPE(InvokeHandler);
        TYPE(InvokeQuery);
        TYPE(KeyListener);
        TYPE(Label);
        TYPE(LayoutUpdateHandler);
        TYPE(ListItemComponent);
        TYPE(ListScrollStateHandler);
        TYPE(ListView);
        TYPE(LongPressHandler);
        TYPE(MenuDefinition);
        TYPE(MultiCover);
        TYPE(MultiSelectActionItem);
        TYPE(MultiSelectHandler);
        TYPE(NavigationPane);
        TYPE(NavigationPaneProperties);
        TYPE(Option);
        TYPE(OrientationHandler);
        TYPE(Page);
        TYPE(ParallelAnimation);
        TYPE(PinchHandler);
        TYPE(ProgressIndicator);
        TYPE(RadioGroup);
        TYPE(RotateTransition);
        TYPE(ScaleTransition);
        TYPE(SceneCover);
        TYPE(ScrollView);
        TYPE(ScrollViewProperties);
        TYPE(SegmentedControl);
        TYPE(SequentialAnimation);
        TYPE(SettingsActionItem);
        TYPE(Sheet);
        TYPE(Shortcut);
        TYPE(Slider);
        TYPE(StackLayout);
        TYPE(StackLayoutProperties);
        TYPE(StackListLayout);
        TYPE(StandardListItem);
        TYPE(SystemShortcut);
        TYPE(Tab);
        TYPE(TabbedPane);
        TYPE(TapHandler);
        TYPE(TextArea);
        TYPE(TextField);
        TYPE(TextFieldTitleBarKindProperties);
        TYPE(TextStyleDefinition);
        TYPE(ToggleButton);
        TYPE(TranslateTransition);
        TYPE(Validator);
        TYPE(XmlDataModel);
#undef TYPE
        type<ImplicitAnimationSwitch>("ImplicitAnimationController");
        qmlRegisterType<TitleBar>(Uri, 1, 0, "TitleBar");

#define BASE(T) base<T>(#T)
        BASE(AbstractActionItem);
        BASE(AbstractPane);
        BASE(AbstractTitleBarKindProperties);
        BASE(AccessibilityProperties);
        BASE(AbstractShortcut);
        BASE(ActionBar);
        BASE(Control);
        BASE(DataModel);
        BASE(GestureHandler);
        BASE(Layout);
        BASE(LayoutProperties);
        BASE(ListItem);
        BASE(ListItemProvider);
        BASE(ListLayout);
        BASE(Menu);
        BASE(PaneProperties);
        BASE(UIObject);
        BASE(VisualNode);
#undef BASE

#define ENUM(T) holder<T>(#T)
        ENUM(A11yComponentActivationType);
        ENUM(A11yMode);
        ENUM(A11yRole);
        ENUM(ActionBarAutoHideBehavior);
        ENUM(ActionBarFollowKeyboardPolicy);
        ENUM(ActionBarPlacement);
        ENUM(ActionMenuVisualState);
        ENUM(AnimationRepeatCount);
        ENUM(AnimationState);
        ENUM(ChromeVisibility);
        ENUM(ContextMenuVisualState);
        ENUM(ControlAppearance);
        ENUM(CoverDetailLevel);
        ENUM(DataModelChangeType);
        ENUM(DateTimePickerMode);
        ENUM(DeviceShortcuts);
        ENUM(DisplayDirection);
        ENUM(FlickMode);
        ENUM(FocusPolicy);
        ENUM(FocusRetentionPolicyFlag);
        ENUM(FontSize);
        ENUM(FontStyle);
        ENUM(FontWeight);
        ENUM(HighlightAppearance);
        ENUM(HorizontalAlignment);
        ENUM(ImageViewLoadEffect);
        ENUM(ItemGrouping);
        ENUM(KeyLayout);
        ENUM(LabelAutoSizeFitMode);
        ENUM(LayoutDirection);
        ENUM(LayoutOrientation);
        ENUM(ListHeaderMode);
        ENUM(ListViewStickToEdgePolicy);
        ENUM(NavigationFocusPolicy);
        ENUM(OverScrollEffectMode);
        ENUM(OverlapTouchPolicy);
        ENUM(PageResizeBehavior);
        ENUM(ProgressIndicatorState);
        ENUM(RepeatPattern);
        ENUM(ResourceState);
        ENUM(ScalingMethod);
        ENUM(ScreenIdleMode);
        ENUM(ScrollAnimation);
        ENUM(ScrollIndicatorMode);
        ENUM(ScrollMode);
        ENUM(ScrollPosition);
        ENUM(ScrollRole);
        ENUM(SidebarState);
        ENUM(SnapMode);
        ENUM(StockCurve);
        ENUM(SubmitKey);
        ENUM(SubmitKeyFocusBehavior);
        ENUM(SupportedDisplayOrientation);
        ENUM(SystemShortcuts);
        ENUM(TabDelegateActivationPolicy);
        ENUM(TextAlign);
        ENUM(TextAreaInputMode);
        ENUM(TextAreaScrollMode);
        ENUM(TextContentFlag);
        ENUM(TextFieldInputMode);
        ENUM(TextFormat);
        ENUM(TextInputFlag);
        ENUM(TitleBarAppearance);
        ENUM(TitleBarExpandableAreaIndicatorVisibility);
        ENUM(TitleBarExpandableAreaToggleArea);
        ENUM(TitleBarKind);
        ENUM(TitleBarScrollBehavior);
        ENUM(TouchPropagationMode);
        ENUM(TouchType);
        ENUM(UIOrientation);
        ENUM(ValidationMode);
        ENUM(ValidationState);
        ENUM(VerticalAlignment);
        ENUM(VisualStyle);
#undef ENUM

        qmlRegisterSingletonType<ColorFactory>(
            Uri, 1, 0, "Color",
            [](QQmlEngine *, QJSEngine *) -> QObject * { return new ColorFactory; });
        qmlRegisterSingletonType<DefaultsFactory>(
            Uri, 1, 0, "SystemDefaults",
            [](QQmlEngine *, QJSEngine *) -> QObject * { return new DefaultsFactory; });
        const auto kept = [](QObject *object) {
            QQmlEngine::setObjectOwnership(object, QQmlEngine::CppOwnership);
            return object;
        };
        qmlRegisterSingletonType<Application>(Uri, 1, 0, "Application",
                                              [kept](QQmlEngine *, QJSEngine *) -> QObject * {
                                                  return kept(Application::instance());
                                              });
        qmlRegisterSingletonType<OrientationSupport>(
            Uri, 1, 0, "OrientationSupport", [kept](QQmlEngine *, QJSEngine *) -> QObject * {
                return kept(OrientationSupport::instance());
            });
        qmlRegisterSingletonType<Retranslate>(
            Uri, 1, 0, "Retranslate",
            [](QQmlEngine *, QJSEngine *) -> QObject * { return new Retranslate; });

        constexpr auto Pickers = "bb.cascades.pickers";
        qmlRegisterModule(Pickers, 1, 0);
        type<pickers::FilePicker>("FilePicker", Pickers);
        holder<pickers::FilePickerMode>("FilePickerMode", Pickers);
        holder<pickers::FilePickerSortFlag>("FilePickerSortFlag", Pickers);
        holder<pickers::FilePickerSortOrder>("FilePickerSortOrder", Pickers);
        holder<pickers::FilePickerViewMode>("FilePickerViewMode", Pickers);
        holder<pickers::FileType>("FileType", Pickers);

        constexpr auto Multimedia = "bb.cascades.multimedia";
        qmlRegisterModule(Multimedia, 1, 4);
        type<multimedia::BarcodeDetector>("BarcodeDetector", Multimedia);
        type<multimedia::Camera>("Camera", Multimedia);
        type<multimedia::CameraSettings>("CameraSettings", Multimedia);
        holder<multimedia::BarcodeFormat>("BarcodeFormat", Multimedia);
        holder<multimedia::CameraFlashMode>("CameraFlashMode", Multimedia);
        holder<multimedia::CameraFocusMode>("CameraFocusMode", Multimedia);
        holder<multimedia::CameraMode>("CameraMode", Multimedia);
        holder<multimedia::CameraShootingMode>("CameraShootingMode", Multimedia);
        holder<multimedia::CameraUnit>("CameraUnit", Multimedia);

        constexpr auto System = "bb.system";
        qmlRegisterModule(System, 1, 3);
        type<bb::system::Clipboard>("Clipboard", System);
        type<bb::system::InvokeManager>("InvokeManager", System);
        type<bb::system::SystemCredentialsPrompt>("SystemCredentialsPrompt", System);
        type<bb::system::SystemDialog>("SystemDialog", System);
        type<bb::system::SystemListDialog>("SystemListDialog", System);
        type<bb::system::SystemProgressDialog>("SystemProgressDialog", System);
        type<bb::system::SystemProgressToast>("SystemProgressToast", System);
        type<bb::system::SystemPrompt>("SystemPrompt", System);
        type<bb::system::SystemToast>("SystemToast", System);
        type<bb::system::SystemUiButton>("SystemUiButton", System);
        holder<bb::system::ApplicationStartupMode>("ApplicationStartupMode", System);
        holder<bb::system::InvokeReplyError>("InvokeReplyError", System);
        holder<bb::system::ListSelectionIndicator>("ListSelectionIndicator", System);
        holder<bb::system::ListSelectionMode>("ListSelectionMode", System);
        holder<bb::system::SystemUiInputMode>("SystemUiInputMode", System);
        holder<bb::system::SystemUiModality>("SystemUiModality", System);
        holder<bb::system::SystemUiPosition>("SystemUiPosition", System);
        holder<bb::system::SystemUiProgressState>("SystemUiProgressState", System);
        holder<bb::system::SystemUiResult>("SystemUiResult", System);
        holder<bb::system::SystemUiReturnKeyAction>("SystemUiReturnKeyAction", System);

        qmlRegisterModule("bb.data", 1, 0);
        type<bb::data::DataSource>("DataSource", "bb.data");
        holder<bb::data::DataSourceType>("DataSourceType", "bb.data");

        qmlRegisterModule("bb.platform", 1, 3);
        type<bb::platform::Notification>("Notification", "bb.platform");
        type<bb::platform::PlatformInfo>("PlatformInfo", "bb.platform");

        qmlRegisterModule("bb.device", 1, 4);
        type<bb::device::DisplayInfo>("DisplayInfo", "bb.device");
        type<bb::device::HardwareInfo>("HardwareInfo", "bb.device");
        type<bb::device::VibrationController>("VibrationController", "bb.device");
        holder<bb::device::DisplayAspectType>("DisplayAspectType", "bb.device");
    }

}

#include "types.moc"
