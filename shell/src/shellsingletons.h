#pragma once

// The services main.cpp builds, as MarathonOS.Shell singletons: main.cpp sets
// shellSingleton<T> before the engine loads, and QML gets that instance.

#include <QJSEngine>
#include <QtQml/qqmlregistration.h>

#include "marathon-shell-native/src/access.cxxqt.h"
#include "marathon-shell-native/src/alarms.cxxqt.h"
#include "marathon-shell-native/src/ambience.cxxqt.h"
#include "marathon-shell-native/src/app_chooser.cxxqt.h"
#include "marathon-shell-native/src/apps.cxxqt.h"
#include "marathon-shell-native/src/audio.cxxqt.h"
#include "marathon-shell-native/src/bluetooth.cxxqt.h"
#include "marathon-shell-native/src/calendar_events.cxxqt.h"
#include "marathon-shell-native/src/clipboard.cxxqt.h"
#include "marathon-shell-native/src/contacts.cxxqt.h"
#include "marathon-shell-native/src/display.cxxqt.h"
#include "marathon-shell-native/src/file_model.cxxqt.h"
#include "marathon-shell-native/src/flashlight.cxxqt.h"
#include "marathon-shell-native/src/haptics.cxxqt.h"
#include "marathon-shell-native/src/layouts.cxxqt.h"
#include "marathon-shell-native/src/links.cxxqt.h"
#include "marathon-shell-native/src/location.cxxqt.h"
#include "marathon-shell-native/src/modem.cxxqt.h"
#include "marathon-shell-native/src/mpris.cxxqt.h"
#include "marathon-shell-native/src/network.cxxqt.h"
#include "marathon-shell-native/src/notifications.cxxqt.h"
#include "marathon-shell-native/src/permissions.cxxqt.h"
#include "marathon-shell-native/src/pilot.cxxqt.h"
#include "marathon-shell-native/src/portal.cxxqt.h"
#include "marathon-shell-native/src/power.cxxqt.h"
#include "marathon-shell-native/src/privacy.cxxqt.h"
#include "marathon-shell-native/src/search.cxxqt.h"
#include "marathon-shell-native/src/security.cxxqt.h"
#include "marathon-shell-native/src/session.cxxqt.h"
#include "marathon-shell-native/src/settings.cxxqt.h"
#include "marathon-shell-native/src/share.cxxqt.h"
#include "marathon-shell-native/src/storage.cxxqt.h"
#include "marathon-shell-native/src/tasks.cxxqt.h"
#include "marathon-shell-native/src/telephonyd.cxxqt.h"
#include "marathon-shell-native/src/text_input.cxxqt.h"
#include "marathon-shell-native/src/ui.cxxqt.h"
#include "marathon-shell-native/src/usb.cxxqt.h"
#include "marathon-shell-native/src/weather.cxxqt.h"
#include "marathon-shell-native/src/words.cxxqt.h"
#include "src/managers/cursormanager.h"
#include "src/managers/marathoninputmethodengine.h"
#include "src/managers/screenmetrics.h"
#include "src/services/screenshotservicecpp.h"
#include "src/wayland/waylandcompositormanager.h"
#ifdef HAVE_WAYLAND
#include "src/wayland/keyboardmodifiers.h"
#endif
#if MARATHON_HAVE_QT_GUI_PRIVATE
#include "src/services/trackpadinput.h"
#endif

template <typename T>
inline T *shellSingleton = nullptr;

// Null when main.cpp made none (ShareService without a session bus).
template <typename T>
T *shellSingletonCreate() {
    if (T *instance = shellSingleton<T>)
        QJSEngine::setObjectOwnership(instance, QJSEngine::CppOwnership);
    return shellSingleton<T>;
}

