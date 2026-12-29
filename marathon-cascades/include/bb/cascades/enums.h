#ifndef BB_CASCADES_ENUMS_H
#define BB_CASCADES_ENUMS_H

#include <bb/global.h>

namespace bb::cascades {

    BB_ENUM(HorizontalAlignment, Left, Right, Center, Fill);
    BB_ENUM(VerticalAlignment, Top, Bottom, Center, Fill);
    BB_ENUM(LayoutOrientation, TopToBottom, BottomToTop, LeftToRight, RightToLeft);
    BB_ENUM(LayoutDirection, TopToBottom, BottomToTop, LeftToRight, RightToLeft);
    BB_ENUM(FocusRetentionPolicyFlag, LoseToFocusable = 1, LoseToAny = 2);
    BB_ENUM(TouchPropagationMode, Default, Full, None, PassThrough);
    BB_ENUM(TouchType, Down, Move, Up, Cancel);
    BB_ENUM(OverlapTouchPolicy, Deny, Allow);
    BB_ENUM(ScalingMethod, None, Fill, AspectFit, AspectFill);
    BB_ENUM(ImageViewLoadEffect, None, Default, DefaultDeferred, FadeZoom, Subtle);
    BB_ENUM(RepeatPattern, Fill, X, Y, XY);
    BB_ENUM(TextFormat, Auto, Plain, Html);
    BB_ENUM(TextAlign, Default, Left, Right, Center, Justify, Forced);
    BB_ENUM(FontSize, Default, XXSmall, XSmall, Small, Medium, Large, XLarge, XXLarge,
            PercentageValue, PointValue);
    BB_ENUM(FontWeight, Default, Normal, Bold, W100, W200, W300, W400, W500, W600, W700, W800,
            W900);
    BB_ENUM(FontStyle, Default, Normal, Italic);
    BB_ENUM(TextFieldInputMode, Default, Text, Chat, EmailAddress, NumericPassword, Password,
            NumbersAndPunctuation, PhoneNumber, Pin, Url, Custom);
    BB_ENUM(TextAreaInputMode, Default, Text, Chat, EmailAddress, Password, NumbersAndPunctuation,
            PhoneNumber, Pin, Url, Email, Custom);
    BB_ENUM(SubmitKey, Default, Connect, Done, EnterKey, Go, Join, Next, None, Replace, Search,
            Send, Submit);
    BB_ENUM(SubmitKeyFocusBehavior, Default, Lose, Keep, Next, Previous);
    BB_ENUM(ActionBarPlacement, Default, InOverflow, OnBar, Signature);
    BB_ENUM(ActionBarAutoHideBehavior, Default, Disabled, HideOnScroll);
    BB_ENUM(ActionBarFollowKeyboardPolicy, Default, Never, Landscape, Portrait, Always);
    BB_ENUM(ChromeVisibility, Default, Visible, Hidden, Overlay, Compact);
    BB_ENUM(PageResizeBehavior, None, Resize);
    BB_ENUM(TitleBarKind, Default, Segmented, TextField, FreeForm);
    BB_ENUM(TitleBarAppearance, Default, Plain, Branded);
    BB_ENUM(TitleBarScrollBehavior, Default, Sticky, NonSticky);
    BB_ENUM(TitleBarExpandableAreaIndicatorVisibility, Default, Hidden, Visible, VisibleAndHidden);
    BB_ENUM(TitleBarExpandableAreaToggleArea, Default, EntireTitleBar, IndicatorOnly);
    BB_ENUM(ControlAppearance, Default, Plain, Primary);
    BB_ENUM(ProgressIndicatorState, Progress, Indeterminate, Pause, Error, Complete);
    BB_ENUM(DateTimePickerMode, Date, Time, DateTime, Timer);
    BB_ENUM(HighlightAppearance, Default, None, Frame, Full);
    BB_ENUM(ItemGrouping, None, ByFirstChar, ByFullValue);
    BB_ENUM(ScrollPosition, None, Beginning, End);
    BB_ENUM(ScrollAnimation, Default, None, Smooth);
    BB_ENUM(ScrollIndicatorMode, Default, None, ProportionalBar);
    BB_ENUM(ScrollMode, None, Horizontal, Vertical, Both);
    BB_ENUM(ScrollRole, Default, None, Main);
    BB_ENUM(OverScrollEffectMode, Default, None, OnScroll, OnPinch, OnPinchAndScroll);
    BB_ENUM(FlickMode, Default, SingleItem, Momentum);
    BB_ENUM(ListViewStickToEdgePolicy, Default, Never, Beginning, End, BeginningIfAtEdge,
            EndIfAtEdge);
    BB_ENUM(SnapMode, Default, None, LeadingEdge);
    BB_ENUM(SelectionChangeResult, Accepted, Rejected);
    BB_ENUM(SheetPeekResult, Accepted, Denied);
    BB_ENUM(DataModelChangeType, Init, AddRemove, Update);
    BB_ENUM(ScreenIdleMode, Normal, KeepAwake);
    BB_ENUM(UIOrientation, Portrait, Landscape);
    BB_ENUM(DisplayDirection, North = 0, East = 90, South = 180, West = 270);
    BB_ENUM(SupportedDisplayOrientation, All, DisplayPortrait, DisplayLandscape, DeviceNorth,
            DevicePortrait, CurrentLocked);
    BB_ENUM(VisualStyle, Dark = 1, Bright = 2);
    BB_ENUM(StockCurve, Linear, CubicIn, CubicOut, CubicInOut, DoubleElasticIn, DoubleElasticOut,
            DoubleElasticInOut, DoubleBounceIn, DoubleBounceOut, DoubleBounceInOut, QuadraticIn,
            QuadraticOut, QuadraticInOut, QuarticIn, QuarticOut, QuarticInOut, QuinticIn,
            QuinticOut, QuinticInOut, SineIn, SineOut, SineInOut, CircularIn, CircularOut,
            CircularInOut, ExponentialIn, ExponentialOut, ExponentialInOut, ElasticIn, ElasticOut,
            ElasticInOut, BackIn, BackOut, BackInOut, BounceIn, BounceOut, BounceInOut, EaseIn,
            EaseOut, EaseInOut);
    BB_ENUM(ContextMenuVisualState, Hidden, AnimatingToHidden, AnimatingToVisibleCompact,
            VisibleCompact, AnimatingToVisibleFull, VisibleFull);
    BB_ENUM(ActionMenuVisualState, Hidden, AnimatingToHidden, AnimatingToVisibleFull, VisibleFull);
    BB_ENUM(SidebarState, Hidden, AnimatingToHidden, AnimatingToVisibleCompact, VisibleCompact,
            AnimatingToVisibleFull, VisibleFull);

