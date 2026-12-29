// Loads QML files of one app, one a line on standard input, and says of each
// on standard output, tab-separated: "renders", "loads" (made, but not a page
// to look at) or "fails"; the file; the first thing that was wrong.
// CASCADES_APP_DIR is the app's directory.
#include <bb/cascades/Application>
#include <bb/cascades/Control>
#include <bb/cascades/Page>
#include <bb/cascades/QmlDocument>
#include <QQmlComponent>
#include <QQuickWindow>
#include <QTest>
#include <QTextStream>

using namespace bb::cascades;

int main(int argc, char **argv) {
    Application app(argc, argv);
    QTextStream in(stdin), out(stdout);
    for (QString file = in.readLine(); !file.isNull(); file = in.readLine()) {
        QQmlComponent component(QmlDocument::defaultDeclarativeEngine(), QUrl::fromLocalFile(file),
                                QQmlComponent::PreferSynchronous);
        const QScopedPointer<QObject> root(component.create());
        QString state = root ? QStringLiteral("loads") : QStringLiteral("fails");
        QString wrong = component.errors().value(0).toString();
        if (root) {
            Control *control = qobject_cast<Control *>(root.data());
            auto    *pane    = qobject_cast<AbstractPane *>(root.data());
            if (control)
                pane = Page::create().content(control);
            if (pane) {
                app.setScene(pane);
                QTest::qWait(20);
                if (!app.mainWindow()->quickWindow()->grabWindow().isNull())
                    state = QStringLiteral("renders");
                app.setScene(nullptr);
                if (control) {
                    control->setParent(nullptr);
                    control->item()->setParentItem(nullptr);
                }
            }
        }
        out << state << '\t' << file << '\t' << wrong.section(u'\n', 0, 0) << Qt::endl;
    }
    return 0;
}
