.pragma library

const twoDigitCountryCodes = ["20", "27", "30", "31", "32", "33", "34", "36", "39", "40", "41", "43", "44", "45", "46", "47", "48", "49", "51", "52", "53", "54", "55", "56", "57", "58", "60", "61", "62", "63", "64", "65", "66", "81", "82", "84", "86", "90", "91", "92", "93", "94", "95", "98"];

// Short codes networks route to emergency services, with or without a SIM.
const emergencyNumbers = ["112", "911", "999", "000", "110", "119", "118"];

// The call buttons' colours, as the shell's incoming call draws them.
var endCallColor = "#e5483f";
var answerColor = "#289048";

function dialable(text) {
    return String(text || "").replace(/[^0-9+*#]/g, "");
}

function digits(number) {
    return String(number || "").replace(/\D/g, "");
}

function group(d) {
    const out = [];
    while (d.length > 4) {
        out.push(d.slice(0, 3));
        d = d.slice(3);
    }
    if (d.length > 0)
        out.push(d);
    return out.join(" ");
}

// Display grouping only; never rewrites the stored number.
function format(number) {
    const raw = String(number || "").trim();
    if (/[*#,;pPwW]/.test(raw))
        return raw;
    const d = digits(raw);
    if (d.length === 0)
        return raw.charAt(0) === "+" ? "+" : "";
    if (raw.charAt(0) !== "+")
        return group(d);
    const ccLength = (d.charAt(0) === "1" || d.charAt(0) === "7") ? 1 : twoDigitCountryCodes.indexOf(d.slice(0, 2)) !== -1 ? 2 : 3;
    const rest = d.slice(ccLength);
    return "+" + d.slice(0, ccLength) + (rest.length > 0 ? " " + group(rest) : "");
}

// Trailing 9 digits drop trunk/country prefixes: "+1 555 123 4567" == "5551234567".
function sameNumber(a, b) {
    const x = digits(a);
    const y = digits(b);
    if (x.length === 0 || y.length === 0)
        return false;
    if (x.length < 9 || y.length < 9)
        return x === y;
    return x.slice(-9) === y.slice(-9);
}

// Telephony.calls, the one in front first.
function parseCalls(json) {
    try {
        return JSON.parse(json || "[]");
    } catch (e) {
        return [];
    }
}

// A carrier code such as *100#, which goes to the network as USSD, as
// marathon-telephonyd checks it; *#06# (the IMEI) is not one.
function isUssd(code) {
    const c = String(code || "").trim();
    return /^[*#][0-9*#]*#$/.test(c) && c.length >= 2 && c !== "*#06#";
}

function isEmergency(number) {
    return emergencyNumbers.indexOf(String(number || "").trim()) !== -1;
}

function duration(seconds) {
    const s = Math.max(0, Math.floor(Number(seconds) || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = (s % 60 < 10 ? "0" : "") + s % 60;
    return h > 0 ? h + ":" + (m < 10 ? "0" : "") + m + ":" + sec : m + ":" + sec;
}

// "Grace Hopper" -> "GH"; empty for a number without a name.
function initials(name) {
    return String(name || "").trim().split(/\s+/).filter(w => w.length > 0).slice(0, 2).map(w => w[0].toUpperCase()).join("");
}

// History rows carry seconds or milliseconds depending on the backend.
function timestampMs(ts) {
    const n = Number(ts);
    if (!Number.isFinite(n) || n <= 0)
        return 0;
    return n < 1e11 ? n * 1000 : n;
}

function filterContacts(contacts, query) {
    const q = String(query || "").trim().toLowerCase();
    if (q.length === 0)
        return contacts;
    const qDigits = digits(q);
    return contacts.filter(c => c && ((c.name || "").toLowerCase().indexOf(q) !== -1 || (qDigits.length > 0 && digits(c.phone).indexOf(qDigits) !== -1)));
}

function missedSince(history, sinceMs) {
    return (history || []).filter(c => c && c.type === "missed" && timestampMs(c.timestamp) > sinceMs).length;
}

// Consecutive calls with one number and type share a row.
function groupCalls(history) {
    const out = [];
    for (const c of history || []) {
        const last = out[out.length - 1];
        if (last && last.type === c.type && sameNumber(last.number, c.number))
            last.ids.push(c.id);
        else
            out.push(Object.assign({}, c, { ids: [c.id] }));
    }
    return out;
}

// Favourites first under "*", then alphabetical under each name's initial ("#" if not a letter).
function peopleRows(contacts, query) {
    const byName = (a, b) => String(a.name || "").localeCompare(String(b.name || ""));
    const initial = c => {
        const ch = String(c.name || "").trim().charAt(0).toUpperCase();
        return ch.toLowerCase() !== ch ? ch : "#";
    };
    const all = filterContacts(contacts, query).slice().sort(byName);
    return all.filter(c => c.favorite === true).map(c => Object.assign({ section: "*" }, c))
        .concat(all.filter(c => c.favorite !== true).map(c => Object.assign({ section: initial(c) }, c)));
}

function lastOutgoing(history) {
    let best = null;
    for (const c of history || []) {
        if (c && c.type === "outgoing" && c.number && (!best || timestampMs(c.timestamp) > timestampMs(best.timestamp)))
            best = c;
    }
    return best ? String(best.number) : "";
}

function kindName(kind) {
    switch (kind) {
    case "mobile":
        return qsTr("Mobile");
    case "home":
        return qsTr("Home");
    case "work":
        return qsTr("Work");
    case "fax":
        return qsTr("Fax");
    default:
        return qsTr("Other");
    }
}

// A contact's numbers or addresses as {type, value}, from its list or its one
// `key` field; one empty entry when it has none, to type into.
function contactEntries(contact, listKey, key, kind) {
    const list = contact && contact[listKey] && contact[listKey].length > 0 ? contact[listKey]
        : contact && contact[key] ? [{ type: kind, value: contact[key] }] : [];
    const out = list.map(e => ({ type: e.type || kind, value: String(e.value || "") }));
    return out.length > 0 ? out : [{ type: kind, value: "" }];
}
