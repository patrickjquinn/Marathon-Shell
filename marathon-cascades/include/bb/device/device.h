#ifndef BB_DEVICE_DEVICE_H
#define BB_DEVICE_DEVICE_H

#include <bb/global.h>
#include <QSize>
#include <QSizeF>

namespace bb::device {

    BB_ENUM(DisplayAspectType, Portrait, Landscape, Square);

    class BB_EXPORT DisplayInfo : public QObject {
        Q_OBJECT
        Q_PROPERTY(QSize pixelSize READ pixelSize NOTIFY pixelSizeChanged)
        Q_PROPERTY(QSizeF physicalSize READ physicalSize NOTIFY pixelSizeChanged)
        Q_PROPERTY(QSizeF resolution READ resolution NOTIFY pixelSizeChanged)
        Q_PROPERTY(
            bb::device::DisplayAspectType::Type aspectType READ aspectType NOTIFY pixelSizeChanged)
        Q_PROPERTY(int displayId READ displayId CONSTANT)

      public:
        explicit DisplayInfo(QObject *parent = nullptr);
        explicit DisplayInfo(int displayId, QObject *parent = nullptr);
        static int primaryDisplayId() {
            return 0;
        }
        int displayId() const {
            return 0;
        }
        QSize pixelSize() const;
        // In millimetres.
        QSizeF physicalSize() const;
        // In dots per metre.
        QSizeF                  resolution() const;
        DisplayAspectType::Type aspectType() const;

      Q_SIGNALS:
        void pixelSizeChanged(QSize pixelSize);
    };

    class BB_EXPORT HardwareInfo : public QObject {
        Q_OBJECT
        Q_PROPERTY(QString modelName READ modelName CONSTANT)
        Q_PROPERTY(QString modelNumber READ modelNumber CONSTANT)
        Q_PROPERTY(QString deviceName READ deviceName CONSTANT)
        Q_PROPERTY(bool physicalKeyboardDevice READ isPhysicalKeyboardDevice CONSTANT)

      public:
        explicit HardwareInfo(QObject *parent = nullptr)
            : QObject(parent) {}
        QString modelName() const;
        QString modelNumber() const {
            return modelName();
        }
        QString deviceName() const;
        bool    isPhysicalKeyboardDevice() const;
        // Identifiers of the phone or its owner are not given to apps.
        QString pin() const {
            return {};
        }
        QString imei() const {
            return {};
        }
        QString serialNumber() const {
            return {};
        }
    };

    class BB_EXPORT VibrationController : public QObject {
        Q_OBJECT
      public:
        explicit VibrationController(QObject *parent = nullptr)
            : QObject(parent) {}
        Q_INVOKABLE bool isSupported() const {
            return false;
        }
        Q_INVOKABLE void start(int intensity, int duration);
        Q_INVOKABLE void stop() {}
    };

}

#endif
