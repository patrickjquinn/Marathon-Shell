# Marathon Shell Component Test Suite

cmake_minimum_required(VERSION 3.21)
enable_testing()

find_package(Qt6 REQUIRED COMPONENTS Test Core Gui Qml Sql)

find_program(DBUS_RUN_SESSION dbus-run-session)

# Which keys the compositor keeps for system navigation
add_executable(test_shell_keyrouting test_keyrouting.cpp)
target_link_libraries(test_shell_keyrouting Qt6::Test Qt6::Core)
target_include_directories(test_shell_keyrouting PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_KeyRouting COMMAND test_shell_keyrouting)

# Settings > Keyboard > Key remapping: which keys may be mapped, and to what
add_executable(test_shell_keyremap test_keyremap.cpp)
target_link_libraries(test_shell_keyremap Qt6::Test Qt6::Core)
target_include_directories(test_shell_keyremap PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_KeyRemap COMMAND test_shell_keyremap)

# System back for native apps: the key per toolkit, and what counts as handled
add_executable(test_shell_nativeback test_nativeback.cpp)
target_link_libraries(test_shell_nativeback Qt6::Test Qt6::Core Qt6::Gui)
target_include_directories(test_shell_nativeback PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_NativeBack COMMAND test_shell_nativeback)

# Native toolkit compatibility stays limited to clients known to ignore wl_touch.
add_executable(test_shell_nativeinput test_nativeinput.cpp)
target_link_libraries(test_shell_nativeinput Qt6::Test Qt6::Core)
target_include_directories(test_shell_nativeinput PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_NativeInput COMMAND test_shell_nativeinput)

# xdg-positioner flip/slide/resize policy at phone viewport edges.
add_executable(test_shell_popupplacement test_popupplacement.cpp)
target_link_libraries(test_shell_popupplacement Qt6::Test Qt6::Core)
target_include_directories(test_shell_popupplacement PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_PopupPlacement COMMAND test_shell_popupplacement)

# Keel cover windows (keel/shell/PROTOCOL.md section 3)
add_executable(test_shell_keelcover test_keelcover.cpp)
target_link_libraries(test_shell_keelcover Qt6::Test Qt6::Core)
target_include_directories(test_shell_keelcover PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_KeelCover COMMAND test_shell_keelcover)

# A runner's arguments reach it literally; only a desktop Exec line meets a shell
add_executable(test_shell_processcommand test_processcommand.cpp)
target_link_libraries(test_shell_processcommand Qt6::Test Qt6::Core)
target_include_directories(test_shell_processcommand PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/wayland)
add_test(NAME Shell_ProcessCommand COMMAND test_shell_processcommand)

find_package(Qt6 REQUIRED COMPONENTS Gui DBus)

add_executable(test_shell_processtree test_processtree.cpp)
target_link_libraries(test_shell_processtree Qt6::Test Qt6::Core)
target_include_directories(test_shell_processtree PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/services)
add_test(NAME Shell_ProcessTree COMMAND test_shell_processtree)

find_package(PkgConfig REQUIRED)
pkg_check_modules(LIBDRM REQUIRED libdrm)



# Gesture engine: velocity window, commit decisions, settle spring
add_executable(test_shell_gesturetracker
    test_gesturetracker.cpp
    ../../shell/src/services/gesturetracker.cpp
)
target_link_libraries(test_shell_gesturetracker Qt6::Test Qt6::Core Qt6::Qml)
target_include_directories(test_shell_gesturetracker PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/services)
add_test(NAME Shell_GestureTracker COMMAND test_shell_gesturetracker)

