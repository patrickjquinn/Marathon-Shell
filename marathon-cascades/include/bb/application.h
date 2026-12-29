#ifndef BB_APPLICATION_H
#define BB_APPLICATION_H

#include <bb/global.h>
#include <QGuiApplication>

namespace bb {

    BB_ENUM(ProcessState, Foreground, Background, Stopping);

    class BB_EXPORT Application : public QGuiApplication {
        Q_OBJECT
      public:
        Application(int &argc, char **argv);

        // The app asks to be closed.
        Q_INVOKABLE void requestExit();
        bool             isAutoExit() const {
            return m_autoExit;
        }
        // Off, the app ends itself after manualExit().
        Q_SLOT void        setAutoExit(bool autoExit);
        ProcessState::Type processState() const {
            return m_state;
        }
        // More time after aboutToQuit, in ms; the system gives three seconds.
        void extendTerminationTimeout(int milliseconds = 0);

      Q_SIGNALS:
        void manualExit();
        void autoExitChanged(bool autoExit);
        void processStateChanged(bb::ProcessState::Type processState);

      protected:
        bool event(QEvent *event) override;

      private:
        void               setState(ProcessState::Type state);
        bool               m_autoExit = true;
        bool               m_leaving  = false;
        ProcessState::Type m_state    = ProcessState::Foreground;
    };

    // Who the app is, from its bar-descriptor.xml.
    class BB_EXPORT ApplicationInfo : public QObject {
        Q_OBJECT
        Q_PROPERTY(QString title READ title CONSTANT)
        Q_PROPERTY(QString version READ version CONSTANT)
      public:
        explicit ApplicationInfo(QObject *parent = nullptr);
        QString title() const {
            return m_title;
        }
        QString version() const {
            return m_version;
        }
        // The app's own id, and its author's name.
        QString id() const {
            return m_id;
        }
        QString author() const {
            return m_author;
        }

      private:
        QString m_title, m_version, m_id, m_author;
    };

    class BB_EXPORT PackageInfo : public ApplicationInfo {
        Q_OBJECT
      public:
        explicit PackageInfo(QObject *parent = nullptr)
            : ApplicationInfo(parent) {}
        QString name() const {
            return id();
        }
    };

}

#endif
