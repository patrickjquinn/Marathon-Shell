#include "touchretire.h"

#include <QPointingDevice>
#include <QtGui/private/qpointingdevice_p.h>
#include <qpa/qwindowsysteminterface.h>

void retireTouchDevices(const QList<QPointer<const QPointingDevice>> &devices) {
    // A release already read for one of them lands first.
    QWindowSystemInterface::flushWindowSystemEvents();
    for (const QPointer<const QPointingDevice> &device : devices) {
        if (device && !QPointingDevicePrivate::get(device)->activePoints.isEmpty())
            QWindowSystemInterface::handleTouchCancelEvent<
                QWindowSystemInterface::SynchronousDelivery>(nullptr, device);
    }
}
