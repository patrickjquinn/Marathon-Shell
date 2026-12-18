#pragma once

#include <QProcess>
#include <QString>
#include <QStringList>

namespace marathon {

    // A program and its arguments, started as given: no splitting, quoting or shell.
    struct ProcessCommand {
        QString     program;
        QStringList arguments;

        void        start(QProcess &process) const {
            process.setProgram(program);
            process.setArguments(arguments);
            process.start();
        }

        // A desktop entry's Exec line: split, or run by /bin/sh when it uses the shell.
        static ProcessCommand desktop(const QString &command, const QStringList &parts = {}) {
            const QStringList split = parts.isEmpty() ? QProcess::splitCommand(command) : parts;
            const bool shell = split.isEmpty() || command.contains('|') || command.contains('&') ||
                command.contains(';') || command.contains('>') || command.contains('<');
            if (shell)
                return {QStringLiteral("/bin/sh"), {QStringLiteral("-c"), command}};
            return {split.first(), split.mid(1)};
        }
    };

} // namespace marathon
