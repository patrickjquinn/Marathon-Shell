// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// DisplayBlanking's hold on the screen where the compositor serves
// zwp_idle_inhibit_manager_v1 (Marathon has no MCE): an inhibitor on each
// shown window of the app. The compositor honours one only while its surface
// is visible, so an app in the background or behind the lock screen does not
// keep the screen on.

#ifndef KEEL_IDLEINHIBIT_H
#define KEEL_IDLEINHIBIT_H

#include <QHash>
#include <QObject>

class QWindow;
struct wl_surface;
struct zwp_idle_inhibit_manager_v1;
struct zwp_idle_inhibitor_v1;

class IdleInhibit : public QObject
{
    Q_OBJECT

public:
    explicit IdleInhibit(QObject *parent = nullptr);
    ~IdleInhibit() override;

    void setHeld(bool held);

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    struct Inhibitor {
        wl_surface *surface = nullptr;
        zwp_idle_inhibitor_v1 *inhibitor = nullptr;
    };

    bool bindManager();
    void inhibit(QWindow *window);
    void release(QWindow *window);

    bool m_held = false;
    bool m_bound = false;
    zwp_idle_inhibit_manager_v1 *m_manager = nullptr;
    QHash<QWindow *, Inhibitor> m_inhibitors;
};

#endif // KEEL_IDLEINHIBIT_H
