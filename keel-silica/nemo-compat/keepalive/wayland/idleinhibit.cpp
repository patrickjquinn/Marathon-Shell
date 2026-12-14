// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT

#include "idleinhibit.h"

#include <QGuiApplication>
#include <QPlatformSurfaceEvent>
#include <QWindow>
#include <qpa/qplatformnativeinterface.h>

#include <cstring>
#include <wayland-client.h>

#include "idle-inhibit-unstable-v1-client-protocol.h"

namespace {

wl_surface *surfaceOf(QWindow *window)
{
    QPlatformNativeInterface *native = QGuiApplication::platformNativeInterface();
    return window->handle() ? static_cast<wl_surface *>(native->nativeResourceForWindow("surface", window))
                            : nullptr;
}

} // namespace

IdleInhibit::IdleInhibit(QObject *parent)
    : QObject(parent)
{
}

IdleInhibit::~IdleInhibit()
{
    setHeld(false);
    if (m_manager)
        zwp_idle_inhibit_manager_v1_destroy(m_manager);
}

void IdleInhibit::setHeld(bool held)
{
    if (m_held == held)
        return;
    m_held = held;
    if (!held) {
        qApp->removeEventFilter(this);
        const QList<QWindow *> windows = m_inhibitors.keys();
        for (QWindow *window : windows)
            release(window);
        return;
    }
    if (!bindManager())
        return;
    // Every window, including those opened while held.
    qApp->installEventFilter(this);
    const QWindowList windows = QGuiApplication::allWindows();
    for (QWindow *window : windows) {
        if (window->isVisible())
            inhibit(window);
    }
}

bool IdleInhibit::eventFilter(QObject *watched, QEvent *event)
{
    switch (event->type()) {
    case QEvent::Expose:
    case QEvent::Show:
        if (watched->isWindowType())
            inhibit(static_cast<QWindow *>(watched));
        break;
    // Qt's Wayland client destroys a window's wl_surface when it hides it.
    case QEvent::Hide:
        if (watched->isWindowType())
            release(static_cast<QWindow *>(watched));
        break;
    case QEvent::PlatformSurface:
        if (static_cast<QPlatformSurfaceEvent *>(event)->surfaceEventType()
            == QPlatformSurfaceEvent::SurfaceAboutToBeDestroyed && watched->isWindowType())
            release(static_cast<QWindow *>(watched));
        break;
    default:
        break;
    }
    return false;
}

bool IdleInhibit::bindManager()
{
    if (m_bound)
        return m_manager;
    m_bound = true;
    QPlatformNativeInterface *native = QGuiApplication::platformNativeInterface();
    auto *display = native ? static_cast<wl_display *>(native->nativeResourceForIntegration("wl_display")) : nullptr;
    if (!display)
        return false;

    // A queue of our own: Qt's event thread keeps reading the display.
    wl_event_queue *queue = wl_display_create_queue(display);
    auto *wrapper = static_cast<wl_display *>(wl_proxy_create_wrapper(display));
    wl_proxy_set_queue(reinterpret_cast<wl_proxy *>(wrapper), queue);
    wl_registry *registry = wl_display_get_registry(wrapper);
    wl_proxy_wrapper_destroy(wrapper);
    static const wl_registry_listener listener = {
        [](void *data, wl_registry *registry, uint32_t name, const char *interface, uint32_t) {
            auto *self = static_cast<IdleInhibit *>(data);
            if (!self->m_manager && std::strcmp(interface, zwp_idle_inhibit_manager_v1_interface.name) == 0)
                self->m_manager = static_cast<zwp_idle_inhibit_manager_v1 *>(
                    wl_registry_bind(registry, name, &zwp_idle_inhibit_manager_v1_interface, 1));
        },
        [](void *, wl_registry *, uint32_t) {},
    };
    wl_registry_add_listener(registry, &listener, this);
    wl_display_roundtrip_queue(display, queue);
    wl_registry_destroy(registry);
    // Inhibitors have no events; they and the manager need no queue of their own.
    if (m_manager)
        wl_proxy_set_queue(reinterpret_cast<wl_proxy *>(m_manager), nullptr);
    wl_event_queue_destroy(queue);
    return m_manager;
}

void IdleInhibit::inhibit(QWindow *window)
{
    wl_surface *surface = surfaceOf(window);
    if (!surface)
        return;
    const auto it = m_inhibitors.constFind(window);
    if (it != m_inhibitors.cend()) {
        if (it->surface == surface)
            return;
        release(window);
    }
    m_inhibitors.insert(window, { surface, zwp_idle_inhibit_manager_v1_create_inhibitor(m_manager, surface) });
}

void IdleInhibit::release(QWindow *window)
{
    const Inhibitor inhibitor = m_inhibitors.take(window);
    if (inhibitor.inhibitor)
        zwp_idle_inhibitor_v1_destroy(inhibitor.inhibitor);
}
