#include <QTest>

#include "keyremap.h"

class TestKeyRemap : public QObject {
    Q_OBJECT

  private slots:
    void keysAppsAndActions() {
        const auto table =
            KeyRemap::table({{QStringLiteral("100"), QStringLiteral("key:1")},
                             {QStringLiteral("41"), QStringLiteral("app:phone")},
                             {QStringLiteral("30"), QStringLiteral("action:flashlight")}});
        QCOMPARE(table.size(), 3);
        QCOMPARE(table.value(100).key, 1u);
        QVERIFY(table.value(100).action.isEmpty());
        QCOMPARE(table.value(41).key, 0u);
        QCOMPARE(table.value(41).action, QStringLiteral("app:phone"));
        QCOMPARE(table.value(30).action, QStringLiteral("action:flashlight"));
    }
    void powerAndSideKeysStay() {
        // Power is the way out; volume and assist are also read from /dev/input.
        for (const char *code : {"116", "114", "115", "582", "583"})
            QVERIFY(KeyRemap::table({{QLatin1String(code), QStringLiteral("key:1")}}).isEmpty());
        QVERIFY(KeyRemap::table({{QStringLiteral("30"), QStringLiteral("key:116")}}).isEmpty());
    }
    void malformedEntriesAreDropped() {
        const auto table = KeyRemap::table({{QStringLiteral("x"), QStringLiteral("key:1")},
                                            {QStringLiteral("0"), QStringLiteral("key:1")},
                                            {QStringLiteral("31"), QStringLiteral("key:")},
                                            {QStringLiteral("32"), QStringLiteral("app:")},
                                            {QStringLiteral("33"), QStringLiteral("action:")},
                                            {QStringLiteral("34"), QStringLiteral("launch:x")},
                                            {QStringLiteral("35"), QStringLiteral("key:35")},
                                            {QStringLiteral("2000"), QStringLiteral("key:1")}});
        QVERIFY(table.isEmpty());
    }
    void onlyBrightnessRepeats() {
        QVERIFY(KeyRemap::repeats(QStringLiteral("action:brightness-up")));
        QVERIFY(KeyRemap::repeats(QStringLiteral("action:brightness-down")));
        QVERIFY(!KeyRemap::repeats(QStringLiteral("action:flashlight")));
        QVERIFY(!KeyRemap::repeats(QStringLiteral("app:phone")));
    }
};

QTEST_APPLESS_MAIN(TestKeyRemap)
#include "test_keyremap.moc"
