import MarathonOS.Shell 1.0
import QtQuick

// The battery as one Phosphor-Thin glyph: the fill is the level, its colour
// the power mode (saver amber, performance accent, low red), a bolt in the
// body means charging. Drawn on the glyph's 1024 grid with its 32 stroke.
Canvas {
    id: root

    property int level: -1
    property bool charging: false
    // Power's profile: "power-saver", "balanced" or "performance".
    property string mode: "balanced"
    property color color: MColors.textPrimary
    property int size: 24

    readonly property color fillColor: mode === "power-saver" ? MColors.batterySaver : mode === "performance" ? MColors.batteryPerformance : level >= 0 && level <= 15 && !charging ? MColors.error : color

    width: size
    height: size
    renderStrategy: Canvas.Cooperative
    Accessible.ignored: true

    onLevelChanged: requestPaint()
    onChargingChanged: requestPaint()
    onFillColorChanged: requestPaint()
    onColorChanged: requestPaint()
    onSizeChanged: requestPaint()

    onPaint: {
        const ctx = getContext("2d");
        ctx.reset();
        ctx.scale(width / 1024, height / 1024);
        const bolt = [[532, 286], [372, 548], [478, 548], [436, 738], [596, 476], [490, 476]];
        function boltPath() {
            ctx.beginPath();
            ctx.moveTo(bolt[0][0], bolt[0][1]);
            for (let i = 1; i < bolt.length; ++i)
                ctx.lineTo(bolt[i][0], bolt[i][1]);
            ctx.closePath();
        }
        ctx.lineJoin = "round";
        ctx.lineCap = "round";
        if (level >= 0) {
            ctx.fillStyle = fillColor;
            ctx.beginPath();
            ctx.roundedRect(128, 304, Math.max(48, 672 * Math.min(level, 100) / 100), 416, 24, 24);
            ctx.fill();
        }
        if (charging) {
            // A gap cut round the bolt keeps it legible on any fill.
            ctx.globalCompositeOperation = "destination-out";
            ctx.lineWidth = 80;
            boltPath();
            ctx.fill();
            ctx.stroke();
            ctx.globalCompositeOperation = "source-over";
            ctx.fillStyle = color;
            boltPath();
            ctx.fill();
        }
        ctx.strokeStyle = color;
        ctx.lineWidth = 32;
        ctx.beginPath();
        ctx.roundedRect(64, 256, 800, 512, 64, 64);
        ctx.stroke();
        ctx.beginPath();
        ctx.moveTo(992, 384);
        ctx.lineTo(992, 640);
        ctx.stroke();
        if (level < 0 && !charging) {
            ctx.beginPath();
            ctx.moveTo(464, 400);
            ctx.lineTo(464, 560);
            ctx.moveTo(464, 632);
            ctx.lineTo(464, 640);
            ctx.stroke();
        }
    }
}
