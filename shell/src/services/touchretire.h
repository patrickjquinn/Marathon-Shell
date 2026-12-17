#ifndef TOUCHRETIRE_H
#define TOUCHRETIRE_H

#include <QList>
#include <QPointer>

class QPointingDevice;

// Ends the touches of touchscreens about to be deleted, unplugged or gone
// mid-gesture. Qt Quick keeps the device whose touch it turns into mouse
// events and reads it at the next press, and the release queued for a device
// that is gone is dropped: a touch still down is cancelled while it exists.
void retireTouchDevices(const QList<QPointer<const QPointingDevice>> &devices);

#endif
