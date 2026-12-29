#include "harness.h"
#include <bb/cascades/Button>
#include <bb/cascades/CheckBox>
#include <bb/cascades/CustomControl>
#include <bb/cascades/DropDown>
#include <bb/cascades/FadeTransition>
#include <bb/cascades/ImplicitAnimationController>
#include <bb/cascades/Label>
#include <bb/cascades/Option>
#include <bb/cascades/Slider>
#include <bb/cascades/StackLayout>
#include <bb/cascades/SystemDefaults>
#include <bb/cascades/TextArea>
#include <bb/cascades/TextField>
#include <QSignalSpy>

class TestControls : public QObject {
    Q_OBJECT
    int m_clicks = 0;

  public Q_SLOTS:
    void clicked() {
        ++m_clicks;
    }

  private Q_SLOTS:
    void buildersAsInCascades() {
        Container *container =
            Container::create()
                .top(10)
                .background(Color::Red)
                .layout(StackLayout::create().orientation(LayoutOrientation::LeftToRight))
                .add(Label::create("one").textStyle(SystemDefaults::TextStyles::bigText()))
                .add(Button::create("two").onClicked(this, SLOT(clicked())));
        QCOMPARE(container->count(), 2);
        QCOMPARE(container->topPadding(), 10.f);
        QCOMPARE(container->background().color().toQColor(), QColor(Qt::red));
        auto *button = qobject_cast<Button *>(container->at(1));
        QCOMPARE(button->text(), QStringLiteral("two"));
        button->activate();
        QCOMPARE(m_clicks, 1);
        QPointer<Control> label = container->at(0);
        QVERIFY(container->remove(label));
        QCOMPARE(container->indexOf(button), 0);
        delete label;
        delete container;
    }

    void stringConnections() {
        CheckBox  box;
        TextField field;
        Slider    slider;
        QVERIFY(connect(&box, SIGNAL(checkedChanged(bool)), this, SLOT(clicked())));
        QVERIFY(connect(&field, SIGNAL(textChanging(const QString &)), this, SLOT(clicked())));
        QVERIFY(connect(&slider, SIGNAL(immediateValueChanged(float)), this, SLOT(clicked())));
        QVERIFY(connect(&box, SIGNAL(touch(bb::cascades::TouchEvent *)), this, SLOT(clicked())));
        QVERIFY(connect(field.textStyle(), SIGNAL(fontSizeChanged(bb::cascades::FontSize::Type)),
                        this, SLOT(clicked())));
    }

