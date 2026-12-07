import QtQuick
import QtQuick.Window
import QtTest
import MarathonOS.Shell
import "../../shell/qml/keyboard/UI"

// The letters' keyboard as typed on: every drawn key is its own touch
// target, and a fast two-thumb burst types every letter in order.
TestCase {
    name: "KeyboardTyping"
    when: windowShown

    property string typed: ""

    function row(chars) {
        return {
            "keys": chars.split("").map(function (c) {
                return {
                    "char": c,
                    "alts": []
                };
            })
        };
    }

    Window {
        width: 450
        height: 260
        visible: true

        DynamicLayout {
            id: dynamic

            y: 20
            width: 450
            layoutData: ({
                    "id": "en_US",
                    "rtl": false,
                    "rows": [row("qwertyuiop"), row("asdfghjkl"), row("zxcvbnm")]
                })
            onKeyClicked: function (text) {
                typed += text;
            }
            onSpaceClicked: typed += " "
        }

        KeyboardTouch {
            id: touch

            y: 20
            width: 450
            height: dynamic.implicitHeight
            layout: dynamic
        }
    }

    function init() {
        typed = "";
        touch._lastLetterAt = 0;
        wait(400);
    }

    function keys(item, out) {
        for (var i = 0; i < item.children.length; i++) {
            var child = item.children[i];
            if (child.isKeyboardKey && child.visible)
                out.push(child);
            else
                keys(child, out);
        }
        return out;
    }

    function key(text) {
        return keys(dynamic, []).find(k => k.text === text);
    }

    function tap(p) {
        touchEvent(touch).press(0, touch, p.x, p.y).commit();
        touchEvent(touch).release(0, touch, p.x, p.y).commit();
    }

    // Inside every letter key, at its centre and a pixel in from each edge,
    // the touch types that key and no other.
    function test_everyDrawnKeyIsItsOwnTarget() {
        const letters = "qwertyuiopasdfghjklzxcvbnm";
        for (const c of letters) {
            const k = key(c);
            const inset = 1;
            const spots = [[k.width / 2, k.height / 2], [inset, k.height / 2], [k.width - inset, k.height / 2], [k.width / 2, inset], [k.width / 2, k.height - inset]];
            for (const s of spots) {
                typed = "";
                tap(touch.mapFromItem(k, s[0], s[1]));
                compare(typed, c, c + " at " + s);
            }
        }
    }

    // A touch in the gap between two keys is the nearer key's.
    function test_gapsBelongToTheNearerKey() {
        const w = key("w"), e = key("e");
        const right = touch.mapFromItem(w, w.width, w.height / 2);
        const left = touch.mapFromItem(e, 0, e.height / 2);
        verify(left.x > right.x);
        tap(Qt.point(right.x + 0.25 * (left.x - right.x), right.y));
        tap(Qt.point(right.x + 0.75 * (left.x - right.x), right.y));
        compare(typed, "we");
    }

    // Where the hide key used to sit, just left of the full stop, the
    // right thumb's space tap types a space.
    function test_theRightThumbsSpaceTapTypesASpace() {
        verify(!key("dismiss"));
        const dot = key(".");
        const p = touch.mapFromItem(dot, -dynamic.unit / 2, dot.height / 2);
        tap(p);
        compare(typed, " ");
    }

    // A thumb that skids along the space bar as it lifts types one space,
    // however far it goes between two reports.
    function test_aSkidOnTheSpaceBarIsOneSpace() {
        const space = key(" ");
        const p = touch.mapFromItem(space, space.width / 2, space.height / 2);
        touchEvent(touch).press(0, touch, p.x, p.y).commit();
        wait(30);
        touchEvent(touch).move(0, touch, p.x + 0.7 * touch.pitch, p.y).commit();
        wait(16);
        touchEvent(touch).release(0, touch, p.x + 0.7 * touch.pitch, p.y).commit();
        compare(typed, " ");
    }

    // A press held a while still types its space when the thumb drifts
    // toward the next letter as it lifts.
    function test_aHeldTapThatDriftsOnTheSpaceBarIsOneSpace() {
        const space = key(" ");
        const p = touch.mapFromItem(space, space.width / 2, space.height / 2);
        touchEvent(touch).press(0, touch, p.x, p.y).commit();
        wait(130);
        touchEvent(touch).move(0, touch, p.x + 0.6 * touch.pitch, p.y - 0.3 * touch.pitch).commit();
        touchEvent(touch).release(0, touch, p.x + 0.6 * touch.pitch, p.y - 0.3 * touch.pitch).commit();
        compare(typed, " ");
    }

    // Two thumbs at ten letters a second: each lands before the other lifts,
    // and its contact slides a little as it comes up.
    function test_twoThumbBurstTypesEveryLetterInOrder() {
        const text = "the quick brown fox jumps over the lazy dog";
        const left = "qwertasdfgzxcvb";
        const events = [];
        let t = 0;
        let last = 1;
        const free = [0, 0];
        for (const c of text) {
            const k = key(c);
            const thumb = c === " " ? 1 - last : (left.indexOf(c) >= 0 ? 0 : 1);
            t = Math.max(t, free[thumb] + 15);
            const p = touch.mapFromItem(k, k.width / 2, k.height / 2);
            // The finger lands a little off centre and drifts as it lifts.
            const jx = ((c.charCodeAt(0) * 7) % 11 - 5) * 0.04 * touch.pitch;
            events.push({
                "t": t,
                "down": true,
                "thumb": thumb,
                "x": p.x + jx,
                "y": p.y
            });
            events.push({
                "t": t + 60,
                "down": false,
                "thumb": thumb,
                "x": p.x + jx + 0.3 * touch.pitch,
                "y": p.y - 0.1 * k.height
            });
            events.push({
                "t": t + 130,
                "up": true,
                "thumb": thumb,
                "x": p.x + jx + 0.45 * touch.pitch,
                "y": p.y - 0.15 * k.height
            });
            free[thumb] = t + 130;
            last = thumb;
            t += 100;
        }
        events.sort((a, b) => a.t - b.t || (a.up ? -1 : 0) - (b.up ? -1 : 0));
        const at = [null, null];
        let now = 0;
        for (const e of events) {
            if (e.t > now) {
                wait(e.t - now);
                now = e.t;
            }
            const seq = touchEvent(touch);
            if (e.up) {
                seq.release(e.thumb, touch, e.x, e.y);
                at[e.thumb] = null;
            } else if (e.down) {
                seq.press(e.thumb, touch, e.x, e.y);
                at[e.thumb] = Qt.point(e.x, e.y);
            } else {
                seq.move(e.thumb, touch, e.x, e.y);
                at[e.thumb] = Qt.point(e.x, e.y);
            }
            const other = 1 - e.thumb;
            if (at[other])
                seq.move(other, touch, at[other].x, at[other].y);
            seq.commit();
        }
        compare(typed, text);
    }
}