# WindowTextureItem: rounded, cropped texture geometry and the corner shader
find_package(Qt6 REQUIRED COMPONENTS Quick)
add_executable(test_shell_windowtextureitem
    test_windowtextureitem.cpp
    ../../shell/src/components/windowtextureitem.cpp
)
qt_add_resources(test_shell_windowtextureitem "test_shell_shaders"
    PREFIX "/marathon/shaders"
    BASE "${CMAKE_SOURCE_DIR}/shell/shaders"
    FILES
        ${CMAKE_SOURCE_DIR}/shell/shaders/windowcorner.vert.qsb
        ${CMAKE_SOURCE_DIR}/shell/shaders/windowcorner.frag.qsb
)
target_link_libraries(test_shell_windowtextureitem Qt6::Test Qt6::Quick)
add_test(NAME Shell_WindowTextureItem COMMAND test_shell_windowtextureitem)
set_tests_properties(Shell_WindowTextureItem PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

# WindowTextureItem under QtWayland's commit pattern: texture deleted, then
# textureChanged, inside the source's updatePaintNode. Null RHI: the batch
# renderer without a GPU.
add_executable(test_shell_windowtexturestress
    test_windowtexturestress.cpp
    ../../shell/src/components/windowtextureitem.cpp
)
qt_add_resources(test_shell_windowtexturestress "test_shell_stress_shaders"
    PREFIX "/marathon/shaders"
    BASE "${CMAKE_SOURCE_DIR}/shell/shaders"
    FILES
        ${CMAKE_SOURCE_DIR}/shell/shaders/windowcorner.vert.qsb
        ${CMAKE_SOURCE_DIR}/shell/shaders/windowcorner.frag.qsb
)
target_link_libraries(test_shell_windowtexturestress Qt6::Test Qt6::Quick)
add_test(NAME Shell_WindowTextureStress COMMAND test_shell_windowtexturestress)
set_tests_properties(Shell_WindowTextureStress PROPERTIES ENVIRONMENT
    "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=rhi;QSG_RHI_BACKEND=null;QSG_RENDER_LOOP=basic")

# Touch moves resampled to one a frame
add_executable(test_shell_touchresampler test_touchresampler.cpp
    ../../shell/src/services/touchresampler.cpp)
set_target_properties(test_shell_touchresampler PROPERTIES AUTOMOC ON)
target_link_libraries(test_shell_touchresampler Qt6::Test Qt6::Gui Qt6::GuiPrivate Qt6::Quick Qt6::Qml)
target_include_directories(test_shell_touchresampler PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Shell_TouchResampler COMMAND test_shell_touchresampler)

# One touch reader per device node across repeated udev adds
add_executable(test_shell_touchdevices test_touchdevices.cpp
    ../../shell/src/services/touchdevices.cpp)
set_target_properties(test_shell_touchdevices PROPERTIES AUTOMOC ON)
target_link_libraries(test_shell_touchdevices Qt6::Test Qt6::Core)
target_include_directories(test_shell_touchdevices PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Shell_TouchDevices COMMAND test_shell_touchdevices)

# A touchscreen gone mid-touch: its touches end before Qt deletes it
add_executable(test_shell_touchretire test_touchretire.cpp
    ../../shell/src/services/touchretire.cpp)
set_target_properties(test_shell_touchretire PROPERTIES AUTOMOC ON)
target_link_libraries(test_shell_touchretire Qt6::Test Qt6::Gui Qt6::GuiPrivate Qt6::Quick Qt6::Qml)
target_include_directories(test_shell_touchretire PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Shell_TouchRetire COMMAND test_shell_touchretire)
set_tests_properties(Shell_TouchRetire PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

# Catalogs: loading, switching, and the locale and environment that follow
add_executable(test_shell_translations test_translations.cpp
    ../../shell/src/services/translations.cpp)
qt_add_lrelease(TS_FILES data/i18n/test_de.ts QM_FILES_OUTPUT_VARIABLE _test_qm
    LRELEASE_TARGET test_shell_translations_lrelease NO_GLOBAL_TARGET)
qt_add_resources(test_shell_translations "test_i18n" PREFIX "/i18n"
    BASE ${CMAKE_CURRENT_BINARY_DIR} FILES ${_test_qm})
target_link_libraries(test_shell_translations Qt6::Test Qt6::Core)
target_include_directories(test_shell_translations PRIVATE ${CMAKE_SOURCE_DIR}/shell/src/services)
add_test(NAME Shell_Translations COMMAND test_shell_translations)

# The touch CPU boost's resting floor

# A swap stuck on a page flip that never completes: re-commit, then give up
add_executable(test_shell_framewatchdog test_framewatchdog.cpp
    ../../shell/src/wayland/framewatchdog.cpp)
target_link_libraries(test_shell_framewatchdog Qt6::Test Qt6::Core)
add_test(NAME Shell_FrameWatchdog COMMAND test_shell_framewatchdog)

# NativeClientScale: the scale native apps get, and a client being told it
find_package(Qt6 COMPONENTS WaylandCompositor)
find_package(PkgConfig REQUIRED)
pkg_check_modules(WAYLAND_CLIENT wayland-client)
find_program(WAYLAND_SCANNER wayland-scanner)
if(TARGET Qt6::WaylandCompositor AND WAYLAND_CLIENT_FOUND AND WAYLAND_SCANNER)
    set(_fractional_xml ${CMAKE_SOURCE_DIR}/shell/protocols/fractional-scale-v1.xml)
    set(_fractional_gen ${CMAKE_CURRENT_BINARY_DIR}/fractional-scale)
    file(MAKE_DIRECTORY ${_fractional_gen})
    add_custom_command(
        OUTPUT ${_fractional_gen}/fractional-scale-v1-server.h
               ${_fractional_gen}/fractional-scale-v1-client.h
               ${_fractional_gen}/fractional-scale-v1.c
        COMMAND ${WAYLAND_SCANNER} server-header ${_fractional_xml} ${_fractional_gen}/fractional-scale-v1-server.h
        COMMAND ${WAYLAND_SCANNER} client-header ${_fractional_xml} ${_fractional_gen}/fractional-scale-v1-client.h
        COMMAND ${WAYLAND_SCANNER} private-code ${_fractional_xml} ${_fractional_gen}/fractional-scale-v1.c
        DEPENDS ${_fractional_xml})
    add_executable(test_shell_nativeclientscale
        test_nativeclientscale.cpp
        ../../shell/src/wayland/nativeclientscale.cpp
        ${_fractional_gen}/fractional-scale-v1-server.h
        ${_fractional_gen}/fractional-scale-v1-client.h
        ${_fractional_gen}/fractional-scale-v1.c
    )
    target_link_libraries(test_shell_nativeclientscale
        Qt6::Test Qt6::Gui Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_nativeclientscale PRIVATE
        ${CMAKE_SOURCE_DIR}/shell/src/wayland ${_fractional_gen} ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_NativeClientScale COMMAND test_shell_nativeclientscale)
    set_tests_properties(Shell_NativeClientScale PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

    # security-context-v1: sandboxed clients are tagged and miss privileged globals
    set(_security_xml ${CMAKE_SOURCE_DIR}/shell/protocols/security-context-v1.xml)
    set(_security_gen ${CMAKE_CURRENT_BINARY_DIR}/security-context)
    file(MAKE_DIRECTORY ${_security_gen})
    add_custom_command(
        OUTPUT ${_security_gen}/security-context-v1-server.h
               ${_security_gen}/security-context-v1-client.h
               ${_security_gen}/security-context-v1.c
        COMMAND ${WAYLAND_SCANNER} server-header ${_security_xml} ${_security_gen}/security-context-v1-server.h
        COMMAND ${WAYLAND_SCANNER} client-header ${_security_xml} ${_security_gen}/security-context-v1-client.h
        COMMAND ${WAYLAND_SCANNER} private-code ${_security_xml} ${_security_gen}/security-context-v1.c
        DEPENDS ${_security_xml})
    add_executable(test_shell_securitycontext
        test_securitycontext.cpp
        ../../shell/src/wayland/securitycontextv1.cpp
        ${_security_gen}/security-context-v1-server.h
        ${_security_gen}/security-context-v1-client.h
        ${_security_gen}/security-context-v1.c
    )
    target_link_libraries(test_shell_securitycontext
        Qt6::Test Qt6::Gui Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_securitycontext PRIVATE
        ${CMAKE_SOURCE_DIR}/shell/src/wayland ${_security_gen} ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_SecurityContext COMMAND test_shell_securitycontext)
    set_tests_properties(Shell_SecurityContext PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

    # A toplevel is sent a configure only when its size or states change
    pkg_get_variable(_protocols_dir wayland-protocols pkgdatadir)
    set(_xdg_shell_xml ${_protocols_dir}/stable/xdg-shell/xdg-shell.xml)
    find_package(Qt6 COMPONENTS WaylandCompositorPrivate QUIET)
    if(EXISTS ${_xdg_shell_xml} AND TARGET Qt6::WaylandCompositorPrivate)
        set(_xdg_shell_gen ${CMAKE_CURRENT_BINARY_DIR}/xdg-shell)
        file(MAKE_DIRECTORY ${_xdg_shell_gen})
        add_custom_command(
            OUTPUT ${_xdg_shell_gen}/xdg-shell-client.h ${_xdg_shell_gen}/xdg-shell.c
            COMMAND ${WAYLAND_SCANNER} client-header ${_xdg_shell_xml} ${_xdg_shell_gen}/xdg-shell-client.h
            COMMAND ${WAYLAND_SCANNER} private-code ${_xdg_shell_xml} ${_xdg_shell_gen}/xdg-shell.c
            DEPENDS ${_xdg_shell_xml})
        add_executable(test_shell_toplevelconfigure
            test_toplevelconfigure.cpp
            ../../shell/src/wayland/toplevelconfigure.cpp
            ${_xdg_shell_gen}/xdg-shell-client.h
            ${_xdg_shell_gen}/xdg-shell.c
        )
        target_compile_definitions(test_shell_toplevelconfigure PRIVATE HAVE_WAYLAND_PRIVATE)
        target_link_libraries(test_shell_toplevelconfigure
            Qt6::Test Qt6::Gui Qt6::WaylandCompositor Qt6::WaylandCompositorPrivate
            ${WAYLAND_CLIENT_LIBRARIES})
        target_include_directories(test_shell_toplevelconfigure PRIVATE
            ${CMAKE_SOURCE_DIR}/shell/src/wayland ${_xdg_shell_gen} ${WAYLAND_CLIENT_INCLUDE_DIRS})
        add_test(NAME Shell_ToplevelConfigure COMMAND test_shell_toplevelconfigure)
        set_tests_properties(Shell_ToplevelConfigure PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endif()

    # Server and client headers plus marshalling code for a protocol XML,
    # appended to the list named by OUT.
    function(marathon_test_protocol XML STEM OUT)
        set(_gen ${CMAKE_CURRENT_BINARY_DIR}/protocols)
        file(MAKE_DIRECTORY ${_gen})
        add_custom_command(
            OUTPUT ${_gen}/${STEM}-server.h ${_gen}/${STEM}-client.h ${_gen}/${STEM}.c
            COMMAND ${WAYLAND_SCANNER} server-header ${XML} ${_gen}/${STEM}-server.h
            COMMAND ${WAYLAND_SCANNER} client-header ${XML} ${_gen}/${STEM}-client.h
            COMMAND ${WAYLAND_SCANNER} private-code ${XML} ${_gen}/${STEM}.c
            DEPENDS ${XML})
        set(${OUT} ${${OUT}} ${_gen}/${STEM}-server.h ${_gen}/${STEM}-client.h ${_gen}/${STEM}.c
            PARENT_SCOPE)
    endfunction()

    # xdg-activation-v1: launch tokens, and the focus rule for client tokens
    set(_activation_protocol)
    marathon_test_protocol(${CMAKE_SOURCE_DIR}/shell/protocols/xdg-activation-v1.xml
        xdg-activation-v1 _activation_protocol)
    add_executable(test_shell_xdgactivation
        test_xdgactivation.cpp
        ../../shell/src/wayland/xdgactivationv1.cpp
        ${_activation_protocol}
    )
    target_link_libraries(test_shell_xdgactivation
        Qt6::Test Qt6::Gui Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_xdgactivation PRIVATE
        ${CMAKE_SOURCE_DIR}/shell/src/wayland ${CMAKE_CURRENT_BINARY_DIR}/protocols
        ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_XdgActivation COMMAND test_shell_xdgactivation)
    set_tests_properties(Shell_XdgActivation PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

    add_executable(test_shell_foreignfocus test_foreignfocus.cpp)
    target_link_libraries(test_shell_foreignfocus
        Qt6::Test Qt6::Gui Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_foreignfocus PRIVATE
        ${CMAKE_SOURCE_DIR}/shell/src/wayland ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_ForeignFocus COMMAND test_shell_foreignfocus)
    set_tests_properties(Shell_ForeignFocus PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

    # marathon-surface-v1: bind policy, window flags, insets, back events
    set(_marathon_surface_protocol)
    marathon_test_protocol(${CMAKE_SOURCE_DIR}/shell/protocols/marathon-surface-v1.xml
        marathon-surface-v1 _marathon_surface_protocol)
    marathon_test_protocol(${CMAKE_SOURCE_DIR}/shell/protocols/xdg-shell.xml
        xdg-shell _marathon_surface_protocol)
    add_executable(test_shell_marathonsurface
        test_marathonsurface.cpp
        ../../shell/src/wayland/marathonsurfacev1.cpp
        ../../shell/src/wayland/securitycontextv1.cpp
        ${_marathon_surface_protocol}
        ${_security_gen}/security-context-v1-server.h
        ${_security_gen}/security-context-v1.c
    )
    target_link_libraries(test_shell_marathonsurface
        Qt6::Test Qt6::Gui Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_marathonsurface PRIVATE
        ${CMAKE_SOURCE_DIR}/shell/src/wayland ${CMAKE_CURRENT_BINARY_DIR}/protocols
        ${_security_gen} ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_MarathonSurface COMMAND test_shell_marathonsurface)
    set_tests_properties(Shell_MarathonSurface PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()

# The keyboard's replacements reach a text-input-v3 client as byte deletions
pkg_get_variable(WAYLAND_PROTOCOLS_DIR wayland-protocols pkgdatadir)
set(_text_input_xml ${WAYLAND_PROTOCOLS_DIR}/unstable/text-input/text-input-unstable-v3.xml)
if(TARGET Qt6::WaylandCompositor AND WAYLAND_CLIENT_FOUND AND WAYLAND_SCANNER AND EXISTS ${_text_input_xml})
    set(_text_input_gen ${CMAKE_CURRENT_BINARY_DIR}/text-input)
    file(MAKE_DIRECTORY ${_text_input_gen})
    add_custom_command(
        OUTPUT ${_text_input_gen}/text-input-unstable-v3-client.h
               ${_text_input_gen}/text-input-unstable-v3.c
        COMMAND ${WAYLAND_SCANNER} client-header ${_text_input_xml} ${_text_input_gen}/text-input-unstable-v3-client.h
        COMMAND ${WAYLAND_SCANNER} private-code ${_text_input_xml} ${_text_input_gen}/text-input-unstable-v3.c
        DEPENDS ${_text_input_xml})
    set_source_files_properties(../../shell/src/managers/marathoninputcontext.cpp PROPERTIES
        COMPILE_DEFINITIONS QT_STATICPLUGIN)
    add_executable(test_shell_textinputreplace
        test_textinputreplace.cpp
        ../../shell/src/services/inputcontext.cpp
        ../../shell/src/managers/marathoninputcontext.cpp
        ${_text_input_gen}/text-input-unstable-v3-client.h
        ${_text_input_gen}/text-input-unstable-v3.c
    )
    target_link_libraries(test_shell_textinputreplace
        Qt6::Test Qt6::Quick Qt6::GuiPrivate Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_textinputreplace PRIVATE
        ${CMAKE_SOURCE_DIR}/shell/src ${_text_input_gen} ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_TextInputReplace COMMAND test_shell_textinputreplace)
    set_tests_properties(Shell_TextInputReplace PROPERTIES ENVIRONMENT
        "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
endif()

# A Qt app's text input goes off when focus leaves its field, so the
# trackpad scrolls it instead of moving a caret
if(TARGET Qt6::WaylandCompositor)
    add_executable(test_shell_textinputfocus test_textinputfocus.cpp)
    target_link_libraries(test_shell_textinputfocus
        Qt6::Test Qt6::Quick Qt6::Qml Qt6::WaylandCompositor)
    target_include_directories(test_shell_textinputfocus PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
    add_test(NAME Shell_TextInputFocus COMMAND test_shell_textinputfocus)
    set_tests_properties(Shell_TextInputFocus PROPERTIES ENVIRONMENT
        "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
endif()

# The input method sees an app's surface where it is, not where it took focus
add_executable(test_shell_inputitemgeometry test_inputitemgeometry.cpp)
target_link_libraries(test_shell_inputitemgeometry Qt6::Test Qt6::Quick)
target_include_directories(test_shell_inputitemgeometry PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Shell_InputItemGeometry COMMAND test_shell_inputitemgeometry)
set_tests_properties(Shell_InputItemGeometry PROPERTIES ENVIRONMENT
    "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")

# A trackpad swipe read whole: its axis, the thumb's lift, the flick after
add_executable(test_shell_trackpadgesture
    test_trackpadgesture.cpp
    ../../shell/src/services/trackpadgesture.cpp
)
target_link_libraries(test_shell_trackpadgesture Qt6::Test)
target_include_directories(test_shell_trackpadgesture PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Shell_TrackpadGesture COMMAND test_shell_trackpadgesture)

# The trackpad inside an app: steps as arrow keys, scrolling dropped while selecting
find_package(Qt6 COMPONENTS Quick GuiPrivate)
if(TARGET Qt6::Quick)
    add_executable(test_shell_runnertrackpad test_runnertrackpad.cpp)
    target_link_libraries(test_shell_runnertrackpad Qt6::Test Qt6::Quick Qt6::GuiPrivate)
    target_include_directories(test_shell_runnertrackpad PRIVATE
        ${CMAKE_SOURCE_DIR}/tools/marathon-app-runner)
    add_test(NAME Shell_RunnerTrackpad COMMAND test_shell_runnertrackpad)
    set_tests_properties(Shell_RunnerTrackpad PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()

# Focus alone never shows the keyboard over an Android app's editor
add_executable(test_shell_focuskeyboard
    test_focuskeyboard.cpp
    ../../shell/src/managers/marathoninputmethodengine.cpp
)
target_link_libraries(test_shell_focuskeyboard Qt6::Test Qt6::Quick)
target_include_directories(test_shell_focuskeyboard PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Shell_FocusKeyboard COMMAND test_shell_focuskeyboard)
set_tests_properties(Shell_FocusKeyboard PROPERTIES ENVIRONMENT
    "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software;MARATHON_FORCE_VKB=1")

# Copy and paste between apps, Android and the shell through the compositor
if(TARGET Qt6::WaylandCompositorPrivate AND WAYLAND_CLIENT_FOUND)
    add_executable(test_shell_sharedclipboard
        test_sharedclipboard.cpp
        ../../shell/src/wayland/sharedclipboard.cpp
    )
    target_link_libraries(test_shell_sharedclipboard
        Qt6::Test Qt6::Quick Qt6::Qml Qt6::WaylandCompositor Qt6::WaylandCompositorPrivate
        ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_sharedclipboard PRIVATE ${CMAKE_SOURCE_DIR}/shell
        ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_SharedClipboard COMMAND test_shell_sharedclipboard)
    set_tests_properties(Shell_SharedClipboard PROPERTIES ENVIRONMENT
        "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
endif()

# wl_touch times: a touch event's own, on CLOCK_MONOTONIC
if(TARGET Qt6::WaylandCompositorPrivate AND WAYLAND_CLIENT_FOUND)
    find_package(Qt6 COMPONENTS GuiPrivate QUIET)
    add_executable(test_shell_eventtimetouch test_eventtimetouch.cpp)
    target_link_libraries(test_shell_eventtimetouch
        Qt6::Test Qt6::Gui Qt6::GuiPrivate Qt6::WaylandCompositor Qt6::WaylandCompositorPrivate
        ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_eventtimetouch PRIVATE ${CMAKE_SOURCE_DIR}/shell
        ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_EventTimeTouch COMMAND test_shell_eventtimetouch)
    set_tests_properties(Shell_EventTimeTouch PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()

# The Q25's Sym key is Ctrl for copy, paste, cut, select all and undo
if(TARGET Qt6::WaylandCompositorPrivate)
    find_package(Qt6 COMPONENTS GuiPrivate QUIET)
    add_executable(test_shell_symcontrol
        test_symcontrol.cpp
        ../../shell/src/wayland/symcontrol.cpp
        ../../shell/src/wayland/keyboardmodifiers.cpp
        ../../shell/src/wayland/sharedclipboard.cpp
    )
    target_link_libraries(test_shell_symcontrol
        Qt6::Test Qt6::Quick Qt6::Qml Qt6::GuiPrivate
        Qt6::WaylandCompositor Qt6::WaylandCompositorPrivate)
    target_include_directories(test_shell_symcontrol PRIVATE ${CMAKE_SOURCE_DIR}/shell)
    target_compile_definitions(test_shell_symcontrol PRIVATE
        Q25_XKB_SYMBOLS="${CMAKE_SOURCE_DIR}/packaging/packages/device-zinwa-q25-marathon/q25.xkb-symbols")
    add_test(NAME Shell_SymControl COMMAND test_shell_symcontrol)
    set_tests_properties(Shell_SymControl PROPERTIES ENVIRONMENT
        "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
endif()

# An idle inhibitor holds the screen on only while its surface is shown
set(_idle_inhibit_xml ${WAYLAND_PROTOCOLS_DIR}/unstable/idle-inhibit/idle-inhibit-unstable-v1.xml)
if(TARGET Qt6::WaylandCompositor AND WAYLAND_CLIENT_FOUND AND WAYLAND_SCANNER AND EXISTS ${_idle_inhibit_xml})
    set(_idle_inhibit_gen ${CMAKE_CURRENT_BINARY_DIR}/idle-inhibit)
    file(MAKE_DIRECTORY ${_idle_inhibit_gen})
    add_custom_command(
        OUTPUT ${_idle_inhibit_gen}/idle-inhibit-unstable-v1-client.h
               ${_idle_inhibit_gen}/idle-inhibit-unstable-v1.c
        COMMAND ${WAYLAND_SCANNER} client-header ${_idle_inhibit_xml} ${_idle_inhibit_gen}/idle-inhibit-unstable-v1-client.h
        COMMAND ${WAYLAND_SCANNER} private-code ${_idle_inhibit_xml} ${_idle_inhibit_gen}/idle-inhibit-unstable-v1.c
        DEPENDS ${_idle_inhibit_xml})
    add_executable(test_shell_idleinhibit
        test_idleinhibit.cpp
        ../../shell/src/components/windowtextureitem.cpp
        ${_idle_inhibit_gen}/idle-inhibit-unstable-v1-client.h
        ${_idle_inhibit_gen}/idle-inhibit-unstable-v1.c
    )
    qt_add_resources(test_shell_idleinhibit "test_shell_idleinhibit_shaders"
        PREFIX "/marathon/shaders"
        BASE "${CMAKE_SOURCE_DIR}/shell/shaders"
        FILES
            ${CMAKE_SOURCE_DIR}/shell/shaders/windowcorner.vert.qsb
            ${CMAKE_SOURCE_DIR}/shell/shaders/windowcorner.frag.qsb
    )
    target_link_libraries(test_shell_idleinhibit
        Qt6::Test Qt6::Quick Qt6::WaylandCompositor ${WAYLAND_CLIENT_LIBRARIES})
    target_include_directories(test_shell_idleinhibit PRIVATE
        ${CMAKE_SOURCE_DIR}/shell ${_idle_inhibit_gen} ${WAYLAND_CLIENT_INCLUDE_DIRS})
    add_test(NAME Shell_IdleInhibit COMMAND test_shell_idleinhibit)
    set_tests_properties(Shell_IdleInhibit PROPERTIES ENVIRONMENT
        "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
endif()

# The shell's Rust half (crates/marathon-shell-native) backs classes most
# of these tests compile; every shell test links it.
get_property(_shell_tests DIRECTORY PROPERTY BUILDSYSTEM_TARGETS)
foreach(_t IN LISTS _shell_tests)
    get_target_property(_type ${_t} TYPE)
    if(_t MATCHES "^test_shell_" AND _type STREQUAL "EXECUTABLE")
        target_link_libraries(${_t} marathon_shell_native)
    endif()
endforeach()