    void taps() {
        auto *page = load<Page>(R"(Page { property string log: ""
            Container { objectName: "outer"
                gestureHandlers: TapHandler { onTapped: log += "outer;" }
                Button { objectName: "button"; text: "b"; onClicked: log += "button;" }
                CheckBox { objectName: "box"; text: "c"; onCheckedChanged: log += checked + ";" }
                Button { objectName: "off"; enabled: false; text: "d"; onClicked: log += "off;" }
                Container { objectName: "inner"; preferredWidth: 200; preferredHeight: 100
                    onTouch: if (event.isDown()) log += "down " + event.localX + ";"
                    gestureHandlers: [ TapHandler { onTapped: log += "inner " + event.x + ";" } ] } } })");
        for (const char *name : {"button", "box", "off", "inner"})
            tap(page->findChild<Control *>(name));
        QCOMPARE(page->property("log").toString(),
                 QStringLiteral("button;true;outer;down 100;inner 100;outer;"));
    }

    void textFields() {
        auto *page  = load<Page>(R"(Page { property string log: ""; Container {
            TextField { objectName: "field"; text: "ab"; input.submitKeyFocusBehavior: SubmitKeyFocusBehavior.Lose
                onTextChanging: log += "~" + text; onTextChanged: log += "=" + text; input.onSubmitted: log += "!"; onFocusedChanged: log += focused ? "[" : "]" }
            TextArea { objectName: "area" } } })");
        auto *field = page->findChild<TextField *>("field");
        page->setProperty("log", "");
        field->requestFocus();
        QTest::qWait(30);
        field->editor()->setCursorPosition(2);
        for (const char key : {'c', 'd'})
            QTest::keyClick(window(), key);
        QCOMPARE(field->text(), QStringLiteral("abcd"));
        QTest::keyClick(window(), Qt::Key_Return);
        QCOMPARE(page->property("log").toString(), QStringLiteral("[~abc~abcd=abcd!]"));
        field->setText("new");
        QCOMPARE(field->text(), QStringLiteral("new"));
        auto *area = page->findChild<TextArea *>("area");
        area->setText("one\ntwo");
        QCOMPARE(area->text(), QStringLiteral("one\ntwo"));
    }

    void options() {
        auto *page = load<Page>(
            R"(Page { property string log: ""; Container { DropDown { objectName: "drop"; title: "t"
            Option { text: "a"; value: 1 }
            Option { text: "b"; value: 2; selected: true }
            onSelectedValueChanged: log += selectedValue + ";"; onSelectedIndexChanged: log += "i" + selectedIndex } } })");
        QCOMPARE(page->property("log").toString(), QStringLiteral("i12;"));
        auto *drop = page->findChild<DropDown *>("drop");
        drop->setSelectedIndex(0);
        QCOMPARE(page->property("log").toString(), QStringLiteral("i12;i01;"));
        QVERIFY(drop->at(0)->isSelected() && !drop->at(1)->isSelected());
        Option *added = Option::create().text("c").value(3).selected(true);
        drop->add(added);
        QCOMPARE(drop->selectedOption(), added);
        QCOMPARE(drop->count(), 3);
        drop->remove(added);
        QCOMPARE(drop->selectedIndex(), -1);
    }

    void backgroundsAndStyles() {
        auto *page =
            load<Page>(R"(Page { Container { objectName: "c"; background: Color.create(1, 0, 0, 0.5)
            Label { objectName: "l"; text: "x"; textStyle { base: SystemDefaults.TextStyles.TitleText; color: Color.Green; fontSize: FontSize.PointValue; fontSizeValue: 10 } } } })");
        auto *container = page->findChild<Container *>("c");
        QCOMPARE(container->background().color().toQColor().rgba(), qRgba(255, 0, 0, 128));
        const TextStyle style = page->findChild<Label *>("l")->textStyle()->style();
        QCOMPARE(style.color()->toQColor(), QColor(0, 255, 0));
        QCOMPARE(style.font().pixelSize(), 40);
        QCOMPARE(style.font().weight(), QFont::DemiBold);
    }

    void transitions() {
        auto *page = load<Page>(
            R"(Page { property string log: ""; Container { Container { objectName: "c"; preferredWidth: 10; preferredHeight: 10
            animations: [
                FadeTransition { objectName: "fade"; toOpacity: 0.5; duration: 60; onEnded: log += "faded;" },
                SequentialAnimation { objectName: "both"; onEnded: log += "both;"
                    TranslateTransition { toX: 30; duration: 30 }
                    ScaleTransition { toX: 2; duration: 30 } } ] } } })");
        auto *node = page->findChild<Control *>("c");
        page->findChild<AbstractAnimation *>("fade")->play();
        QTRY_COMPARE(node->opacity(), 0.5f);
        page->findChild<AbstractAnimation *>("both")->play();
        QCOMPARE(node->scaleX(), 1.f);
        QTRY_COMPARE(node->scaleX(), 2.f);
        QCOMPARE(node->translationX(), 30.f);
        QTRY_COMPARE(page->property("log").toString(), QStringLiteral("faded;both;"));
    }

    void plainChangesAreAnimated() {
        auto *page = load<Page>(
            R"(Page { Container { Container { objectName: "c"; preferredWidth: 10; preferredHeight: 10 } } })");
        auto *node = page->findChild<Control *>("c");
        node->setOpacity(0);
        QCOMPARE(node->opacity(), 0.f);
        QVERIFY(node->item()->opacity() > 0.5);
        QTRY_COMPARE(node->item()->opacity(), 0.);
        {
            const ImplicitAnimationController off =
                ImplicitAnimationController::create(node, "opacity").enabled(false);
            node->setOpacity(1);
            QCOMPARE(node->item()->opacity(), 1.);
        }
        node->setOpacity(0);
        QVERIFY(node->item()->opacity() > 0.5);
    }

    void customControl() {
        class Mine : public CustomControl {
          public:
            Mine() {
                setRoot(Container::create().preferredSize(33, 44));
            }
        };
        auto *mine = new Mine;
        Application::instance()->setScene(Page::create().content(Container::create().add(mine)));
        QTRY_COMPARE(mine->frame().size(), QSizeF(33, 44));
    }
};

CASCADES_TEST_MAIN(TestControls)
#include "tst_controls.moc"
