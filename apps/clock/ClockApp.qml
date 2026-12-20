pragma ComponentBehavior: Bound

import QtQuick
import Sailfish.Silica 1.0
import Marathon.Silica 1.0
import Marathon.Platform 1.0
import "ClockLogic.js" as Logic
import "models"
import "pages"
import "cover"

ApplicationWindow {
    id: root

    readonly property var alarms: Alarms.alarms
    property var cities: Logic.parseCities(Settings.get("clock/worldCities", ""), Logic.defaultCities)
    readonly property string localZone: WorldClock.localZone()
    property Stopwatch stopwatch: Stopwatch {
        ticking: Application.state === Qt.ApplicationActive
        onEdited: Settings.set("clock/stopwatch", JSON.stringify(snapshot()))
    }
    property CountdownTimer countdown: CountdownTimer {
        onFinished: {
            if (!root._timerRang)
                Alarms.triggerAlarmNow(qsTr("Timer"));
        }
        onRunningChanged: {
            root._holdBackground(running);
            if (running)
                root._scheduleTimerAlarm();
            else if (remaining > 0)
                root._timerRang = root._cancelTimerAlarm();
            else
                root._timerRang = root._leaveTimerAlarm();
        }
        onEdited: Settings.set("clock/timer", JSON.stringify(snapshot()))
    }
    // Keeps the app from being frozen while a countdown runs.
    property int _backgroundTask: 0
    // The shell alarm that rings the timer, in the timer sound.
    property string _timerAlarm: ""
    property bool _timerRang: false

    function _scheduleTimerAlarm() {
        _cancelTimerAlarm();
        _timerAlarm = Alarms.createAlarm("", qsTr("Timer"), [], {
            at: countdown.endsAt,
            oneShot: true,
            hidden: true,
            vibrate: true,
            snoozeEnabled: false,
            sound: "timer"
        });
        Settings.set("clock/timerAlarm", _timerAlarm);
    }

    // On finishing, the shell rings it; true when there was one.
    function _leaveTimerAlarm() {
        const armed = _timerAlarm !== "";
        _timerAlarm = "";
        Settings.set("clock/timerAlarm", "");
        return armed;
    }

    // True when the shell had already rung it.
    function _cancelTimerAlarm() {
        if (_timerAlarm === "")
            return false;
        const rang = !Alarms.deleteAlarm(_timerAlarm);
        _timerAlarm = "";
        Settings.set("clock/timerAlarm", "");
        return rang;
    }

    function _holdBackground(hold) {
        if (hold && _backgroundTask === 0)
            _backgroundTask = Lifecycle.beginBackgroundTask("countdown-timer", "timer running");
        else if (!hold && _backgroundTask !== 0) {
            Lifecycle.endBackgroundTask(_backgroundTask);
            _backgroundTask = 0;
        }
    }

    Component.onCompleted: {
        stopwatch.restore(Logic.parseState(Settings.get("clock/stopwatch", "")));
        _timerAlarm = Settings.get("clock/timerAlarm", "");
        const missed = countdown.restore(Logic.parseState(Settings.get("clock/timer", "")));
        if (!countdown.running)
            _cancelTimerAlarm();
        if (missed >= 0)
            Notices.show(qsTr("Timer finished at %1").arg(Format.formatDate(new Date(missed), Formatter.TimeValue)));
    }

    function _check(ok) {
        if (!ok)
            Notices.show(qsTr("Couldn't save the alarm. Try again."));
        return ok;
    }

    function editAlarm(alarm) {
        const now = new Date();
        const t = alarm ? Logic.parseTime(alarm.time) : {
            hour: now.getHours(),
            minute: now.getMinutes()
        };
        pageStack.push(Qt.resolvedUrl("pages/AlarmDialog.qml"), {
            app: root,
            alarmId: alarm ? alarm.id : "",
            hour: t.hour,
            minute: t.minute,
            label: alarm && alarm.label !== "Alarm" && alarm.label !== qsTr("Alarm") ? alarm.label : "",
            repeat: alarm && alarm.repeat ? alarm.repeat : []
        });
    }

    function _announce(time, repeat) {
        const now = new Date();
        const when = Logic.nextOccurrence({
            enabled: true,
            time: time,
            repeat: repeat
        }, now);
        if (when)
            Notices.show(Logic.alarmIn(when, now));
    }

    // The alarm's id; "" if it couldn't be saved.
    function saveAlarm(id, hour, minute, label, repeat) {
        const time = Logic.timeString(hour, minute);
        const saved = id === "" ? Alarms.createAlarm(time, label || qsTr("Alarm"), repeat, {
            vibrate: true,
            snoozeEnabled: true,
            snoozeDuration: 10
        }) : Alarms.updateAlarm(id, {
            time: time,
            label: label || qsTr("Alarm"),
            enabled: true,
            repeat: repeat
        }) ? id : "";
        if (_check(saved !== ""))
            _announce(time, repeat);
        return saved;
    }

    function toggleAlarm(id) {
        const alarm = alarms.find(a => a.id === id);
        if (!alarm || !_check(Alarms.updateAlarm(id, {
            enabled: !alarm.enabled
        })))
            return false;
        if (!alarm.enabled)
            _announce(alarm.time, alarm.repeat || []);
        return true;
    }

    function deleteAlarm(id) {
        if (!Alarms.deleteAlarm(id))
            Notices.show(qsTr("Couldn't delete the alarm. Try again."));
    }

    function setTimer(seconds) {
        countdown.set(seconds);
        Settings.set("clock/lastTimer", seconds);
    }

    function _saveCities(next) {
        cities = next;
        Settings.set("clock/worldCities", JSON.stringify(next));
    }

    function addCity(city) {
        if (!cities.some(c => c.name === city.name))
            _saveCities(cities.concat([city]));
    }

    function removeCity(name) {
        _saveCities(cities.filter(c => c.name !== name));
    }

    function moveCity(from, to) {
        _saveCities(Logic.moveCity(cities, from, to));
    }

    function cityTime(city, now) {
        const tz = Logic.zoneFor(city, Logic.knownCities);
        const offset = tz ? WorldClock.utcOffset(tz) : city.offset * 3600;
        if (offset === undefined)
            return {
                time: "—:—",
                diff: tz,
                weekday: ""
            };
        const there = Logic.offsetDate(offset / 3600, now);
        return {
            time: Format.formatDate(there, Formatter.TimeValue),
            diff: tz && tz === localZone ? qsTr("Local") : Logic.offsetLabel(offset + now.getTimezoneOffset() * 60),
            weekday: Qt.locale().dayName(there.getDay(), Locale.ShortFormat).toUpperCase()
        };
    }

    appId: "clock"

    ClockActions {
        app: root
    }

    cover: Component {
        ClockCover {
            alarms: root.alarms
            stopwatch: root.stopwatch
            countdown: root.countdown
            onNewAlarmRequested: {
                root.activate();
                root.editAlarm(null);
            }
        }
    }
    initialPage: Component {
        MainPage {
            app: root
        }
    }
}
