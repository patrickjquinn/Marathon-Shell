# Building a BlackBerry 10 app for Marathon

Marathon Cascades (`marathon-cascades/`) is Marathon's own implementation of
Cascades, the UI framework of BlackBerry 10, on Qt 6. With it you compile an
existing BlackBerry 10 app for Marathon from its source: the QML stays as it
is, and the C++ changes only where Qt 4 and Qt 6 differ.

It does not run `.bar` files. An app whose source is lost cannot be moved.

The first app moved is [wallet10](https://github.com/akosjuhaszme/wallet10), a
loyalty card wallet: 17 QML files unchanged, 2 lines of C++ changed.

## Quick start

You need the app's source, Qt 6.8 or newer with Qt Declarative and qmake, and
the library:

```sh
cmake -S marathon-cascades -B build/cascades -G Ninja -DCMAKE_INSTALL_PREFIX=/usr
cmake --build build/cascades
sudo cmake --install build/cascades
```

BlackBerry 10 projects ask for `CONFIG += cascades10` in their `.pro` file.
The library installs a qmake feature of that name, so the project builds as
it stands:

```sh
mkdir build && cd build
qmake6 CONFIG+=device ../MyApp.pro
make
CASCADES_APP_DIR=.. ./MyApp
```

`CONFIG+=device` matters: Momentics keeps the list of sources in a `device {}`
block, which is empty without it.

`CASCADES_APP_DIR` is the directory that holds `assets/` and
`bar-descriptor.xml`. Without it the app looks beside its program, in
`../share/<program>/`, then in the current directory.

With CMake:

```cmake
find_package(MarathonCascades REQUIRED)
target_link_libraries(myapp Marathon::Cascades Marathon::CascadesQt4)
```

`Marathon::CascadesQt4` adds the Qt 4 names below. Leave it out for new code.

## What to change in the C++

These are covered for you, by the qmake feature or `Marathon::CascadesQt4`:

| Qt 4 | How |
|---|---|
| `toAscii()`, `fromAscii()` | become `toLatin1()`, `fromLatin1()` |
| `toTime_t()`, `setTime_t()`, `fromTime_t()` | become the `SecsSinceEpoch` ones |
| `qVariantFromValue`, `qVariantValue`, `qrand`, `qsrand` | defined again |
| `QDeclarativeEngine`, `Context`, `Component`, `Error`, `PropertyMap` | other names for Qt 6's QML classes; `<QtDeclarative/...>` headers exist |
| `<Qt/qdeclarativedebug.h>` | exists |
| `QRegExp`, `QTextCodec` | from Qt 5 Compat, when it is installed |
| `-lbb`, `-lbbsystem`, `-lcamapi` and the other platform libraries | dropped |
| `-std=gnu++11` | replaced by C++17 |

These you change yourself:

| Qt 4 | Qt 6 |
|---|---|
| `QMap::insertMulti()`, `QMap` with equal keys | `QMultiMap::insert()` (wallet10's one change) |
| `QString::SkipEmptyParts`, `KeepEmptyParts` | `Qt::SkipEmptyParts`, `Qt::KeepEmptyParts` |
| `QTextCodec::setCodecForCStrings`, `setCodecForTr` | delete the call; strings are UTF-8 |
| `QHttp`, `QUrl::addQueryItem` | `QNetworkAccessManager`, `QUrlQuery` |
| `error(QNetworkReply::NetworkError)` in `SIGNAL()` | `errorOccurred(...)` |
| `<QtLocationSubset/...>`, `<QtNfcSubset/...>`, `QtMobility` | Qt Positioning, Qt Nfc, Qt Sensors |
| `bps_*`, `screen_*`, PPS files, `slog2` | nothing: remove, or use a Marathon service |

String connections with Cascades' own signatures work, for example
`SIGNAL(finished(bb::system::SystemUiResult::Type))`.

Qt 6 reports a mistyped `connect()` on standard error, as Qt 4 did. Read the
output of the first run.

## What to check in the QML

QML files load unchanged. Two things of the language differ in Qt 6:

- A file may not declare a property and a signal of the name its change
  signal has. `property bool checked` with `signal checkedChanged(...)` must
  lose the second line.
- `import QtQuick 1.0` is gone.

A property and an invokable method of one name hide each other: the property
wins, in Qt 4 as in Qt 6.

## What works

The modules `bb.cascades` 1.0 to 1.4, `bb.cascades.pickers`,
`bb.cascades.multimedia` (types only, see below), `bb.system`, `bb.data`,
`bb.device` and `bb.platform`.

| Area | Types |
|---|---|
| Layout | Container, CustomControl, ControlDelegate, ScrollView; Stack, Dock, Absolute and Grid layouts and their properties; LayoutUpdateHandler; margins, minimum and maximum sizes |
| Controls | Label, ImageView, Button, ImageButton, ToggleButton, ImageToggleButton, CheckBox, RadioGroup, DropDown, SegmentedControl, Slider, ProgressIndicator, ActivityIndicator, DateTimePicker, Divider, Header, TextField, TextArea, Validator |
| Lists | ListView with StackListLayout and GridListLayout, ListItemComponent, StandardListItem, CustomListItem, ListItemProvider, ListScrollStateHandler, headers (sticky too), selection, multiple selection; ArrayDataModel, GroupDataModel, XmlDataModel, QListDataModel |
| Panes | Page, NavigationPane, TabbedPane, Tab, Delegate, Sheet, Dialog, TitleBar of all kinds, action bar with signature action and menu, application menu, context menus |
| Input | touch events, tap, double tap, long press and pinch, key listeners, shortcuts, moving about with arrow keys |
| Animation | Fade, Translate, Scale and Rotate transitions, Sequential and Parallel, implicit animations and their controller |
| System | SystemToast, SystemDialog, SystemPrompt, SystemListDialog, SystemCredentialsPrompt, SystemProgressDialog, Clipboard, InvokeManager, Invocation, InvokeActionItem, FilePicker, Notification |
| Data | JsonDataAccess, XmlDataAccess, SqlDataAccess, SqlConnection, DataSource |
| App | Application, QmlDocument, SceneCover, MultiCover, ThemeSupport, OrientationSupport, LocaleHandler, Retranslate, ImagePaintDefinition, ImageTracker, ApplicationInfo |

Lists make controls only for what is on screen, however long the model.

### How things look

Controls are drawn in Marathon's design, light or dark with the phone's
ambience, in its accent colour. They are not copies of BlackBerry's. Where an
app sets its own colours they are used. To fix the theme, keep the app's
`<env var="CASCADES_THEME" value="bright"/>` or `"dark"` in
`bar-descriptor.xml`.

`ui.du(1)` is 1/40 of an inch, times the person's interface size: about the
same size as on BlackBerry 10. Sizes in plain pixels are pixels of a much
denser screen now; use `ui.du()` where the layout looks small.

Assets are looked up in the `720x720`, `1440x1440`, `720x1280`, `768x1280`,
`mindw…h…du`, `bright` and `dark` directories, as on BlackBerry 10. Icons of
one colour are drawn in the theme's.

### What is different

- **Back** is Marathon's: the gesture bar, the Escape key, a drag from the left
  edge, and the back button on the action bar. All of them run a page's own
  `backButton`. On the first page back puts the app in the background.
- **The application menu** (`Menu.definition`) is at the foot of the action
  bar's menu. The swipe from the top belongs to Quick Settings.
- **System dialogs and toasts** are drawn in the app's own window, and go with
  it.
- **Files.** The app starts in a directory of its own with `app/native`,
  `data` and `shared`, as on BlackBerry 10, and its home is `data`.
  `shared/documents` and the others are links to the person's own folders.
  `/accounts/1000/shared/...` works in URLs given to Cascades, not in
  `QFile`: write `shared/...` there.
- **Invocation** opens links and files in Marathon's default app and shares
  through its share sheet. There are no cards; a request for one opens the
  app. An invoked request that no app takes fails with `NoTarget`.
- **`Application.asleep` and `awake`** do not come. `thumbnail` does when the
  phone locks.
- **`PlatformInfo.osVersion()`** is `10.3.3`, the API this library follows.

### What does not work

The library says so once on standard error when an app uses one of the first
group. The last group does not exist: QML that names one of them does not
load.

- Compiles, reports failure: `Camera` (always `cameraOpenFailed`) and
  `BarcodeDetector`, `VibrationController`, `Application::setIconBadge`,
  `InvokeManager::sendCardDone`.
- Taken, with no effect: `loadEffect`, `snapMode`, `flickMode`,
  `stickToEdgePolicy`, `overScrollEffectMode`, `initialScalingMethod`,
  `resizeBehavior`, `actionBarAutoHideBehavior`,
  `actionBarFollowKeyboardPolicy`, `focusRetentionPolicyFlags`,
  `implicitLayoutAnimationsEnabled` (a changed layout is not animated),
  `emoticonsEnabled` and the emoticon and active-text flags, a notification's
  `soundUrl`, a file picker's `viewMode` and `imageCropEnabled`, a title bar's
  `scrollBehavior` and `branding`.
- Not there: WebView, `bb.multimedia` (MediaPlayer, SystemSound, audio
  recording), ForeignWindowControl and everything that takes a `screen`
  window, maps, `bb.pim` (contacts, calendar, messages), `bb.network` push,
  `bb.system.phone`, `bb.platform.bbm`, BlackBerry ID and payments, headless
  services, `Picker` and `PickerProvider`, `bb.cascades.datamanager`,
  `FlowListLayout`.

## How much of real apps works

`tests/coverage/coverage.py` loads every Cascades QML file of a directory of
projects and counts. Over 16 open-source projects with 1,082 files:
672 render, 73 load without a page to show, 337 fail. In numbers, 69 % work.

The app's own C++ is not there in this test, so 160 of the failures are
modules that the app itself registers. Of the rest, WebView (27 files) and
`bb.multimedia` (19) are the largest groups. "Render" means that the page was
made, laid out and drawn, not that it was compared with a BlackBerry.

```sh
marathon-cascades/tests/coverage/coverage.py build/cascades/tests/cascades-loader ~/bb10-apps
```

## Trying an app without a phone

```sh
CASCADES_SIZE=720x720 MARATHON_DPI=295 CASCADES_THEME=bright ./MyApp
```

`tests/driver` can press buttons, type and take pictures from a script; see
the head of `driver.cpp`.

## Packaging

`marathon-cascades/tools/cascades-package` reads `bar-descriptor.xml` and lays
out the files of a Marathon package: the program, the assets, the icons and a
desktop file. The descriptor's permissions become the app's sandbox. It names
those that Marathon has no equal for.

```sh
cascades-package --qm .qm/myapp_hu.qm path/to/project ./MyApp root
```

`root/` can be unpacked on a development phone, which needs the library too,
or used as the content of an Alpine package that depends on
`marathon-cascades` (`packaging/packages/marathon-cascades`).

Phones run Alpine (musl) on aarch64: build in `alpine:edge` on an aarch64
machine, with `build-base cmake samurai qt6-qtbase-dev qt6-qtdeclarative-dev
qt6-qt5compat-dev`, and `qt6-qtbase-sqlite` for apps that use SQL. A project
with translations also needs `lrelease`, from `qt6-qttools`.

### Reef

Reef installs Flatpaks from Flathub and Android apps from F-Droid today
([reef/marathon-catalogue.md](reef/marathon-catalogue.md)). It cannot install a
native app as a package of its own yet. Until it can, there are two ways:

- publish a Flatpak on Flathub on the KDE runtime (it has Qt 6), with this
  library built as a module. The app then has Marathon's default colours, as
  Keel's theme is not in the runtime;
- ask for the app to be part of the image.

Use your own name and icon. Do not use BlackBerry's name or marks for the app.
