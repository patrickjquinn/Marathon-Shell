.pragma library

// Switcher columns: BB10's two on a phone (large is false below a 7"
// diagonal, Silica's Screen.Large); on tablets and HDMI screens three or four
// where each cover still gets 296 Silica units (screen pixels / pixel ratio).
// The Q25's square 720 px at a low pixel ratio is 900 units, yet a phone.
function columns(width, pixelRatio, large) {
    if (!large)
        return 2;
    const units = Math.max(0, width) / Math.max(0.75, pixelRatio || 1);
    return Math.max(2, Math.min(4, Math.floor(units / 296)));
}

// Three rows where two would make the cards taller than 1.4 times their width.
function rows(width, height, columnCount) {
    return height / 2 > 1.4 * width / columnCount ? 3 : 2;
}
