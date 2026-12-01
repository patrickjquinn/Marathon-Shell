pragma Singleton
import QtQml

QtObject {
    enum State {
        Off,
        Latched,
        Locked
    }

    property int shift: KeyboardModifiers.Off
    property int alt: KeyboardModifiers.Off
}
