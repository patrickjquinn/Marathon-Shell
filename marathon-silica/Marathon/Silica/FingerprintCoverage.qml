import QtQuick
import Sailfish.Silica as S

// Phosphor's fingerprint glyph, as the shell's icons draw it: the Thin
// outline, its ridges lit and thickened one after another from the core
// outwards as the touches of an enrolment cover more of the finger. A ridge
// thickens by stroking its own outline, so it never sits beside it. A
// finger on the sensor lights the outline; an error turns the print red.
// Painted only when these change.
Canvas {
    id: root

    // 0 to 1: the share of the touches taken.
    property real coverage: 0
    property color litColor: S.Theme.highlightColor
    property color restColor: S.Theme.rgba(S.Theme.primaryColor, S.Theme.opacityLow)
    property color errorColor: S.Theme.errorColor
    property bool touching: false
    property bool error: false
    property bool animated: !S.Theme.reduceMotion
    // How long a change of coverage takes to show.
    property int fillDuration: 260
    property real shown: coverage
    // Snaps on and off: a whole read can take 300 ms.
    property real glow: touching ? 1 : 0
    property real alarm: error ? 1 : 0
    // Phosphor 2 Thin "fingerprint" (MIT) in font units: 1024 to the em,
    // y up, ascender 960, strokes 32 wide; the copy adds weight to them. The
    // frame is the bounds with room for the weight; the core is the centre
    // of the innermost ridge.
    readonly property string thinPath: "M272 448Q272 448 272 448Q272 447 272 446Q272 383 258 323Q243 263 216 210L217 213Q215 209 211 206Q207 204 203 204Q203 204 203 204Q203 204 203 204Q201 204 199 204Q197 205 196 206Q192 208 190 212Q187 216 187 220Q187 222 188 224Q188 226 188 228V227Q213 275 226 331Q240 387 240 446Q240 447 240 448Q240 448 240 448Q240 448 240 448Q240 448 240 448Q240 513 268 568Q295 623 341 660H342Q344 662 346 663Q349 664 352 664Q359 664 364 659Q368 654 368 648Q368 644 366 641Q365 638 362 635Q321 602 296 554Q272 505 272 448Q272 448 272 448Q272 448 272 448ZM512 464Q505 464 500 460Q496 455 496 448Q496 398 490 349Q483 301 471 255Q459 209 441 165Q423 121 400 80L402 84Q401 82 400 80Q400 78 400 76Q400 70 404 65Q409 60 416 60Q421 60 424 62Q428 65 430 68Q453 110 471 154Q490 199 502 247Q515 295 521 345Q528 396 528 448Q528 455 524 460Q519 464 512 464ZM512 592Q452 592 410 550Q368 508 368 448Q368 441 372 436Q377 432 384 432Q391 432 396 436Q400 441 400 448Q400 494 433 527Q466 560 512 560Q558 560 591 527Q624 494 624 448Q624 448 624 447Q624 446 624 446Q624 395 618 346Q613 296 602 249Q591 202 575 156Q559 111 538 68L540 73Q540 72 540 70Q539 68 539 66Q539 60 544 55Q548 50 555 50Q560 50 564 52Q567 55 569 59V60Q590 102 606 148Q622 194 633 242Q644 291 650 342Q656 393 656 446Q656 446 656 447Q656 448 656 448Q656 508 614 550Q572 592 512 592ZM512 848Q429 848 356 816Q284 785 230 730Q175 676 144 604Q112 531 112 448Q112 448 112 448Q112 448 112 448Q112 415 106 384Q101 352 90 323L91 325Q91 324 90 322Q90 321 90 319Q90 313 94 308Q99 303 106 303Q111 303 116 306Q120 310 121 315Q132 344 138 378Q144 412 144 448Q144 448 144 448Q144 448 144 448Q144 524 173 591Q202 658 252 708Q302 758 369 787Q436 816 512 816Q588 816 655 787Q722 758 772 708Q822 658 851 591Q880 524 880 448Q880 448 880 448Q880 448 880 448Q880 389 874 332Q868 275 857 220L859 227Q858 226 858 226Q858 225 858 224Q858 218 862 214Q866 209 871 208Q872 208 872 208Q873 208 874 208Q880 208 884 212Q889 215 890 221Q900 272 906 330Q912 388 912 448Q912 448 912 448Q912 448 912 448Q912 531 880 604Q849 676 794 730Q740 785 668 816Q595 848 512 848ZM374 336Q374 336 373 336Q372 336 371 336Q365 336 361 332Q357 329 356 323Q345 270 326 223Q308 176 283 134L285 137Q284 135 284 133Q283 131 283 129Q283 122 288 118Q292 113 299 113Q303 113 307 115Q311 117 313 121Q338 163 356 212Q375 260 386 312L387 317Q387 317 387 318Q387 319 387 320Q387 326 384 330Q380 335 375 336H374ZM512 720Q503 720 494 720Q485 719 477 718H478Q472 717 468 712Q465 708 465 702Q465 695 470 690Q474 686 481 686Q481 686 482 686Q482 686 482 686Q489 687 496 688Q504 688 512 688Q562 688 605 669Q649 650 682 618Q714 585 733 541Q752 498 752 448Q752 415 750 382Q748 349 744 317V322Q744 322 744 322Q744 321 744 320Q744 314 748 310Q752 305 758 304H760Q760 304 760 304Q760 304 760 304Q766 304 770 308Q775 312 776 318Q780 347 782 380Q784 413 784 447Q784 448 784 448Q784 448 784 448Q784 504 763 554Q741 603 704 640Q667 677 618 699Q568 720 512 720ZM740 208Q739 208 738 208Q737 208 736 208Q730 208 726 204Q722 201 720 196Q716 179 711 162Q706 144 700 127Q699 126 699 124Q699 123 699 121Q699 115 704 110Q708 105 715 105Q720 105 724 108Q729 112 730 117Q736 134 742 152Q747 170 751 188Q751 189 752 190Q752 191 752 192Q752 198 748 202Q745 206 740 207Z"
    readonly property rect frame: Qt.rect(74, 34, 854, 830)
    readonly property real weight: 20
    readonly property point core: Qt.point(512, 448)
    // The outline's ridges, nearest the core first.
    readonly property var ridges: byDistance(thinPath)

    function byDistance(path) {
        return path.match(/M[^M]*/g).map(d => {
            const n = d.match(/-?\d+/g).map(Number);
            let sum = 0;
            for (let i = 0; i + 1 < n.length; i += 2)
                sum += Math.hypot(n[i] - core.x, n[i + 1] - core.y);
            return {
                "d": d,
                "far": sum / Math.floor(n.length / 2)
            };
        }).sort((a, b) => a.far - b.far).map(r => r.d);
    }

    implicitWidth: S.Theme.itemSizeHuge * 2
    implicitHeight: implicitWidth * frame.height / frame.width
    // The glyph's own aspect; a caller's height only adds room around it.
    height: width * frame.height / frame.width
    Accessible.role: Accessible.ProgressBar
    Accessible.name: qsTr("Fingerprint coverage")
    onShownChanged: requestPaint()
    onGlowChanged: requestPaint()
    onAlarmChanged: requestPaint()
    onLitColorChanged: requestPaint()
    onRestColorChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onPaint: {
        const ctx = getContext("2d");
        ctx.reset();
        const s = Math.min(width / frame.width, height / frame.height);
        const x = (width - frame.width * s) / 2 - frame.x * s;
        const y = (height + frame.height * s) / 2 + frame.y * s;
        ctx.setTransform(s, 0, 0, -s, x, y);
        const red = Qt.rgba(errorColor.r, errorColor.g, errorColor.b, alarm);
        const rest = Qt.tint(Qt.tint(restColor, Qt.rgba(litColor.r, litColor.g, litColor.b, 0.6 * glow)), red);
        ctx.fillStyle = rest;
        ctx.path = thinPath;
        ctx.fill();
        const filled = Math.max(0, Math.min(1, shown)) * ridges.length;
        const lit = Qt.tint(litColor, red);
        ctx.lineJoin = "round";
        for (let i = 0; i < ridges.length && i < filled; ++i) {
            const part = Math.min(1, filled - i);
            const tone = Qt.tint(rest, Qt.rgba(lit.r, lit.g, lit.b, part));
            ctx.path = ridges[i];
            ctx.fillStyle = tone;
            ctx.strokeStyle = tone;
            ctx.lineWidth = weight * part;
            ctx.fill();
            ctx.stroke();
        }
    }

    Behavior on shown {
        enabled: root.animated

        NumberAnimation {
            duration: root.fillDuration
            easing.type: Easing.OutCubic
        }
    }

    Behavior on alarm {
        enabled: root.animated

        NumberAnimation {
            duration: 160
        }
    }
}
