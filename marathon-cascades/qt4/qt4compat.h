// Names of Qt 4 that BlackBerry 10 apps use and Qt 6 has under another. The
// cascades10 qmake feature includes this before everything else.
#ifndef MARATHON_CASCADES_QT4COMPAT_H
#define MARATHON_CASCADES_QT4COMPAT_H

#define toAscii    toLatin1
#define fromAscii  fromLatin1
#define toTime_t   toSecsSinceEpoch
#define setTime_t  setSecsSinceEpoch
#define fromTime_t fromSecsSinceEpoch

#define qVariantFromValue QVariant::fromValue
#define qVariantValue     qvariant_cast
#define QTM_USE_NAMESPACE

#include <cstdlib>

inline int qrand() {
    return std::rand();
}

inline void qsrand(unsigned seed) {
    std::srand(seed);
}

#endif
