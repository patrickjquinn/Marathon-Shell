import QtQuick
import QtTest
import "../../shell/qml/core/OverviewGrid.js" as OverviewGrid

TestCase {
    name: "OverviewGrid"

    function test_phonesKeepTwoColumns() {
        // Librem 5, Q25, PinePhone: portrait and landscape.
        compare(OverviewGrid.columns(720, 2), 2);
        compare(OverviewGrid.columns(1440, 2), 2);
        compare(OverviewGrid.columns(720, 1.5), 2);
        compare(OverviewGrid.columns(540, 1), 2);
        compare(OverviewGrid.columns(0, 1), 2);
    }

    function test_wideScreensWidenByCoverWidth() {
        compare(OverviewGrid.columns(900, 1), 3);
        compare(OverviewGrid.columns(1280, 1), 4);
        compare(OverviewGrid.columns(1920, 1), 4);
        compare(OverviewGrid.columns(2560, 2), 4);
        compare(OverviewGrid.columns(1920, 2), 3);
    }

    function test_rowsFollowTheCardShape() {
        compare(OverviewGrid.rows(540, 1140, 2), 3);
        compare(OverviewGrid.rows(720, 720, 2), 2);
        compare(OverviewGrid.rows(1920, 1080, 4), 2);
    }
}
