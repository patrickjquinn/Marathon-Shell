import QtQuick
import QtTest
import Sailfish.Silica 1.0
import ".."

// FilesApp as the runner builds it: its pages get the window's shelf.
TestCase {
    name: "FilesApp"
    when: windowShown
    visible: true

    Component {
        id: appComponent

        FilesApp {
            width: 540
            height: 1140
        }
    }

    // The Zinwa Q25's square screen.
    Component {
        id: squareComponent

        FilesApp {
            width: 720
            height: 720
        }
    }

    function openDownloads(app) {
        tryVerify(() => app.pageStack.currentPage && app.pageStack.currentPage.objectName === "placesPage");
        mouseClick(findChild(app.pageStack.currentPage, "place-downloads"));
        tryVerify(() => app.pageStack.currentPage.objectName === "folderPage" && app.pageStack.currentPage.status === PageStatus.Active);
        return app.pageStack.currentPage;
    }

    function test_a_place_opens_its_folder_with_the_shelf() {
        const app = createTemporaryObject(appComponent, this);
        tryVerify(() => app.pageStack.currentPage && app.pageStack.currentPage.objectName === "placesPage");
        const places = app.pageStack.currentPage;
        verify(places.shelf !== null, "the places page has the window's shelf");
        const place = findChild(places, "place-downloads");
        verify(place, "the Downloads row");
        mouseClick(place);
        tryVerify(() => app.pageStack.currentPage.objectName === "folderPage");
        const folder = app.pageStack.currentPage;
        compare(folder.folder, "/tmp/files-test/Downloads");
        compare(folder.shelf, places.shelf, "the folder page shares the places page's shelf");
    }

    function test_the_square_screen_lays_out_places_and_folders() {
        const app = createTemporaryObject(squareComponent, this);
        tryVerify(() => app.pageStack.currentPage && app.pageStack.currentPage.objectName === "placesPage");
        const place = findChild(app.pageStack.currentPage, "place-downloads");
        compare(place.width, 720, "a place row fills the 720 px screen");
        verify(place.height > 0 && place.height < 720);
        const folder = openDownloads(app);
        compare(folder.width, 720);
    }

    function test_a_new_folder_takes_its_name_from_the_keyboard() {
        const app = createTemporaryObject(appComponent, this);
        const folder = openDownloads(app);
        findChild(folder, "newFolder").clicked();
        tryVerify(() => app.pageStack.currentPage.status === PageStatus.Active && findChild(app.pageStack.currentPage, "nameField") !== null);
        const dialog = app.pageStack.currentPage;
        tryVerify(() => findChild(dialog, "nameField").activeFocus, 2000, "the name is ready to type");
        keyClick(Qt.Key_W);
        keyClick(Qt.Key_O);
        keyClick(Qt.Key_R);
        keyClick(Qt.Key_K);
        compare(dialog.name, "work");
        dialog.accept();
        tryCompare(findChild(folder, "folderView").model, "created", "work");
    }
}
