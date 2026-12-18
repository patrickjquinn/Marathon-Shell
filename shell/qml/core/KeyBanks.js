.pragma library

// Widths in pixels, scale in pixels per 160-dpi unit. Above 680 units the
// letters part into two thumb groups, each at most 424 units wide, unless the
// user joined them.
function banks(width, scale, joined) {
    const optional = width >= 680 * scale;
    if (!optional || joined)
        return { split: false, optional: optional, first: width, second: 0 };
    const reach = 424 * scale;
    const side = Math.max(1, Math.min(reach, Math.floor(width * 0.44)));
    return { split: true, optional: true, first: side, second: side };
}

// A row's share for one group: the leading half takes the middle letter of
// an odd row (G on English QWERTY).
function half(row, trailing) {
    const middle = Math.ceil(row.length / 2);
    return trailing ? row.slice(middle) : row.slice(0, middle);
}