    BB_ENUM(FocusPolicy, Default, None, KeyAndTouch, Key, Touch);
    BB_ENUM(NavigationFocusPolicy, Default, Focusable, NotFocusable);
    BB_ENUM(TabDelegateActivationPolicy, Default, None, ActivatedWhileSelected, ActivateImmediately,
            ActivateWhenSelected);
    BB_ENUM(ListHeaderMode, None, Standard, Sticky, StickyOverlay);
    BB_ENUM(LabelAutoSizeFitMode, Default, None, Standard, FitToBounds);
    BB_ENUM(SystemShortcuts, BackButton, Copy, CreateNew, Cut, Delete, Edit, Forward, JumpToBottom,
            JumpToTop, MarkUnread, NextSection, Paste, PlayPause, PreviousSection, Reply, ReplyAll,
            ScrollDownOneScreen, ScrollUpOneScreen, Search, SelectAll, Undo, ZoomIn, ZoomOut);
    BB_ENUM(DeviceShortcuts, BackTap, EndTap, MenuTap, SendTap);
    BB_ENUM(A11yMode, Default, Collapsed);
    BB_ENUM(A11yRole, Default, Button, CheckBox, Container, Header, Image, Label, List, ListItem,
            ProgressIndicator, RadioButton, Slider, Tab, TextArea, TextField, ToggleButton);

    class BB_EXPORT TextInputFlag {
        Q_GADGET
      public:
        enum Type {
            Default               = 0,
            SpellCheck            = 0x01,
            SpellCheckOff         = 0x02,
            Prediction            = 0x04,
            PredictionOff         = 0x08,
            AutoCorrection        = 0x10,
            AutoCorrectionOff     = 0x20,
            AutoCapitalization    = 0x40,
            AutoCapitalizationOff = 0x80,
            AutoPeriod            = 0x100,
            AutoPeriodOff         = 0x200,
            WordSubstitution      = 0x400,
            WordSubstitutionOff   = 0x800,
            VirtualKeyboard       = 0x1000,
            VirtualKeyboardOff    = 0x2000,
            LatinOnly             = 0x4000
        };
        Q_DECLARE_FLAGS(Types, Type)
        Q_FLAG(Types)
    };

    class BB_EXPORT TextContentFlag {
        Q_GADGET
      public:
        enum Type {
            Default       = 0,
            ActiveText    = 0x01,
            ActiveTextOff = 0x02,
            Emoticons     = 0x04,
            EmoticonsOff  = 0x08,
            Visible       = 0x10
        };
        Q_DECLARE_FLAGS(Types, Type)
        Q_FLAG(Types)
    };

    Q_DECLARE_OPERATORS_FOR_FLAGS(TextInputFlag::Types)
    Q_DECLARE_OPERATORS_FOR_FLAGS(TextContentFlag::Types)

}

#endif
