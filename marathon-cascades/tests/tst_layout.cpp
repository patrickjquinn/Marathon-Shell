#include "harness.h"
#include <bb/cascades/Container>
#include <bb/cascades/ImageView>
#include <bb/cascades/Label>
#include <bb/cascades/Page>
#include <bb/cascades/ScrollView>
#include <QSignalSpy>

class TestLayout : public QObject {
    Q_OBJECT

    static QRectF frame(QObject *root, const char *name) {
        auto *control = root->findChild<Control *>(QString::fromLatin1(name));
        return control ? control->frame() : QRectF();
    }

  private Q_SLOTS:
    void designUnits() {
        auto *page = load<Page>("Page { property real a: ui.du(2.5); property real b: ui.sdu(1.3); "
                                "property real c: ui.px(7) }");
        QCOMPARE(page->property("a").toReal(), 20.);
        QCOMPARE(page->property("b").toReal(), 10.);
        QCOMPARE(page->property("c").toReal(), 7.);
    }

    void stackTopToBottom() {
        auto *page = load<Page>(
            R"(Page { Container { leftPadding: 10; topPadding: 20; rightPadding: 30; bottomPadding: 40
            Container { objectName: "a"; preferredWidth: 100; preferredHeight: 50 }
            Container { objectName: "b"; preferredWidth: 200; preferredHeight: 60; horizontalAlignment: HorizontalAlignment.Center }
            Container { objectName: "c"; preferredHeight: 70; horizontalAlignment: HorizontalAlignment.Fill }
            Container { objectName: "d"; preferredWidth: 40; preferredHeight: 10; horizontalAlignment: HorizontalAlignment.Right } } })");
        QCOMPARE(frame(page, "a"), QRectF(10, 20, 100, 50));
        QCOMPARE(frame(page, "b"), QRectF(250, 70, 200, 60));
        QCOMPARE(frame(page, "c"), QRectF(10, 130, 680, 70));
        QCOMPARE(frame(page, "d"), QRectF(650, 200, 40, 10));
    }

    void stackOrientations() {
        auto *page = load<Page>(R"(Page { Container { layout: DockLayout {}
            Container { objectName: "row"; layout: StackLayout { orientation: LayoutOrientation.RightToLeft }
                Container { objectName: "a"; preferredWidth: 100; preferredHeight: 10 }
                Container { objectName: "b"; preferredWidth: 50; preferredHeight: 30 } }
            Container { objectName: "column"; layout: StackLayout { orientation: LayoutOrientation.BottomToTop }
                Container { objectName: "c"; preferredWidth: 10; preferredHeight: 100 }
                Container { objectName: "d"; preferredWidth: 30; preferredHeight: 50 } } } })");
        QCOMPARE(frame(page, "row").size(), QSizeF(150, 30));
        QCOMPARE(frame(page, "b"), QRectF(0, 0, 50, 30));
        QCOMPARE(frame(page, "a"), QRectF(50, 0, 100, 10));
        QCOMPARE(frame(page, "d"), QRectF(0, 0, 30, 50));
        QCOMPARE(frame(page, "c"), QRectF(0, 50, 10, 100));
    }

    void spaceQuotaSharesWhatIsLeft() {
        auto *page = load<Page>(
            R"(Page { Container { layout: StackLayout { orientation: LayoutOrientation.LeftToRight }
            Container { objectName: "a"; layoutProperties: StackLayoutProperties { spaceQuota: 1 } preferredHeight: 10 }
            Container { objectName: "b"; preferredWidth: 120; preferredHeight: 10 }
            Container { objectName: "c"; layoutProperties: StackLayoutProperties { spaceQuota: 2 } preferredHeight: 10 } } })");
        QCOMPARE(frame(page, "a"), QRectF(0, 0, 200, 10));
        QCOMPARE(frame(page, "b"), QRectF(200, 0, 120, 10));
        QCOMPARE(frame(page, "c"), QRectF(320, 0, 400, 10));
    }

    void neighboursShareTheLargerMargin() {
        auto *page = load<Page>(R"(Page { Container {
            Container { objectName: "a"; preferredHeight: 10; preferredWidth: 10; bottomMargin: 30 }
            Container { objectName: "b"; preferredHeight: 10; preferredWidth: 10; topMargin: 20; leftMargin: 5 } } })");
        QCOMPARE(frame(page, "a").y(), 0.);
        QCOMPARE(frame(page, "b").topLeft(), QPointF(5, 40));
    }

    void dockAndAbsolute() {
        auto        *page = load<Page>(R"(Page { Container { layout: DockLayout {}
            Container { objectName: "a"; preferredWidth: 100; preferredHeight: 100
                horizontalAlignment: HorizontalAlignment.Right; verticalAlignment: VerticalAlignment.Bottom }
            Container { objectName: "b"; horizontalAlignment: HorizontalAlignment.Fill; verticalAlignment: VerticalAlignment.Fill; maxWidth: 300
                layout: AbsoluteLayout {}
                Container { objectName: "c"; preferredWidth: 20; preferredHeight: 30
                    layoutProperties: AbsoluteLayoutProperties { positionX: 11; positionY: 22 } } } } })");
        const QSizeF view = page->view()->frame().size();
        QCOMPARE(view, QSizeF(720, 1280));
        QCOMPARE(frame(page, "a"), QRectF(620, 1180, 100, 100));
        QCOMPARE(frame(page, "b"), QRectF(210, 0, 300, 1280));
        QCOMPARE(frame(page, "c"), QRectF(11, 22, 20, 30));
    }

    void minimaAndMaxima() {
        auto *page = load<Page>(R"(Page { Container {
            Container { objectName: "a"; minWidth: 50; minHeight: 60 }
            Container { objectName: "b"; preferredWidth: 500; maxWidth: 90; preferredHeight: 5 } } })");
        QCOMPARE(frame(page, "a").size(), QSizeF(50, 60));
        QCOMPARE(frame(page, "b").size(), QSizeF(90, 5));
    }

    void hiddenControlsTakeNoRoom() {
        auto *page = load<Page>(R"(Page { Container {
            Container { objectName: "a"; preferredHeight: 100; preferredWidth: 1 }
            Container { objectName: "b"; preferredHeight: 100; preferredWidth: 1 } } })");
        QCOMPARE(frame(page, "b").y(), 100.);
        page->findChild<Control *>("a")->setVisible(false);
        QTRY_COMPARE(frame(page, "b").y(), 0.);
    }

    void layoutFrameIsTold() {
        auto *page = load<Page>(R"(Page { property variant seen; property int count: 0; Container {
            Container { objectName: "a"; preferredWidth: 40; preferredHeight: 50
                attachedObjects: LayoutUpdateHandler { onLayoutFrameChanged: { seen = layoutFrame.width + "x" + layoutFrame.height; ++count } } } } })");
        QCOMPARE(page->property("seen").toString(), QStringLiteral("40x50"));
        page->findChild<Control *>("a")->setPreferredWidth(41);
        QTRY_COMPARE(page->property("seen").toString(), QStringLiteral("41x50"));
        QCOMPARE(page->property("count").toInt(), 2);
    }

    void labelsWrapWhenMultiline() {
        auto       *page = load<Page>(R"(Page { Container { leftPadding: 10; rightPadding: 10
            Label { objectName: "one"; text: "word word word word word word word word word word word word word word word word word word" }
            Label { objectName: "many"; multiline: true; text: "word word word word word word word word word word word word word word word word word word" }
            Label { objectName: "three"; multiline: true; autoSize.maxLineCount: 1; text: "word word word word word word word word word word word word word word word word word word" } } })");
        const qreal line = frame(page, "one").height();
        QVERIFY(line > 0);
        QVERIFY(frame(page, "one").width() <= 700);
        QVERIFY(frame(page, "many").height() >= 2 * line);
        QCOMPARE(frame(page, "three").height(), line);
    }

    void scrollViewLetsItsContentGrow() {
        auto *page = load<Page>(R"(Page { ScrollView { Container { objectName: "in"
            Container { preferredHeight: 3000; preferredWidth: 10 } } } })");
        QCOMPARE(frame(page, "in").size(), QSizeF(720, 3000));
        auto *view = static_cast<ScrollView *>(page->content());
        QCOMPARE(view->viewableArea().size(), QSizeF(720, 1280));
        drag({360, 900}, {360, 400});
        QTRY_VERIFY(view->viewableArea().y() > 300);
    }

    void picturesKeepTheirShape() {
        ImageView view;
        QImage    picture(200, 100, QImage::Format_RGB32);
        view.setImage(Image(picture));
        QCOMPARE(view.measure({720, 1280}), QSizeF(200, 100));
        view.setPreferredWidth(50);
        QCOMPARE(view.measure({720, 1280}), QSizeF(50, 25));
        view.setPreferredHeight(80);
        QCOMPARE(view.measure({720, 1280}), QSizeF(50, 80));
    }
};

CASCADES_TEST_MAIN(TestLayout)
#include "tst_layout.moc"