#define SHELL_SINGLETON(Type, Name)                                                                \
    struct Name##Singleton {                                                                       \
        Q_GADGET                                                                                   \
        QML_FOREIGN(Type)                                                                          \
        QML_NAMED_ELEMENT(Name)                                                                    \
        QML_SINGLETON                                                                              \
      public:                                                                                      \
        static Type *create(QQmlEngine *, QJSEngine *) {                                           \
            return shellSingletonCreate<Type>();                                                   \
        }                                                                                          \
    };

SHELL_SINGLETON(ScreenMetrics, ScreenMetricsCpp)
SHELL_SINGLETON(Session, SessionStore)
SHELL_SINGLETON(Mpris, MPRIS2Controller)
SHELL_SINGLETON(marathon::Settings, SettingsManagerCpp)
SHELL_SINGLETON(marathon::Ambience, AmbienceService)
SHELL_SINGLETON(WaylandCompositorManager, WaylandCompositorManager)
SHELL_SINGLETON(Apps, AppModel)
SHELL_SINGLETON(MarathonInputMethodEngine, InputMethodEngine)
SHELL_SINGLETON(RemoteTextInput, RemoteTextInput)
SHELL_SINGLETON(Tasks, Tasks)
#ifdef HAVE_WAYLAND
SHELL_SINGLETON(KeyboardModifiers, KeyboardModifiers)
#endif
SHELL_SINGLETON(Notifications, NotificationService)
SHELL_SINGLETON(NotificationStacks, NotificationStacks)
SHELL_SINGLETON(Links, NavigationRouter)
SHELL_SINGLETON(Network, Network)
SHELL_SINGLETON(Power, Power)
SHELL_SINGLETON(Privacy, Privacy)
SHELL_SINGLETON(Usb, Usb)
SHELL_SINGLETON(marathon::Display, Display)
SHELL_SINGLETON(marathon::Audio, AudioManagerCpp)
SHELL_SINGLETON(Modem, Modem)
SHELL_SINGLETON(Bluetooth, BluetoothManagerCpp)
SHELL_SINGLETON(Location, LocationManager)
SHELL_SINGLETON(Haptics, HapticManager)
SHELL_SINGLETON(Clipboard, ClipboardManagerCpp)
SHELL_SINGLETON(Alarms, AlarmManagerCpp)
SHELL_SINGLETON(Flashlight, FlashlightManagerCpp)
SHELL_SINGLETON(Security, Security)
SHELL_SINGLETON(Search, UnifiedSearchService)
SHELL_SINGLETON(ScreenshotServiceCpp, ScreenshotService)
SHELL_SINGLETON(Ui, UIStore)
SHELL_SINGLETON(marathon::PilotClient, PilotClient)
SHELL_SINGLETON(marathon::WeatherClient, WeatherClient)
SHELL_SINGLETON(marathon::CalendarEventsClient, CalendarEventsClient)
SHELL_SINGLETON(CursorManager, CursorManager)
#if MARATHON_HAVE_QT_GUI_PRIVATE
SHELL_SINGLETON(TrackpadInput, TrackpadInput)
#endif
SHELL_SINGLETON(marathon::Dictionary, Dictionary)
SHELL_SINGLETON(marathon::DomainSuggestions, DomainSuggestions)
SHELL_SINGLETON(KeyboardLayouts, LanguageManager)
SHELL_SINGLETON(Share, ShareService)
SHELL_SINGLETON(marathon::Permissions, PermissionManager)
SHELL_SINGLETON(Contacts, ContactsManager)
SHELL_SINGLETON(Telephonyd, Telephonyd)
SHELL_SINGLETON(marathon::StorageMonitor, StorageMonitor)
SHELL_SINGLETON(AccessPortal, AccessPortal)
SHELL_SINGLETON(AppChooserPortal, AppChooserPortal)
SHELL_SINGLETON(FileChooser, FileChooserPortal)

struct FileChooserModelForeign {
    Q_GADGET
    QML_FOREIGN(FileChooserModel)
    QML_NAMED_ELEMENT(FileChooserModel)
};
