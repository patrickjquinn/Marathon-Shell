# Trackpad steps: one input stream, the app decides

2026-12-10. Replaces the first list-selection design, in which an app told
the shell over D-Bus that it showed a list (`Navigation1.SetTrackpadList`)
and the shell switched what it sent that app.

## Problem

A swipe on the Q25's optical trackpad is two things at once: a distance
(content should follow it smoothly) and a number of deliberate steps (a
selection should move a row, a cell or a control at a time). Which one an
app wants depends on what is on its screen, which only the app knows.

The first design kept that decision in the shell. Every focus change was a
round trip between processes, it failed silently (Mail's inbox never
reported its list and nothing said so), and input routing depended on the
shell's screen logic through QML bindings.

## What was ruled out

Steps inside wl_pointer scrolling (`axis_value120`). Read in qtbase 6.12.1
`src/plugins/platforms/wayland/qwaylandinputdevice.cpp`: a frame without
`axis_value120` gets `angleDelta = -12 × delta`, so a step cannot be told
from movement, and apps that know nothing of steps (WebKit, Android,
terminals) scroll on `angleDelta` and would jump.

A new Wayland protocol for steps would work, but Marathon already has the
channel: the shell's task manager calls the runner of the app in front for
system Back, Forward and scroll-to-top (`org.marathonos.AppRunner.Lifecycle1`),
and the compositor's `sendKeyTo` for native and Android windows. Steps and
the BlackBerry key follow those (docs/WAYLAND_PROTOCOLS.md: only implement
what we need).

## Design

- **Every app** gets the trackpad as before: its scrolling (wl_pointer axis
  events; Qt's compositor offers wl_seat version 4, so they carry no source
  or phases and arrive as a mouse wheel's would) and the press as Return.
- **The shell** reads each swipe twice (two `TrackpadGesture`s on the same
  reports): the distance, and the steps. It keeps no state about apps.
  - The shell's own screen in front (home grid, Frames: `navigation`): the
    steps are `step()` for its QML and nothing scrolls.
  - An Android window, with Settings > Trackpad > "Arrow keys in Android
    apps" on (it is off by default, as on other keyboard phones, since
    apps not built for D-pad focus can't be scrolled then): the steps are
    arrow keys and nothing scrolls.
  - Otherwise `appStep()`: `Tasks.handleTrackpadStep` calls the runner of
    the Marathon app in front (`Lifecycle1.Step`); other apps get nothing
    but the scrolling.
- **The app's runner decides**, in its own process. Silica keeps the record
  of views that take a selection on the active page (`TrackpadLists.js`:
  a list or grid whose rows take focus, a page of controls that opts in)
  and sets the runner's `MarathonTrackpad.selecting`. While it is set, a
  step becomes an arrow key in the app's window and, on a device whose
  keyboard has a trackpad (the shell sets `MARATHON_TRACKPAD` for the
  runner), wheel events are dropped; while not, steps are dropped and the
  scrolling moves the content (tools/marathon-app-runner/trackpadsteps.h).
- **Edges and haptics.** The runner answers each step: 1 moved the
  selection, 0 nothing selects, -1 nothing took it. A step that moved
  ticks (`HapticManager.light()`, the keyboard's tick), as every step of
  the shell's own selection does. A left step nothing took leaves the app
  for Frames, as the home grid's first column does; from Frames left goes
  to the Hub, whose rows take up and down, and right comes back. Keel
  apps, Pacific and Android windows with "Arrow keys in Android apps" off
  have no selection: the trackpad scrolls them, and a left swipe leaves
  them for Frames.
- **The BlackBerry key**, pressed and let go, is `systemMenuTriggered`; the
  shell asks `Tasks.handleSystemMenu`, which calls the runner's
  `Lifecycle1.Menu` (the page's pulley opens; it answers false when the
  page has no menu) or sends Menu to a native, Keel or Android window,
  watched for a change as Back is. With no menu, no app in front, or
  when held, home.

## Tests

- `tests/shell/test_runnertrackpad.cpp`: wheel events as the Q25's app
  receives them, through a window: content scrolls with no selection, does
  not while selecting; steps and Menu reach the focused item as keys, and
  a Menu nothing takes reports it.
- `marathon-silica/tests/tst_trackpadlists.qml`: which views take steps,
  the first step showing the selection, rows, grids, header controls,
  dialogs and pages of controls.
- Device: Settings, Mail, Messages, Gallery, the home grid, Frames, an
  Android app, Pacific (must keep smooth scrolling), the BlackBerry key in
  each.
