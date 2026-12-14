pragma ComponentBehavior: Bound

import MarathonOS.Shell 1.0
import QtQuick
import Sailfish.Silica 1.0 as Silica
import Marathon.Silica 1.0 as Silica

Item {
    id: searchOverlay

    property bool active: false
    property real pullProgress: 0
    property string searchQuery: ""
    property var searchResults: []
    property string pilotAnswer: ""
    property bool pilotBusy: false
    readonly property bool pilotOffered: PilotClient.available && searchQuery.trim().length > 0
    // The app in front when Pilot was asked. Another coming to the front
    // while the question or its answer is up is one Pilot opened: the
    // overlay steps aside so the person sees it.
    property string _askedOver: ""

    signal closed
    signal resultSelected(var result)
    // A tap on a part-pulled overlay: whoever drives pullProgress puts it back.
    signal pullDismissed

    function open() {
        searchInput.forceActiveFocus();
        Logger.info("Search", "Search overlay opened - input focused");
    }

    function close() {
        searchInput.text = "";
        searchResults = [];
        closed();
        Logger.info("Search", "Search overlay closed");
    }

    function setKeyboardVisible(show) {
        if (!Platform.hasHardwareKeyboard) {
            InputMethodEngine.showKeyboard(show);
        }
    }

    function ensureInputFocus() {
        if (searchInput.activeFocus)
            return;

        Qt.callLater(function () {
            searchInput.forceActiveFocus();
            setKeyboardVisible(true);
        });
    }

    function appendToSearch(text) {
        searchInput.text += text;
        searchInput.forceActiveFocus();
    }

    function performSearch() {
        if (searchQuery.trim().length === 0) {
            searchResults = [];
            return;
        }
        const results = UnifiedSearchService.search(searchQuery).slice(0, 20);
        // Grouped by section, the sections in the order of their best result.
        const sections = [];
        for (const result of results) {
            if (sections.indexOf(sectionOf(result)) < 0)
                sections.push(sectionOf(result));
        }
        searchResults = [].concat(...sections.map(section => results.filter(result => sectionOf(result) === section)));
        Logger.info("Search", "Search performed: '" + searchQuery + "' - " + searchResults.length + " results");
    }

    function sectionOf(result) {
        return result.type === "app" ? qsTr("Apps") : result.data.appName;
    }

    // Enter opens the result the query names, by the start of its title or
    // one of its keywords; anything else is a question for Pilot.
    function accept() {
        const query = searchQuery.trim().toLowerCase();
        const top = searchResults.length > 0 ? searchResults[0] : null;
        if (top && (top.title.toLowerCase().startsWith(query) || top.keywords.indexOf(query) >= 0))
            selectResult(top);
        else
            askPilot();
    }

    function askPilot() {
        if (!pilotOffered || pilotBusy)
            return;
        pilotAnswer = "";
        pilotBusy = true;
        _askedOver = UIStore.appWindowOpen ? UIStore.currentAppId : "";
        PilotClient.ask(searchQuery.trim());
    }

    // An answer continues in Pilot's sheet, which keeps the conversation.
    function activatePilot() {
        if (pilotAnswer.length === 0) {
            askPilot();
            return;
        }
        UnifiedSearchService.addToRecentSearches(searchQuery);
        close();
        PilotClient.showSheetFor(0);
    }

    function selectResult(result) {
        if (searchOverlay.opacity < 1 || !active)
            return;

        Logger.info("Search", "Result selected: " + result.title + " (type: " + result.type + ")");
        UnifiedSearchService.addToRecentSearches(searchQuery);
        close();
        Qt.callLater(function () {
            resultSelected(result);
        });
    }

    visible: opacity > 0.01
    enabled: opacity > 0.01
    opacity: active ? 1 : Math.max(0, pullProgress)
    onActiveChanged: {
        if (active) {
            Logger.info("Search", "Search became active - focusing input");
            ensureInputFocus();
        } else {
            searchInput.text = "";
            searchResults = [];
            setKeyboardVisible(false);
            Logger.info("Search", "Search became inactive - emitting closed signal");
            closed();
        }
    }

    onPilotOfferedChanged: if (pilotOffered)
        PilotClient.warm()

    onPullProgressChanged: {
        if (pullProgress > 0 && !active)
            ensureInputFocus();
    }

    MouseArea {
        anchors.fill: parent
        anchors.bottomMargin: Constants.bottomBarHeight
        enabled: searchOverlay.opacity > 0.01 && !searchOverlay.active
        onClicked: searchOverlay.pullDismissed()
    }

    KeelAmbienceBackground {
        anchors.fill: parent
        wallpaper: AmbienceService.wallpaperUrl
        light: AmbienceService.light
        brightest: AmbienceService.brightest
        darkest: AmbienceService.darkest
    }

    Column {
        anchors.fill: parent
        anchors.topMargin: Constants.safeAreaTop + Silica.Theme.paddingLarge
        anchors.bottomMargin: Constants.safeAreaBottom + Silica.Theme.paddingLarge
        spacing: Silica.Theme.paddingMedium
        z: 10

        // Silica's search field: a magnifier, the text, and an underline lit
        // while focused.
        Item {
            id: searchBarContainer

            x: Silica.Theme.horizontalPageMargin
            width: parent.width - 2 * Silica.Theme.horizontalPageMargin
            height: Silica.Theme.itemSizeSmall

            GlyphIcon {
                id: searchGlyph

                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                name: "search"
                size: Silica.Theme.iconSizeSmall
                color: searchInput.activeFocus ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
            }

            TextInput {
                id: searchInput

                anchors.left: searchGlyph.right
                anchors.leftMargin: Silica.Theme.paddingLarge
                anchors.right: clearButton.left
                anchors.rightMargin: Silica.Theme.paddingMedium
                anchors.verticalCenter: parent.verticalCenter
                color: Silica.Theme.highlightColor
                font.pixelSize: Silica.Theme.fontSizeMedium
                font.family: Silica.Theme.fontFamily
                selectionColor: Silica.Theme.highlightColor
                selectedTextColor: Silica.Theme.highlightDimmerColor
                inputMethodHints: Qt.ImhPreferLowercase
                clip: true
                Keys.onEscapePressed: searchOverlay.close()
                Keys.onDownPressed: resultsList.forceActiveFocus()
                Keys.onReturnPressed: searchOverlay.accept()
                Keys.onEnterPressed: searchOverlay.accept()
                onTextChanged: {
                    searchOverlay.pilotAnswer = "";
                    searchOverlay.pilotBusy = false;
                    searchOverlay.searchQuery = text;
                    searchOverlay.performSearch();
                }

                Text {
                    objectName: "searchPlaceholder"
                    anchors.fill: parent
                    text: PilotClient.available ? qsTr("Search apps, or ask Pilot") : qsTr("Search apps")
                    color: Silica.Theme.secondaryColor
                    font: parent.font
                    elide: Text.ElideRight
                    visible: !searchInput.text && !searchInput.preeditText
                }
            }

            Item {
                id: clearButton

                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: Silica.Theme.iconSizeSmall
                height: width
                visible: searchInput.text.length > 0

                GlyphIcon {
                    anchors.centerIn: parent
                    name: "x"
                    size: Silica.Theme.iconSizeSmall
                    color: Silica.Theme.primaryColor
                }

                Accessible.role: Accessible.Button
                Accessible.name: qsTr("Clear search")

                MouseArea {
                    anchors.fill: parent
                    anchors.margins: -Silica.Theme.paddingMedium
                    onClicked: {
                        searchInput.text = "";
                        searchInput.forceActiveFocus();
                    }
                }
            }

            Rectangle {
                anchors.left: searchInput.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: Math.max(1, Math.round(Silica.Theme.paddingSmall / 4))
                color: searchInput.activeFocus ? Silica.Theme.highlightColor : Silica.Theme.rgba(Silica.Theme.primaryColor, 0.35)
            }
        }

        ListView {
            id: resultsList

            width: parent.width
            height: parent.height - searchBarContainer.height - parent.spacing
            clip: true
            model: searchOverlay.searchResults
            interactive: !MMotion.instant
            flickDeceleration: MMotion.flickDeceleration
            maximumFlickVelocity: MMotion.flickVelocity
            boundsBehavior: Flickable.DragAndOvershootBounds

            MEinkScroll {
                flickable: resultsList
            }
            Keys.onUpPressed: {
                if (currentIndex === 0)
                    searchInput.forceActiveFocus();
                else
                    decrementCurrentIndex();
            }
            Keys.onReturnPressed: {
                if (currentItem) {
                    var result = searchOverlay.searchResults[currentIndex];
                    searchOverlay.selectResult(result);
                }
            }
            Keys.onEscapePressed: searchOverlay.close()

            Text {
                anchors.centerIn: parent
                text: searchInput.text.length === 0 ? qsTr("Search apps, settings and more") : qsTr("No results for \u201c%1\u201d").arg(searchInput.text)
                color: Silica.Theme.secondaryHighlightColor
                font.pixelSize: Silica.Theme.fontSizeLarge
                font.family: Silica.Theme.fontFamily
                width: parent.width - 2 * Silica.Theme.horizontalPageMargin
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                visible: resultsList.count === 0 && !recentColumn.visible && !searchOverlay.pilotOffered
            }

            Column {
                id: recentColumn

                width: parent.width
                visible: searchInput.text.length === 0 && UnifiedSearchService.recentSearches.length > 0

                Item {
                    width: parent.width
                    height: Silica.Theme.itemSizeExtraSmall

                    Text {
                        id: clearRecent

                        anchors.left: parent.left
                        anchors.leftMargin: Silica.Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: qsTr("Clear")
                        color: Silica.Theme.primaryColor
                        font.pixelSize: Silica.Theme.fontSizeSmall
                        font.family: Silica.Theme.fontFamily

                        Accessible.role: Accessible.Button
                        Accessible.name: qsTr("Clear recent searches")
                        Accessible.onPressAction: UnifiedSearchService.clearRecentSearches()

                        MouseArea {
                            anchors.fill: parent
                            anchors.margins: -Silica.Theme.paddingMedium
                            onClicked: UnifiedSearchService.clearRecentSearches()
                        }
                    }

                    Text {
                        anchors.right: parent.right
                        anchors.rightMargin: Silica.Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: qsTr("Recent")
                        color: Silica.Theme.highlightColor
                        font.pixelSize: Silica.Theme.fontSizeSmall
                        font.family: Silica.Theme.fontFamily
                    }
                }

                Repeater {
                    model: UnifiedSearchService.recentSearches

                    Item {
                        id: recentItem

                        required property string modelData

                        width: recentColumn.width
                        height: Silica.Theme.itemSizeSmall

                        Accessible.role: Accessible.Button
                        //: %1 is a previous search query
                        Accessible.name: qsTr("Search for %1").arg(modelData)
                        Accessible.onPressAction: searchInput.text = modelData

                        Row {
                            x: Silica.Theme.horizontalPageMargin
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Silica.Theme.paddingLarge

                            GlyphIcon {
                                anchors.verticalCenter: parent.verticalCenter
                                name: "clock-counter-clockwise"
                                size: Silica.Theme.iconSizeSmall
                                color: Silica.Theme.secondaryColor
                            }

                            Text {
                                anchors.verticalCenter: parent.verticalCenter
                                text: recentItem.modelData
                                color: Silica.Theme.primaryColor
                                font.pixelSize: Silica.Theme.fontSizeMedium
                                font.family: Silica.Theme.fontFamily
                            }
                        }

                        MouseArea {
                            anchors.fill: parent
                            onClicked: {
                                searchInput.text = recentItem.modelData;
                                searchInput.forceActiveFocus();
                            }
                        }
                    }
                }
            }

            header: Column {
                objectName: "pilotSection"
                width: resultsList.width
                height: searchOverlay.pilotOffered ? implicitHeight : 0
                visible: searchOverlay.pilotOffered
                // The list otherwise keeps its place and a grown header runs off the top.
                onHeightChanged: resultsList.positionViewAtBeginning()

                Item {
                    width: parent.width
                    height: pilotLabel.height

                    // Pilot's mark.
                    Silica.GlassItem {
                        x: Silica.Theme.horizontalPageMargin - Silica.Theme.paddingLarge
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.verticalCenterOffset: pilotLabel.topPadding / 2
                        color: Silica.Theme.lightPrimaryColor
                    }

                    Silica.SectionHeader {
                        id: pilotLabel

                        text: qsTr("Pilot")
                    }
                }

                Item {
                    objectName: "pilotBody"
                    width: parent.width
                    height: Math.max(pilotText.height, pilotBusy.visible ? pilotBusy.height : 0) + 2 * Silica.Theme.paddingMedium
                    Accessible.role: Accessible.Button
                    //: %1 is what the person typed into search
                    Accessible.name: searchOverlay.pilotAnswer.length > 0 ? searchOverlay.pilotAnswer : qsTr("Ask Pilot: %1").arg(searchOverlay.searchQuery)
                    Accessible.onPressAction: searchOverlay.activatePilot()

                    Rectangle {
                        anchors.fill: parent
                        color: pilotMouseArea.pressed ? Silica.Theme.rgba(Silica.Theme.highlightBackgroundColor, Silica.Theme.highlightBackgroundOpacity) : "transparent"
                    }

                    Silica.BusyIndicator {
                        id: pilotBusy

                        objectName: "pilotBusy"
                        x: Silica.Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        size: Silica.BusyIndicatorSize.Small
                        running: searchOverlay.pilotBusy
                        visible: running
                    }

                    Text {
                        id: pilotText

                        objectName: "pilotText"
                        x: pilotBusy.visible ? pilotBusy.x + pilotBusy.width + Silica.Theme.paddingLarge : Silica.Theme.horizontalPageMargin
                        width: parent.width - x - Silica.Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        text: {
                            const query = searchOverlay.searchQuery.trim();
                            if (searchOverlay.pilotAnswer.length > 0)
                                return searchOverlay.pilotAnswer;
                            if (searchOverlay.pilotBusy)
                                return "\u201c" + query + "\u201d"; // i18n: literal
                            return qsTr("Ask \u201c%1\u201d").arg(query);
                        }
                        color: pilotMouseArea.pressed ? Silica.Theme.highlightColor : searchOverlay.pilotBusy ? Silica.Theme.secondaryColor : Silica.Theme.primaryColor
                        font.pixelSize: Silica.Theme.fontSizeMedium
                        font.family: Silica.Theme.fontFamily
                        wrapMode: Text.Wrap
                        maximumLineCount: 8
                        elide: Text.ElideRight
                    }

                    MouseArea {
                        id: pilotMouseArea

                        anchors.fill: parent
                        onClicked: searchOverlay.activatePilot()
                    }
                }
            }

            delegate: Column {
                id: resultDelegate

                required property var modelData
                required property int index

                readonly property string section: searchOverlay.sectionOf(modelData)
                readonly property bool down: resultMouseArea.pressed || resultsList.currentIndex === index && resultsList.activeFocus

                width: resultsList.width

                Silica.SectionHeader {
                    objectName: "resultSection"
                    text: resultDelegate.section
                    visible: resultDelegate.index === 0 || searchOverlay.sectionOf(searchOverlay.searchResults[resultDelegate.index - 1]) !== resultDelegate.section
                }

                Rectangle {
                    width: parent.width
                    height: Silica.Theme.itemSizeMedium
                    color: resultDelegate.down ? Silica.Theme.rgba(Silica.Theme.highlightBackgroundColor, Silica.Theme.highlightBackgroundOpacity) : "transparent"
                    Accessible.role: Accessible.Button
                    Accessible.name: resultDelegate.modelData.title
                    Accessible.onPressAction: searchOverlay.selectResult(resultDelegate.modelData)

                    MAppIcon {
                        id: resultIcon

                        x: Silica.Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter
                        source: resultDelegate.modelData.icon
                        size: resultDelegate.modelData.type === "app" ? Silica.Theme.iconSizeMedium : Silica.Theme.iconSizeSmall
                        width: Silica.Theme.iconSizeMedium
                        height: width
                    }

                    Column {
                        anchors.left: resultIcon.right
                        anchors.leftMargin: Silica.Theme.paddingLarge
                        anchors.right: parent.right
                        anchors.rightMargin: Silica.Theme.horizontalPageMargin
                        anchors.verticalCenter: parent.verticalCenter

                        Text {
                            width: parent.width
                            text: resultDelegate.modelData.title
                            color: resultDelegate.down ? Silica.Theme.highlightColor : Silica.Theme.primaryColor
                            font.pixelSize: Silica.Theme.fontSizeMedium
                            font.family: Silica.Theme.fontFamily
                            elide: Text.ElideRight
                        }

                        Text {
                            width: parent.width
                            visible: text.length > 0
                            text: resultDelegate.modelData.subtitle
                            color: resultDelegate.down ? Silica.Theme.secondaryHighlightColor : Silica.Theme.secondaryColor
                            font.pixelSize: Silica.Theme.fontSizeExtraSmall
                            font.family: Silica.Theme.fontFamily
                            elide: Text.ElideRight
                        }
                    }

                    MouseArea {
                        id: resultMouseArea

                        anchors.fill: parent
                        onClicked: {
                            resultsList.currentIndex = resultDelegate.index;
                            searchOverlay.selectResult(resultDelegate.modelData);
                        }
                    }

                    Behavior on color {
                        ColorAnimation {
                            duration: MMotion.ms(150)
                        }
                    }
                }
            }
        }

        Silica.FlingStopper {
            view: resultsList
        }
    }

    Connections {
        function onAnswered(question, text) {
            if (question !== searchOverlay.searchQuery.trim())
                return;
            searchOverlay.pilotBusy = false;
            searchOverlay.pilotAnswer = text.length > 0 ? text : qsTr("Pilot couldn\u2019t answer that.");
            searchOverlay._showOpenedApp();
        }

        target: PilotClient
    }

    Connections {
        function onCurrentAppIdChanged() {
            searchOverlay._showOpenedApp();
        }

        target: UIStore
    }

    function _showOpenedApp() {
        if (!pilotBusy && pilotAnswer.length === 0)
            return;
        if (UIStore.appWindowOpen && UIStore.currentAppId !== "" && UIStore.currentAppId !== _askedOver)
            close();
    }

    Behavior on opacity {
        enabled: !searchOverlay.active

        NumberAnimation {
            duration: MMotion.ms(200)
            easing.type: Easing.OutCubic
        }
    }
}
