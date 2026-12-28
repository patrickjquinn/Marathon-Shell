#ifndef VIRTUALKEYBOARDV1_H
#define VIRTUALKEYBOARDV1_H

#include <QObject>
#include <wayland-server-core.h>

class QWaylandCompositor;
class WaylandCompositor;

// zwp_virtual_keyboard_manager_v1 / zwp_virtual_keyboard_v1 (wlroots'
// virtual-keyboard-unstable-v1). fcitx5's waylandim v2 frontend only
// initialises its input-method-v2 path when the compositor advertises BOTH
// zwp_input_method_manager_v2 and this manager: it creates one virtual
// keyboard per seat on activate and pushes the keys the engine does not
// consume (forwarded keys, key repeat, candidate navigation) through it.
// The keymap request is accepted and ignored; keys arrive as evdev codes and
// go out through the seat's keyboard exactly like hardware keys.
class MarathonVirtualKeyboardManagerV1 : public QObject {
    Q_OBJECT

  public:
    explicit MarathonVirtualKeyboardManagerV1(QWaylandCompositor *compositor);
    ~MarathonVirtualKeyboardManagerV1() override;

    WaylandCompositor *compositor() const;


    static void bindManager(wl_client *client, void *data, uint32_t version, uint32_t id);
    static void createVirtualKeyboard(wl_client *client, wl_resource *manager,
                                      wl_resource *seatResource, uint32_t id);

  private:
    QWaylandCompositor *m_compositor;
    wl_global          *m_global = nullptr;
};

#endif // VIRTUALKEYBOARDV1_H
