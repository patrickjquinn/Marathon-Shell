pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0

Item {
    id: taskCard

    required property int index
    required property string taskId
    required property string appId
    required property string title
    required property string icon
    required property string type
    required property int surfaceId
    readonly property var waylandSurface: surfaceId > 0 && WaylandCompositorManager.compositor ? WaylandCompositorManager.compositor.shellSurfaceById(surfaceId) : null
    property bool haveWayland: false
    property real bannerHeight: Theme.itemSizeSmall
    // The cover area, the size Keel covers are laid out at.
    property size coverSize
    property var compositor: null
    property bool taskSwitcherVisible: true
    property bool gridMoving: false
    property bool gridDragging: false
    property bool suppressTapOpen: false
    // The trackpad's selection is on this card.
    property bool selected: false
    property Item nativeSurfaceItem: null
    property bool nativeSurfaceActive: false
    // Built the first time the card is seen, then kept: building every card's
    // view as the page came in held the gesture up.
    property bool nativeViewBuilt: false
    // On screen and at rest: apps wake to redraw their covers only then.
    property bool settled: false
    property Item registeredSurfaceItem: null
    // The grab of a window drawn in subsurfaces (Android, Pacific) as it
    // docks; its url lives as long as it.
    property var lastFrameGrab: null
    // Docked as a pop-up over another app: mostly clear, so its icon stands in.
    property bool seeThrough: false
    // Back in front, the app moves on from that picture.
    readonly property bool inFront: Tasks.foregroundAppId === appId
    // Which preview path this card takes. Not `type === "native"`: a task
    // created through the warm-pool route carries its manifest type instead,
    // so an out-of-process app can read "marathon". Owning a surface is the
    // test that holds whichever route launched it.
    readonly property bool hasWaylandSurface: taskCard.surfaceId > 0 && typeof taskCard.waylandSurface !== 'undefined' && taskCard.waylandSurface !== null
    // Plain bool, not a derived property binding: Qt's binding-loop detector
    // misfires when 14 TaskCards initialize concurrently with SurfaceRegistry
    // fanning out signals. Updated explicitly from updateRegisteredSurface().
    property bool useRegisteredSurface: false
    // The switcher holds a minimising window over this card's cover.
    readonly property bool docking: WindowOrigins.dockingAppId !== "" && WindowOrigins.dockingAppId === taskCard.appId
    // Showing the last captured cover: the card is on its way out.
    property bool frozen: false
    // A marathon_surface_v1 secure window, or a secure app's: its content stays off the card.
    readonly property var marathonSurface: compositor && compositor.marathonSurfaces ? compositor.marathonSurfaces[surfaceId] : undefined
    readonly property bool secure: (marathonSurface ? marathonSurface.secure : false) || (Tasks.secureApps || []).indexOf(taskCard.appId) >= 0

    signal closed
    signal taskClosed(string appId)

    // One step of the frost: its source at `fraction` of the card, sampled
    // smoothly. Unseen; the next step or the frost's face samples it.
    component FrostStep: ShaderEffectSource {
        property real fraction

        anchors.fill: parent
        opacity: 0
        smooth: true
        textureSize: Qt.size(Math.max(1, Math.ceil(width * fraction)), Math.max(1, Math.ceil(height * fraction)))
    }

    // A function, not a derived property, and every term read straight from
    // its source: this is called from onTaskSwitcherVisibleChanged, and Qt
    // does not guarantee a binding has been re-evaluated by the time a change
    // handler for one of its dependencies runs.
    // A card's view stays on an app in the background once it has it: taking
    // every card's away and back at each gesture held the gesture up. The app
    // in front keeps its buffers to itself while the switcher is off screen.
    function wantsNativeSurface() {
        return (taskCard.taskSwitcherVisible || (taskCard.nativeSurfaceActive && !taskCard.inFront)) && taskCard.haveWayland && taskCard.surfaceId > 0 && typeof taskCard.waylandSurface !== 'undefined' && taskCard.waylandSurface !== null;
    }

    property var _attachedSurface: null

    function refreshNativeSurface() {
        if (!wantsNativeSurface()) {
            nativeSurfaceActive = false;
            return;
        }
        if (nativeSurfaceActive && _attachedSurface === waylandSurface)
            return;
        nativeSurfaceActive = false;
        _attachedSurface = waylandSurface;
        Qt.callLater(function () {
            nativeSurfaceActive = taskCard.wantsNativeSurface();
            if (nativeSurfaceActive)
                nativeViewBuilt = true;
        });
    }

    function coverSceneRect() {
        return glass.mapToItem(null, 0, 0, glass.width, glass.height);
    }

    function open() {
        Logger.info("TaskCard", "Opening: " + taskCard.appId);
        WindowOrigins.markLaunch(glass, true);
        var appId = taskCard.appId;
        var appTitle = taskCard.title;
        var appIcon = taskCard.icon;
        var appType = taskCard.type;
        Qt.callLater(function () {
            if (appType !== "native")
                Tasks.restoreApp(appId);
            else
                Tasks.bringToForeground(appId);
            UIStore.restoreApp(appId, appTitle, appIcon);
            taskCard.closed();
        });
    }

    function freeze() {
        coverSnapshot.scheduleUpdate();
        frozen = true;
    }

    function closeTask() {
        Logger.info("TaskCard", "Closing task: " + taskCard.appId + " type: " + taskCard.type);
        if (taskCard.type === "native") {
            if (typeof taskCard.compositor !== 'undefined' && taskCard.compositor && taskCard.surfaceId >= 0) {
                Logger.info("TaskCard", "Closing native app via compositor, surfaceId: " + taskCard.surfaceId);
                Tasks.prepareClose(taskCard.appId);
                // Its live windows: Waydroid re-creates an app's window, so the
                // card's own surface may be gone.
                if (Tasks.closeAppWindows(taskCard.appId) === 0)
                    taskCard.compositor.closeWindow(taskCard.surfaceId);
            }
            Tasks.closeTask(taskCard.taskId);
        } else {
            Tasks.closeApp(taskCard.appId, false);
        }
        // A close that left the task in place brings its card back.
        restoreTimer.restart();
    }

    function reset() {
        closeAnimation.stop();
        restoreTimer.stop();
        cardRoot.closing = false;
        frozen = false;
    }

    function updateRegisteredSurface() {
        if (taskCard.surfaceId <= 0) {
            registeredSurfaceItem = null;
            useRegisteredSurface = false;
            return;
        }
        registeredSurfaceItem = SurfaceRegistry.getSurfaceItem(taskCard.surfaceId);
        useRegisteredSurface = registeredSurfaceItem !== null;
    }

    onWaylandSurfaceChanged: refreshNativeSurface()
    onSurfaceIdChanged: updateRegisteredSurface()
    onTaskSwitcherVisibleChanged: {
        settled = false;
        settleTimer.running = taskSwitcherVisible;
        refreshNativeSurface();
        updateRegisteredSurface();
    }
    onHaveWaylandChanged: {
        refreshNativeSurface();
        updateRegisteredSurface();
    }
    // At the card's size: a full-size grab is a whole-window render and
    // read-back on the render thread, a long frame mid-animation.
    onDockingChanged: {
        if (docking)
            seeThrough = Tasks.overApp === appId;
        updateRegisteredSurface();
        const window = taskCard.registeredSurfaceItem;
        if (!docking || !window || window.width <= 0 || !window.children.some(child => child.surface)) // qmllint disable missing-property
            return;
        const scale = Math.max(coverSize.width / window.width, coverSize.height / window.height);
        window.grabToImage(result => taskCard.lastFrameGrab = result, Qt.size(Math.ceil(window.width * scale), Math.ceil(window.height * scale)));
    }
    onInFrontChanged: {
        if (inFront) {
            lastFrameGrab = null;
            seeThrough = false;
        }
        refreshNativeSurface();
    }
    // The app can exit before its card has animated out; the card keeps its last face.
    // Gone with its task, it stays closed.
    GridView.onRemove: {
        restoreTimer.stop();
        freeze();
    }
    GridView.onReused: reset()
    Component.onCompleted: {
        settleTimer.running = taskSwitcherVisible;
        refreshNativeSurface();
        updateRegisteredSurface();
    }

    Timer {
        id: settleTimer

        interval: 2 * MMotion.durationFor("panel")
        onTriggered: taskCard.settled = true
    }

    Timer {
        id: restoreTimer

        interval: 1000
        onTriggered: taskCard.reset()
    }

    // Outside the card's layer, which ends at the card's edge.
    Rectangle {
        objectName: "selection"

        anchors.fill: cardRoot
        anchors.margins: -Theme.paddingSmall
        z: 1
        scale: cardRoot.scale
        radius: Theme.paddingMedium + Theme.paddingSmall
        color: "transparent"
        border.width: 2
        border.color: Theme.highlightColor
        opacity: taskCard.selected ? 1 : 0

        Behavior on opacity {
            enabled: Constants.enableAnimations

            NumberAnimation {
                duration: MMotion.durationFor("microPress")
                easing.type: Easing.OutCubic
            }
        }
    }

    Item {
        id: cardRoot

        property bool closing: false

        anchors.centerIn: parent
        width: glass.width
        height: Math.ceil(glass.height + bannerRect.height)
        // One picture, redrawn when something in it changes: a card is a dozen
        // draws, and a page of them took longer than a frame while it moved.
        layer.enabled: !MColors.eink && GraphicsInfo.api !== GraphicsInfo.Software
        layer.smooth: true
        readonly property bool pressed: (previewTapArea.pressed || handleTapArea.pressed) && !taskCard.suppressTapOpen

        property real closeFade: closing ? 0 : 1

        scale: closing ? 0.7 : (pressed ? 0.97 : 1)
        opacity: closeFade

        SequentialAnimation {
            id: closeAnimation

            ScriptAction {
                script: {
                    taskCard.freeze();
                    cardRoot.closing = true;
                }
            }

            PauseAnimation {
                duration: MMotion.ms(MMotion.moderate)
            }

            ScriptAction {
                script: taskCard.closeTask()
            }
        }

        Rectangle {
            id: glass

            anchors.top: parent.top
            anchors.left: parent.left
            width: Math.floor(taskCard.coverSize.width)
            height: Math.floor(taskCard.coverSize.height)
            color: cardRoot.pressed ? Theme.rgba(Theme.highlightBackgroundColor, Theme.highlightBackgroundOpacity) : MColors.controlFill
            radius: Theme.paddingMedium
            antialiasing: true
            visible: !taskCard.docking
        }

        // Taps open the app. Drags are the grid's and the pager's: only ✕ closes it.
        MouseArea {
            id: previewTapArea

            property real pressX: 0
            property real pressY: 0

            // In taskCard coordinates: the cover moves under the finger.
            function cardPoint(mouse) {
                return mapToItem(taskCard, mouse.x, mouse.y);
            }

            anchors.fill: glass
            z: 50
            enabled: !cardRoot.closing
            propagateComposedEvents: true
            onPressed: mouse => {
                // The cover lies under this area: a press on its actions goes on to it.
                if (coverView.holdsPress(previewTapArea, mouse.x, mouse.y)) {
                    Tasks.wakeApp(taskCard.appId);
                    mouse.accepted = false;
                    return;
                }
                var p = cardPoint(mouse);
                pressX = p.x;
                pressY = p.y;
                mouse.accepted = true;
            }
            onReleased: mouse => {
                var p = cardPoint(mouse);
                if (!taskCard.suppressTapOpen && Math.abs(p.x - pressX) < 15 && Math.abs(p.y - pressY) < 15) {
                    mouse.accepted = true;
                    taskCard.open();
                }
            }
        }

        // The live preview fills the glass, cropped from the top. A cover is laid
        // out at the glass's size over the preview frosted. Both draw through
        // rounded WindowTextureItems, so the card needs no layer.
        Item {
            id: cardContent

            anchors.fill: glass
            visible: !taskCard.docking

            Item {
                anchors.fill: parent

                KeelCoverView {
                    id: coverView

                    anchors.fill: parent
                    z: 2
                    appId: taskCard.appId
                    compositor: taskCard.compositor
                    shown: taskCard.taskSwitcherVisible && taskCard.settled
                    order: taskCard.index
                    radius: glass.radius
                }

                // The paused app, frosted: the preview reduced to a 64th and
                // smoothly scaled back, so no line of it is left to run into
                // the cover's text. The steps redraw only when it does.
                Item {
                    id: frost

                    anchors.fill: parent
                    z: 1
                    visible: coverView.available && !MColors.eink && GraphicsInfo.api !== GraphicsInfo.Software && appPreview.item !== null && appPreview.item.ready // qmllint disable missing-property

                    FrostStep {
                        id: frost2

                        fraction: 1 / 2
                        sourceItem: frost.visible ? appPreview : null
                    }
                    FrostStep {
                        id: frost4

                        fraction: 1 / 4
                        sourceItem: frost2
                    }
                    FrostStep {
                        id: frost8

                        fraction: 1 / 8
                        sourceItem: frost4
                    }
                    FrostStep {
                        id: frost16

                        fraction: 1 / 16
                        sourceItem: frost8
                    }
                    FrostStep {
                        id: frost32

                        fraction: 1 / 32
                        sourceItem: frost16
                    }
                    FrostStep {
                        id: frost64

                        fraction: 1 / 64
                        sourceItem: frost32
                    }
                    FrostStep {
                        id: frostUp32

                        fraction: 1 / 32
                        sourceItem: frost64
                    }
                    FrostStep {
                        id: frostUp16

                        fraction: 1 / 16
                        sourceItem: frostUp32
                    }
                    FrostStep {
                        id: frostUp8

                        fraction: 1 / 8
                        sourceItem: frostUp16
                    }

                    ShaderEffect {
                        readonly property Item source: frostUp8
                        readonly property vector2d size: Qt.vector2d(width, height)
                        readonly property real radius: glass.radius
                        readonly property real light: AmbienceService.light ? 1 : 0
                        readonly property real saturation: 1.35
                        // Secondary text keeps 4.5:1 over a white page.
                        readonly property real ceiling: 0.25
                        readonly property real halfway: 0.1
                        readonly property color tint: Theme.highlightDimmerColor
                        readonly property vector2d texel: Qt.vector2d(1 / Math.max(1, frostUp8.textureSize.width), 1 / Math.max(1, frostUp8.textureSize.height))

                        anchors.fill: parent
                        fragmentShader: "qrc:/marathon/shaders/cardfrost.frag.qsb"
                    }
                }

                Loader {
                    id: appPreview

                    anchors.fill: parent
                    // Under a cover only the frost draws it; e-paper keeps the cover alone.
                    opacity: coverView.available ? 0 : 1
                    active: !taskCard.secure
                    asynchronous: true

                    sourceComponent: Item {
                        readonly property bool ready: liveTexture.ready

                        anchors.fill: parent
                        clip: true
                        enabled: false

                        Item {
                            id: livePreview

                            anchors.fill: parent

                            Item {
                                id: previewContainer

                                property var liveApp: null
                                property string trackedAppId: ""
                                property string watchedAppId: taskCard.appId

                                function updateLiveApp() {
                                    if (trackedAppId !== "" && trackedAppId !== taskCard.appId) {
                                        Logger.info("TaskCard", "DELEGATE RECYCLED: " + trackedAppId + " → " + taskCard.appId);
                                        liveApp = null;
                                    }
                                    trackedAppId = taskCard.appId;
                                    if (taskCard.hasWaylandSurface) {
                                        liveApp = null;
                                        return;
                                    }
                                    var instance = AppInstances.get(taskCard.appId);
                                    liveApp = instance;
                                    if (liveApp)
                                        snapshotUpdateDebounce.restart();
                                }

                                anchors.fill: parent
                                visible: true
                                clip: true
                                onWatchedAppIdChanged: updateLiveApp()
                                Component.onCompleted: updateLiveApp()
                                onLiveAppChanged: snapshotUpdateDebounce.restart()

                                Timer {
                                    id: snapshotUpdateDebounce

                                    interval: 16
                                    repeat: false
                                    onTriggered: {
                                        if (liveSnapshot.visible)
                                            liveSnapshot.scheduleUpdate();
                                    }
                                }

                                Connections {
                                    function onAppRegistered(appId, instance) {
                                        if (taskCard.hasWaylandSurface)
                                            return;

                                        if (appId !== taskCard.appId)
                                            return;

                                        previewContainer.liveApp = instance;
                                        snapshotUpdateDebounce.restart();
                                    }

                                    function onAppUnregistered(appId) {
                                        if (appId !== taskCard.appId)
                                            return;

                                        previewContainer.liveApp = null;
                                    }

                                    target: Tasks
                                }

                                Connections {
                                    function onTaskSwitcherVisibleChanged() {
                                        if (taskCard.taskSwitcherVisible)
                                            snapshotUpdateDebounce.restart();
                                    }

                                    function onGridMovingChanged() {
                                        if (!taskCard.gridMoving)
                                            snapshotUpdateDebounce.restart();
                                    }

                                    function onGridDraggingChanged() {
                                        if (!taskCard.gridDragging)
                                            snapshotUpdateDebounce.restart();
                                    }

                                    target: taskCard
                                }

                                ShaderEffectSource {
                                    id: liveSnapshot

                                    // Fill the card at the app's aspect from the top, so the
                                    // header shows; the card clips the overflow.
                                    property real appAspect: previewContainer.liveApp && previewContainer.liveApp.width > 0 && previewContainer.liveApp.height > 0 ? previewContainer.liveApp.height / previewContainer.liveApp.width : (Constants.screenHeight > 0 && Constants.screenWidth > 0) ? (Constants.screenHeight / Constants.screenWidth) : 1.0
                                    property real parentAspect: (parent.height > 0 && parent.width > 0) ? (parent.height / parent.width) : 1.0
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.top: parent.top
                                    width: parentAspect >= appAspect ? parent.height / appAspect : parent.width
                                    height: parentAspect >= appAspect ? parent.height : parent.width * appAspect
                                    sourceItem: previewContainer.liveApp || null
                                    live: false
                                    recursive: true
                                    visible: previewContainer.liveApp !== null
                                    hideSource: false
                                    mipmap: false
                                    smooth: false
                                    format: ShaderEffectSource.RGBA
                                    samples: 0
                                    opacity: liveTexture.ready ? 0 : 1
                                    onVisibleChanged: {
                                        if (visible)
                                            liveSnapshot.scheduleUpdate();
                                    }
                                }

                                // Periodic 200 ms snapshot refresh REMOVED — it was
                                // causing visible flicker when entering card mode.
                                // The card-mode-enter animation transforms the live
                                // app surface mid-capture, and re-snapshotting every
                                // 200 ms during that animation produced inconsistent
                                // textures (a frame of mid-transform, then the next
                                // frame, etc.) that read as flashing. Snapshot is
                                // now taken once when the switcher becomes visible
                                // and when grid moving/dragging stops (see
                                // Connections above), iOS-style frozen preview.

                                Loader {
                                    id: nativeSurfaceLoader

                                    // Fills the card like liveSnapshot above.
                                    property real appAspect: (Constants.screenHeight > 0 && Constants.screenWidth > 0) ? (Constants.screenHeight / Constants.screenWidth) : 1.0
                                    property real parentAspect: (parent.height > 0 && parent.width > 0) ? (parent.height / parent.width) : 1.0
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.top: parent.top
                                    width: parentAspect >= appAspect ? parent.height / appAspect : parent.width
                                    height: parentAspect >= appAspect ? parent.height : parent.width * appAspect
                                    visible: taskCard.hasWaylandSurface
                                    opacity: liveTexture.ready ? 0 : 1
                                    active: taskCard.nativeViewBuilt && taskCard.hasWaylandSurface
                                    source: taskCard.haveWayland ? "qrc:/qt/qml/MarathonOS/Shell/qml/components/WaylandShellSurfaceItem.qml" : ""
                                    onItemChanged: {
                                        if (item) {
                                            taskCard.nativeSurfaceItem = item;
                                            taskCard.nativeSurfaceItem.anchors.fill = nativeSurfaceLoader;
                                            item.autoResize = false;
                                            item.hasSentInitialSize = true;
                                            item.isMinimized = true;
                                            // Gates bufferLocked, front-buffer discard and
                                            // the content nudge. Without it this view takes
                                            // foreground semantics and locks onto a buffer it
                                            // was never given.
                                            item.isPreview = true;
                                        } else {
                                            taskCard.nativeSurfaceItem = null;
                                        }
                                    }

                                    Binding {
                                        target: taskCard.nativeSurfaceItem
                                        property: "surfaceObj"
                                        value: taskCard.nativeSurfaceActive ? taskCard.waylandSurface : null
                                        when: taskCard.nativeSurfaceItem !== null
                                    }

                                    Binding {
                                        target: taskCard.nativeSurfaceItem
                                        property: "surfaceId"
                                        value: taskCard.surfaceId
                                        when: taskCard.nativeSurfaceItem !== null
                                    }

                                    Binding {
                                        target: taskCard.nativeSurfaceItem
                                        property: "touchEventsEnabled"
                                        value: false
                                        when: taskCard.nativeSurfaceItem !== null
                                    }

                                    Binding {
                                        target: taskCard.nativeSurfaceItem
                                        property: "inputEventsEnabled"
                                        value: false
                                        when: taskCard.nativeSurfaceItem !== null
                                    }
                                }

                                // Draws whichever of the views above has the app's
                                // frame, cropped to the card from the top and
                                // rounded; the views stay at opacity 0 to keep their
                                // textures current. The registered surface is the
                                // fallback while the card has no view of its own,
                                // and only while the page is on screen.
                                // A window that draws in subsurfaces (Waydroid: a black
                                // 1x1 toplevel, Android's layers in subsurfaces) has
                                // nothing in its own texture; the card takes its tree.
                                ShaderEffectSource {
                                    id: surfaceTree

                                    readonly property Item surfaceItem: taskCard.nativeSurfaceActive ? taskCard.nativeSurfaceItem : taskCard.taskSwitcherVisible && taskCard.useRegisteredSurface ? taskCard.registeredSurfaceItem : null
                                    // Only a subsurface in the window counts: Pacific moves its
                                    // web view's far off it and draws the page in its own.
                                    readonly property bool drawsInSubsurfaces: surfaceItem !== null && !!surfaceItem.surface && surfaceItem.children.some(child => child.surface !== undefined && child.surface !== null && child.y < surfaceItem.surface.destinationSize.height) // qmllint disable missing-property
                                    // The subsurfaces keep the client's coordinates, not the card-sized item's.
                                    readonly property size clientSize: drawsInSubsurfaces && surfaceItem.surface ? surfaceItem.surface.destinationSize : Qt.size(0, 0) // qmllint disable missing-property
                                    // Android can take a stopped app's window away (TikTok
                                    // does): its layers shrink to 1x1 and nothing is drawn.
                                    readonly property bool hasFrame: drawsInSubsurfaces && surfaceItem.children.some(child => child.surface && child.surface.hasContent && child.surface.destinationSize.width > 1 && child.surface.destinationSize.height > 1) // qmllint disable missing-property

                                    // Rendered at the card's size, not the window's.
                                    readonly property real cardScale: width > 0 && height > 0 ? Math.max(parent.width / width, parent.height / height) : 1

                                    width: clientSize.width > 0 ? clientSize.width : surfaceItem ? surfaceItem.width : 0
                                    height: clientSize.height > 0 ? clientSize.height : surfaceItem ? surfaceItem.height : 0
                                    textureSize: Qt.size(Math.ceil(width * cardScale), Math.ceil(height * cardScale))
                                    sourceRect: clientSize.width > 0 ? Qt.rect(0, 0, clientSize.width, clientSize.height) : Qt.rect(0, 0, 0, 0)
                                    sourceItem: drawsInSubsurfaces ? surfaceItem : null
                                    // Only while it is the card's face: with the picture
                                    // taken as the window docked, nothing redraws.
                                    live: taskCard.taskSwitcherVisible && lastFrame.status !== Image.Ready
                                    hideSource: false
                                    opacity: 0
                                }

                                // The window's last frame, taken as it docks: the card's
                                // one picture of it (Android may stop the app as it
                                // lands and take its layers away).
                                Image {
                                    id: lastFrame

                                    source: taskCard.lastFrameGrab ? taskCard.lastFrameGrab.url : ""
                                    opacity: 0
                                }

                                // Android leaves a letterboxed window's bars undrawn: black, as there.
                                Rectangle {
                                    anchors.fill: parent
                                    visible: surfaceTree.drawsInSubsurfaces && !taskCard.seeThrough
                                    color: "black"
                                    radius: glass.radius
                                }

                                WindowTextureItem {
                                    id: liveTexture

                                    // The texture's own shape: a surface's buffer, which
                                    // can be any size, or the snapshot's.
                                    readonly property size textureSize: source && source.surface ? source.surface.bufferSize : source ? Qt.size(source.width, source.height) : Qt.size(0, 0) // qmllint disable missing-property
                                    readonly property real appAspect: textureSize.width > 0 && textureSize.height > 0 ? textureSize.height / textureSize.width : liveSnapshot.appAspect
                                    readonly property real cardAspect: liveSnapshot.parentAspect

                                    anchors.fill: parent
                                    visible: !taskCard.seeThrough
                                    source: surfaceTree.drawsInSubsurfaces ? (lastFrame.status === Image.Ready ? lastFrame : surfaceTree) : taskCard.nativeSurfaceActive ? taskCard.nativeSurfaceItem : taskCard.taskSwitcherVisible && taskCard.useRegisteredSurface ? taskCard.registeredSurfaceItem : previewContainer.liveApp !== null ? liveSnapshot : null
                                    radius: glass.radius
                                    sourceRect: cardAspect >= appAspect ? Qt.rect((1 - appAspect / cardAspect) / 2, 0, appAspect / cardAspect, 1) : Qt.rect(0, 0, 1, cardAspect / appAspect)
                                }

                                Rectangle {
                                    anchors.fill: parent
                                    visible: taskCard.seeThrough || previewContainer.liveApp === null && !taskCard.hasWaylandSurface && !coverView.available
                                    color: "transparent"

                                    Column {
                                        anchors.centerIn: parent
                                        spacing: Theme.paddingMedium

                                        MAppIcon {
                                            size: Theme.iconSizeLarge
                                            source: taskCard.icon || "layout-grid"
                                            anchors.horizontalCenter: parent.horizontalCenter
                                        }

                                        // On the card's dark glass, whatever the ambience; ink on e-paper.
                                        Label {
                                            text: taskCard.title || taskCard.appId
                                            color: MColors.eink ? Theme.primaryColor : Theme.lightPrimaryColor
                                            font.pixelSize: Theme.fontSizeSmall
                                            anchors.horizontalCenter: parent.horizontalCenter
                                        }

                                        Label {
                                            text: qsTr("Preview unavailable")
                                            visible: !taskCard.seeThrough
                                            color: MColors.eink ? Theme.secondaryColor : Theme.lightSecondaryColor
                                            font.pixelSize: Theme.fontSizeExtraSmall
                                            anchors.horizontalCenter: parent.horizontalCenter
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                MAppIcon {
                    anchors.centerIn: parent
                    size: Theme.iconSizeLarge
                    source: taskCard.icon || "layout-grid"
                    visible: taskCard.secure
                }
            }
        }

        // The cover's last face, refreshed when the switcher opens and as
        // the card starts to close; shown once the app behind it may be gone.
        ShaderEffectSource {
            id: coverSnapshot

            anchors.fill: cardContent
            sourceItem: cardContent
            readonly property bool shown: taskCard.frozen && GraphicsInfo.api !== GraphicsInfo.Software

            live: false
            hideSource: shown
            opacity: shown ? 1 : 0
            visible: !taskCard.docking
        }

        Rectangle {
            id: bannerRect

            anchors.top: glass.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            height: taskCard.bannerHeight
            color: "transparent"

            MouseArea {
                id: handleTapArea

                property real pressX: 0
                property real pressY: 0

                anchors.fill: parent
                z: 50
                preventStealing: false
                propagateComposedEvents: false
                onPressed: mouse => {
                    // Mirror the close button's expanded MouseArea bounds
                    // (anchors.margins: -16) — otherwise this banner-wide tap
                    // area steals taps in the 16 px ring meant to enlarge the
                    // close target.
                    var hitMargin = 16;
                    var p = closeButtonRect.mapToItem(handleTapArea, -hitMargin, -hitMargin);
                    var w = closeButtonRect.width + (hitMargin * 2);
                    var h = closeButtonRect.height + (hitMargin * 2);
                    if (mouse.x >= p.x && mouse.x <= p.x + w && mouse.y >= p.y && mouse.y <= p.y + h) {
                        mouse.accepted = false;
                        return;
                    }
                    pressX = mouse.x;
                    pressY = mouse.y;
                    mouse.accepted = true;
                }
                onReleased: mouse => {
                    var deltaX = Math.abs(mouse.x - pressX);
                    var deltaY = Math.abs(mouse.y - pressY);
                    if (!taskCard.suppressTapOpen && deltaX < 15 && deltaY < 15) {
                        mouse.accepted = true;
                        taskCard.open();
                    }
                }
            }

            // The banner sits on the wallpaper, under the card.
            WallpaperTone {
                id: bannerTone

                objectName: "bannerTone"
                anchors.fill: parent
            }

            Row {
                anchors.fill: parent
                spacing: Theme.paddingSmall

                MAppIcon {
                    id: bannerIcon
                    anchors.verticalCenter: parent.verticalCenter
                    source: taskCard.icon
                    size: Theme.iconSizeSmall
                }

                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    width: parent.width - bannerIcon.width - closeButtonContainer.width - parent.spacing * 2

                    Label {
                        objectName: "bannerTitle"
                        text: taskCard.title
                        color: bannerTone.glyph
                        style: Text.Outline
                        styleColor: bannerTone.halo
                        font.pixelSize: Theme.fontSizeExtraSmall
                        truncationMode: TruncationMode.Fade
                        width: parent.width
                    }
                }

                Item {
                    id: closeButtonContainer

                    anchors.verticalCenter: parent.verticalCenter
                    width: Theme.iconSizeSmall
                    height: Theme.iconSizeSmall

                    Rectangle {
                        id: closeButtonRect

                        anchors.centerIn: parent
                        width: Theme.iconSizeSmall
                        height: Theme.iconSizeSmall
                        color: "transparent"

                        Accessible.role: Accessible.Button
                        //: %1 is the app name
                        Accessible.name: qsTr("Close %1").arg(taskCard.title)

                        HighlightImage {
                            anchors.centerIn: parent
                            width: Theme.iconSizeSmall
                            height: width
                            sourceSize.width: width
                            sourceSize.height: height
                            source: "image://theme/icon-m-close"
                            color: bannerTone.target
                            highlighted: closeButtonArea.pressed
                        }

                        MouseArea {
                            id: closeButtonArea

                            anchors.fill: parent
                            anchors.margins: -Theme.paddingLarge
                            z: 1000
                            preventStealing: true
                            onPressed: mouse => {
                                taskCard.suppressTapOpen = true;
                                mouse.accepted = true;
                            }
                            onClicked: mouse => {
                                Logger.info("TaskCard", "Closing task via button: " + taskCard.appId);
                                mouse.accepted = true;
                                closeAnimation.start();
                            }
                            onReleased: mouse => {
                                taskCard.suppressTapOpen = false;
                                mouse.accepted = true;
                            }
                            onCanceled: {
                                taskCard.suppressTapOpen = false;
                            }
                        }
                    }
                }
            }
        }

        Behavior on scale {
            NumberAnimation {
                duration: cardRoot.closing ? MMotion.moderate : MMotion.quick
                easing.type: Easing.OutCubic
            }
        }

        Behavior on closeFade {
            NumberAnimation {
                duration: MMotion.ms(MMotion.moderate)
                easing.type: Easing.OutCubic
            }
        }
    }

    Connections {
        function onSurfaceRegistered(surfaceId) {
            if (surfaceId === taskCard.surfaceId)
                taskCard.updateRegisteredSurface();
        }

        function onSurfaceUnregistered(surfaceId) {
            if (surfaceId === taskCard.surfaceId)
                taskCard.updateRegisteredSurface();
        }

        target: SurfaceRegistry
    }

    Behavior on scale {
        enabled: Constants.enableAnimations

        NumberAnimation {
            duration: MMotion.ms(250)
            easing.type: Easing.OutCubic
        }
    }
}
