// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MPL-2.0
//
// pacificFieldTap: a tap on the field that already has the focus, which
// WebKit does not report, so the browser can bring the keyboard back. Not for
// inputmode=none. Every frame, isolated script world.
(function() {
    if (window.__pacificFieldTap) return;
    window.__pacificFieldTap = true;
    window.addEventListener('click', function(e) {
        var a = document.activeElement;
        if (!e.isTrusted || !a || a === document.body || a.inputMode === 'none') return;
        if (a !== e.target && !a.contains(e.target)) return;
        try { window.webkit.messageHandlers.pacificFieldTap.postMessage({}); } catch (err) {}
    }, { capture: true, passive: true });
})();
