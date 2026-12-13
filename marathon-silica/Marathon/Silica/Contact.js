.pragma library

// The kinds of number and address a contact keeps, as marathon-davd names them.
var phoneKinds = ["mobile", "home", "work", "other", "fax"];
var emailKinds = ["home", "work", "other"];

function digits(number) {
    return String(number || "").replace(/\D/g, "");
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

function sameEmail(a, b) {
    return String(a || "").trim().toLowerCase() === String(b || "").trim().toLowerCase();
}

// A contact's numbers or addresses as {type, value}, from its list or its one
// `key` field; one empty entry when it has none, to type into.
function entries(contact, listKey, key, kind) {
    const list = contact && contact[listKey] && contact[listKey].length > 0 ? contact[listKey]
        : contact && contact[key] ? [{ type: kind, value: contact[key] }] : [];
    const out = list.map(e => ({ type: e.type || kind, value: String(e.value || "") }));
    return out.length > 0 ? out : [{ type: kind, value: "" }];
}

function phones(contact) {
    return entries(contact, "phones", "phone", "mobile");
}

function emails(contact) {
    return entries(contact, "emails", "email", "home");
}

// `list` with `value` as a new `kind` entry, unless it already has it.
function withEntry(list, value, kind, same) {
    value = String(value || "").trim();
    if (value === "" || list.some(e => same(e.value, value)))
        return list;
    return list.filter(e => e.value !== "").concat([{ type: kind, value: value }]);
}

// The contact that keeps this number (or, without one, this address).
function find(contacts, number, email) {
    return (contacts || []).find(c => c && (number ? phones(c).some(e => sameNumber(e.value, number))
        : email ? emails(c).some(e => e.value !== "" && sameEmail(e.value, email)) : false)) || null;
}

// By name, matching the name or any of the numbers.
function search(contacts, query) {
    const q = String(query || "").trim().toLowerCase();
    const qDigits = digits(q);
    return (contacts || []).filter(c => c && (q.length === 0 || String(c.name || "").toLowerCase().indexOf(q) !== -1
        || (qDigits.length > 0 && phones(c).some(e => digits(e.value).indexOf(qDigits) !== -1))))
        .sort((a, b) => String(a.name || "").localeCompare(String(b.name || "")));
}
