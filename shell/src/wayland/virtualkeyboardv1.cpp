#include "virtualkeyboardv1.h"
#include "src/wayland/waylandcompositor.h"

#include <QWaylandCompositor>
#include <QWaylandKeyboard>
#include <QWaylandSeat>

#include <unistd.h>

extern "C" {
#include "virtual-keyboard-v1-server.h"
}

namespace {

    void vkKeymap(wl_client *, wl_resource *, uint32_t /*format*/, int32_t fd, uint32_t /*size*/) {
        // The IME sends its keymap; the compositor resolves keysyms from the
        // seat's own keymap, so this copy is not needed.
        if (fd >= 0)
            close(fd);
    }

    void vkKey(wl_client *, wl_resource *resource, uint32_t /*time*/, uint32_t key,
               uint32_t state) {
        auto *manager = static_cast<MarathonVirtualKeyboardManagerV1 *>(
            wl_resource_get_user_data(resource));
        if (!manager || !manager->compositor())
            return;
        // The protocol's key is the evdev code; Qt's keyboard/keysym path wants
        // the xkb scan code (evdev + 8), the same offset the hardware path uses.
        const uint32_t code = key + 8;
        manager->compositor()->deliverImeVirtualKey(code,
                                                    state == WL_KEYBOARD_KEY_STATE_PRESSED);
    }

    void vkModifiers(wl_client *, wl_resource *, uint32_t /*depressed*/, uint32_t /*latched*/,
                     uint32_t /*locked*/, uint32_t /*group*/) {}

    void vkDestroy(wl_client *, wl_resource *resource) {
        wl_resource_destroy(resource);
    }

} // namespace

static const struct zwp_virtual_keyboard_v1_interface s_vkImpl = {
    /* keymap */ vkKeymap,
    /* key */ vkKey,
    /* modifiers */ vkModifiers,
    /* destroy */ vkDestroy,
};

static const struct zwp_virtual_keyboard_manager_v1_interface s_vkManagerImpl = {
    /* create_virtual_keyboard */
    [](wl_client *client, wl_resource *resource, wl_resource *seatResource, uint32_t id) {
        MarathonVirtualKeyboardManagerV1::createVirtualKeyboard(client, resource, seatResource,
                                                                 id);
    },
};

WaylandCompositor *MarathonVirtualKeyboardManagerV1::compositor() const {
    return static_cast<WaylandCompositor *>(m_compositor);
}

MarathonVirtualKeyboardManagerV1::MarathonVirtualKeyboardManagerV1(QWaylandCompositor *compositor)
    : QObject(compositor)
    , m_compositor(compositor) {
    m_global = wl_global_create(compositor->display(), &zwp_virtual_keyboard_manager_v1_interface,
                                1, this, &MarathonVirtualKeyboardManagerV1::bindManager);
}

MarathonVirtualKeyboardManagerV1::~MarathonVirtualKeyboardManagerV1() {
    if (m_global)
        wl_global_destroy(m_global);
}

void MarathonVirtualKeyboardManagerV1::bindManager(wl_client *client, void *data, uint32_t version,
                                                   uint32_t id) {
    wl_resource *resource =
        wl_resource_create(client, &zwp_virtual_keyboard_manager_v1_interface,
                           qMin<uint32_t>(version, 1u), id);
    if (!resource) {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, &s_vkManagerImpl, data, nullptr);
}

void MarathonVirtualKeyboardManagerV1::createVirtualKeyboard(wl_client *client,
                                                              wl_resource *manager,
                                                              wl_resource *seatResource,
                                                              uint32_t     id) {
    QWaylandSeat *seat = QWaylandSeat::fromSeatResource(seatResource);
    if (!seat) {
        wl_resource_post_error(manager, WL_DISPLAY_ERROR_INVALID_OBJECT, "invalid seat");
        return;
    }
    wl_resource *resource = wl_resource_create(client, &zwp_virtual_keyboard_v1_interface,
                                               wl_resource_get_version(manager), id);
    if (!resource) {
        wl_client_post_no_memory(client);
        return;
    }
    // The vk handlers need the manager (for the compositor), not the seat.
    wl_resource_set_implementation(resource, &s_vkImpl, wl_resource_get_user_data(manager),
                                   nullptr);
}
