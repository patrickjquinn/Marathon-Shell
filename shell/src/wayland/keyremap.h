#pragma once

#include <QHash>
#include <QString>
#include <QVariantMap>

// Settings > Keyboard > Key remapping: a hardware key, by its evdev code, to
// another key ("key:<code>"), an app ("app:<id>") or a shell action
// ("action:<name>").
namespace KeyRemap {

    struct Target {
        // 0 for an app or action.
        quint32 key = 0;
        QString action;
    };

    // The power key stays the way out of any mapping. The volume and
    // assistant keys are read from /dev/input as well (power.rs), so a
    // mapping could not stop what they already do.
    inline bool remappable(quint32 code) {
        switch (code) {
            case 114: // KEY_VOLUMEDOWN
            case 115: // KEY_VOLUMEUP
            case 116: // KEY_POWER
            case 582: // KEY_VOICECOMMAND
            case 583: // KEY_ASSISTANT
                return false;
            default: return code > 0 && code < 0x300;
        }
    }

    inline bool parse(const QString &value, Target *target) {
        if (value.startsWith(QLatin1String("key:"))) {
            bool          ok   = false;
            const quint32 code = value.mid(4).toUInt(&ok);
            if (!ok || !remappable(code))
                return false;
            *target = {code, {}};
            return true;
        }
        if ((value.startsWith(QLatin1String("app:")) && value.size() > 4) ||
            (value.startsWith(QLatin1String("action:")) && value.size() > 7)) {
            *target = {0, value};
            return true;
        }
        return false;
    }

    inline QHash<quint32, Target> table(const QVariantMap &map) {
        QHash<quint32, Target> out;
        for (auto it = map.constBegin(); it != map.constEnd(); ++it) {
            bool          ok   = false;
            const quint32 code = it.key().toUInt(&ok);
            Target        target;
            if (ok && remappable(code) && parse(it.value().toString(), &target) &&
                target.key != code)
                out.insert(code, target);
        }
        return out;
    }

    // An action key repeats while held only where repeating means more.
    inline bool repeats(const QString &action) {
        return action == QLatin1String("action:brightness-up") ||
            action == QLatin1String("action:brightness-down");
    }

} // namespace KeyRemap
