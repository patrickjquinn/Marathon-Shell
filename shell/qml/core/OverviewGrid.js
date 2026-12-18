.pragma library

// Switcher columns by width in Silica units (screen pixels / pixel ratio):
// BB10's two on phones; three or four only where each cover still gets 296
// units, on tablets and HDMI screens.
function columns(width, pixelRatio) {
    const units = Math.max(0, width) / Math.max(0.75, pixelRatio || 1);
    return Math.max(2, Math.min(4, Math.floor(units / 296)));
}

// Three rows where two would make the cards taller than 1.4 times their width.
function rows(width, height, columnCount) {
    return height / 2 > 1.4 * width / columnCount ? 3 : 2;
}
