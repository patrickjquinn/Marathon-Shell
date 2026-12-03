import QtQuick
import QtTest
import Sailfish.Silica 1.0
import ".."

// FilesApp as the runner builds it: its pages get the window's shelf.
TestCase {
    name: "FilesApp"
    when: windowShown

    Component {
        id: appComponent

        FilesApp {
            width: 540
            height: 1140
        }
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
}
