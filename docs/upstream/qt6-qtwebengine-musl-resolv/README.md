# qt6-qtwebengine on musl: the DNS config reader reads uninitialised memory

Status: patch ready. It has not been sent to aports or built, pending a decision.

## Symptom

Any process that starts QtWebEngine on Alpine (Mail's HTML body, Browser,
Maps) can SIGSEGV while QtWebEngine's in-process network service starts.
The tests show it: `Qml_apps_email_tests` crashed in
`MailPages::test_messageHtmlUsesWebView` in CI runs 47725994714 and
47786643098, at the same `strlen` page offset each time. #368 stopped the
crash in that suite with a `WebEngineView` stub. The bug is still in the
package that Marathon images ship.

## Cause

`alpine:edge`, `qt6-qtwebengine-6.140.0-r5` (Qt 6.12.0, Chromium
140-based), aarch64. Backtrace with `qt6-qtwebengine-dbg`:

```
Thread "ThreadPoolForeg" received signal SIGSEGV
#0 strlen (musl)
#1 net::internal::DnsConfigServiceLinux::ConfigReader::WorkItem::DoWork()
#2 net::(anonymous namespace)::DoWork(...)
...
#13 base::internal::WorkerThread::RunWorker()
```

Upstream `net/dns/public/scoped_res_state.cc` uses `res_ninit(&res_)` and
returns `res_` from `state()`, except on OpenBSD and Fuchsia, which use
the global `_res`. musl has no `res_ninit`, so aports'
`0004-qt-musl-resolve.patch` moves the constructor onto the `_res` path
(`|| defined(_GNU_SOURCE)`) but leaves `state()` alone. `state()` still
returns the member `res_`, and nothing ever writes it, so
`ConvertResStateToDnsConfig` reads heap garbage. It follows `dnsrch`
pointers such as `0x1`, `0x14`, `0x1c` and `0x0010000500000003`, so whether
it crashes depends on what was on the heap.

The Alpine `chromium` package has the same constructor patch
(`no-res-ninit-nclose.patch`). It never hits the bug because
`disable-dns_config_service.patch` builds the Fuchsia stub in place of
`dns_config_service_linux.cc`, so the reader never runs. qt6-qtwebengine
took the first patch but not the second.

## Fix

[`0004-qt-musl-resolve.patch`](0004-qt-musl-resolve.patch) is aports'
patch with one more hunk. `state()` now takes the same condition as the
constructor, so it returns the `_res` that the constructor zeroed:

```diff
 const struct __res_state& ScopedResState::state() const {
   DCHECK(IsValid());
-#if BUILDFLAG(IS_OPENBSD) || BUILDFLAG(IS_FUCHSIA)
+#if BUILDFLAG(IS_OPENBSD) || BUILDFLAG(IS_FUCHSIA) || defined(_GNU_SOURCE)
   return _res;
```

musl's `res_init()` does nothing, so the reader sees an empty config. That
has the same effect as Alpine chromium's stub: no nameservers from
resolv.conf, and lookups go through `getaddrinfo`. An alternative fix is to
carry `disable-dns_config_service.patch` into qt6-qtwebengine as well.

The patch applies to the qtwebengine-chromium `140-based` sources with
`git apply` (every hunk with an offset, the same as the current 0004). It
has not been built.

## Checking a rebuilt package

The reproduction is a QML test that loads a `WebEngineView` lazily and
drops it 0–400 ms later. Run it in `alpine:edge` under CPU load:

```qml
// Body.qml
import QtQuick
import QtWebEngine
WebEngineView {
    property string html
    onHtmlChanged: loadHtml(html)
}
```

```qml
// tst_lazy.qml
import QtQuick
import QtTest
TestCase {
    id: tc
    name: "Lazy"
    when: windowShown
    visible: true
    width: 540; height: 1140
    Component {
        id: page
        Item {
            width: 540; height: 1140
            Loader { objectName: "body"; anchors.fill: parent; active: false
                     source: "Body.qml"; onLoaded: item.html = "<p>Hi</p>" }
        }
    }
    function test_web() {
        const l = findChild(createTemporaryObject(page, tc), "body");
        l.active = true;
        wait(Math.floor(Math.random() * 400));
    }
}
```

```sh
LANG=C QT_QPA_PLATFORM=offscreen QTWEBENGINE_DISABLE_SANDBOX=1 \
    /usr/lib/qt6/bin/qmltestrunner -input tst_lazy.qml
```

With 8 busy loops on 8 cores, `6.140.0-r5` crashed 4 times in 100 runs.
For a backtrace, run the same command under
`gdb -batch -ex run -ex bt --args …` with `qt6-qtwebengine-dbg` installed.
A fixed package should pass every run. To confirm the reader now sees
`_res`, break on
`net::internal::DnsConfigServiceLinux::ConfigReader::WorkItem::DoWork`.
