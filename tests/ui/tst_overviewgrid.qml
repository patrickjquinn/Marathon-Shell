import QtQuick
import QtTest
import "../../shell/qml/core/OverviewGrid.js" as OverviewGrid

TestCase {
    name: "OverviewGrid"

    function test_phonesKeepTwoColumns() {
        // Librem 5, Q25, PinePhone: portrait and landscape.
        compare(OverviewGrid.columns(720, 2, false), 2);
        compare(OverviewGrid.columns(1440, 2, false), 2);
        compare(OverviewGrid.columns(720, 1.5, false), 2);
        compare(OverviewGrid.columns(540, 1, false), 2);
        compare(OverviewGrid.columns(0, 1, false), 2);
        // The Q25: 720 square at pixel ratio 0.8 is 900 units, three columns' worth.
        compare(OverviewGrid.columns(720, 0.8, false), 2);
    }

    function test_largeScreensKeepTwoWhereCoversWouldShrink() {
        compare(OverviewGrid.columns(720, 2, true), 2);
        compare(OverviewGrid.columns(540, 1, true), 2);
    }

    function test_wideScreensWidenByCoverWidth() {
        compare(OverviewGrid.columns(900, 1, true), 3);
        compare(OverviewGrid.columns(1280, 1, true), 4);
        compare(OverviewGrid.columns(1920, 1, true), 4);
        compare(OverviewGrid.columns(2560, 2, true), 4);
        compare(OverviewGrid.columns(1920, 2, true), 3);
    }

    function test_rowsFollowTheCardShape() {
        compare(OverviewGrid.rows(540, 1140, 2), 3);
        compare(OverviewGrid.rows(720, 720, 2), 2);
        compare(OverviewGrid.rows(1920, 1080, 4), 2);
    }
}
