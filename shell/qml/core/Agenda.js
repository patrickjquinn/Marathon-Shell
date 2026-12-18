.pragma library

// The calendar's events that fall on a day, all-day ones first, then by
// time. The recurrence rules match the calendar's own (calendarmanagercpp).
function pad(n) {
    return n < 10 ? "0" + n : String(n);
}

function isoDate(d) {
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
}

// A synced event can span days; its end, all day or at midnight, is
// exclusive.
function spans(event, key) {
    if (!event.endDate || key <= event.date)
        return false;
    return key < event.endDate || (key === event.endDate && !event.allDay && event.endTime !== "00:00");
}

function occursOn(event, day) {
    const key = isoDate(day);
    if (event.date === key || spans(event, key))
        return true;
    const recurring = event.recurring || "none";
    if (recurring === "none" || !event.date)
        return false;
    const parts = event.date.split("-").map(Number);
    const start = new Date(parts[0], parts[1] - 1, parts[2]);
    const target = new Date(day.getFullYear(), day.getMonth(), day.getDate());
    if (isNaN(start.getTime()) || target < start)
        return false;
    const days = Math.round((target - start) / 86400000);
    if (recurring === "daily")
        return true;
    if (recurring === "weekly")
        return days % 7 === 0;
    if (recurring === "monthly")
        return start.getDate() === target.getDate();
    return false;
}

function forDay(events, day) {
    return (events || []).filter(e => occursOn(e, day)).sort((a, b) => {
        if (!!a.allDay !== !!b.allDay)
            return a.allDay ? -1 : 1;
        return (a.time || "").localeCompare(b.time || "");
    });
}

// The next event from `now` within `days` days, with the day it falls on:
// today's timed ones still to start, then each later day's in its order.
// One already under way, from an earlier day, is not next.
function next(events, now, days) {
    const nowTime = pad(now.getHours()) + ":" + pad(now.getMinutes());
    for (let i = 0; i < days; ++i) {
        const day = new Date(now.getFullYear(), now.getMonth(), now.getDate() + i);
        const key = isoDate(day);
        const found = forDay(events, day).find(e => !(e.date !== key && spans(e, key)) && (i > 0 || (!e.allDay && (e.time || "") >= nowTime)));
        if (found)
            return {
                event: found,
                day: day
            };
    }
    return null;
}
