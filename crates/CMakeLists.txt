# Marathon's Rust crates, built with cargo the way keel/silica/CMakeLists.txt
# builds keel_silica_native (docs/design/2026-10-13-rust-platform-migration.md).
find_program(MARATHON_CARGO cargo REQUIRED)
find_package(Threads REQUIRED)
option(MARATHON_CARGO_OFFLINE "Pass --offline to cargo (pre-fetched crates)" OFF)
if(DEFINED ENV{CARGO_TARGET_DIR})
    set(_cargo_default_target "$ENV{CARGO_TARGET_DIR}")
else()
    set(_cargo_default_target "${CMAKE_CURRENT_BINARY_DIR}/cargo")
endif()
set(MARATHON_CARGO_TARGET_DIR "${_cargo_default_target}" CACHE PATH "Cargo target directory for crates/")

# MARATHON_CARGO_PROFILE=dev-fast for the device loop (crates/Cargo.toml).
set(MARATHON_CARGO_PROFILE "" CACHE STRING "Cargo profile; empty follows CMAKE_BUILD_TYPE")
if(MARATHON_CARGO_PROFILE)
    set(_cargo_profile_flag --profile ${MARATHON_CARGO_PROFILE})
    set(_cargo_profile_dir ${MARATHON_CARGO_PROFILE})
elseif(CMAKE_BUILD_TYPE MATCHES "^(Release|RelWithDebInfo|MinSizeRel)$")
    set(_cargo_profile_flag --release)
    set(_cargo_profile_dir release)
else()
    set(_cargo_profile_flag)
    set(_cargo_profile_dir debug)
endif()
set(_cargo_flags --locked)
if(MARATHON_CARGO_OFFLINE)
    list(APPEND _cargo_flags --offline)
endif()
# CXX-Qt's build script finds Qt through the same qmake as CMake.
get_target_property(_qmake Qt6::qmake IMPORTED_LOCATION)
set(_cxxqt_export "${CMAKE_CURRENT_BINARY_DIR}/cxxqt-export")
set(_cargo_env ${CMAKE_COMMAND} -E env
    "CARGO_TARGET_DIR=${MARATHON_CARGO_TARGET_DIR}" "CARGO_INCREMENTAL=0"
    "QMAKE=${_qmake}" "CXX_QT_EXPORT_DIR=${_cxxqt_export}" "MARATHON_VERSION=${MARATHON_VERSION}")

# A CXX-Qt crate as an INTERFACE target <target> that links its QObjects.
function(marathon_cxxqt_crate crate target)
    string(REPLACE "-" "_" _lib "${crate}")
    set(_export "${_cxxqt_export}/crates/${crate}")
    set(_archive "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/lib${_lib}.a")
    add_custom_target(${target}_cargo ALL
        COMMAND ${_cargo_env} "CXX_QT_EXPORT_CRATE_${crate}=1"
                "${MARATHON_CARGO}" build -p ${crate} ${_cargo_flags} ${_cargo_profile_flag}
        BYPRODUCTS "${_archive}" "${_export}/initializers.o"
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
        COMMENT "Building ${crate} (Rust, CXX-Qt)"
        USES_TERMINAL
        VERBATIM)
    file(MAKE_DIRECTORY "${_export}/include")
    add_library(${target} INTERFACE)
    add_dependencies(${target} ${target}_cargo)
    target_include_directories(${target} INTERFACE "${_export}/include")
    target_link_libraries(${target} INTERFACE "${_export}/initializers.o" "${_archive}"
        Qt6::Core Qt6::Qml ${ARGN} Threads::Threads ${CMAKE_DL_LIBS} m)
endfunction()

# The shell's Rust half, linked into marathon-shell-bin, and the app runner's.
marathon_cxxqt_crate(marathon-shell-native marathon_shell_native Qt6::Gui pam sqlite3)
marathon_cxxqt_crate(marathon-app-native marathon_app_native)

# marathon-store:// URL handler (xdg-open target and the store refresh timer).
include(GNUInstallDirs)
set(MARATHON_DEV_BIN "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-dev"
    CACHE INTERNAL "marathon-dev, built by cargo")
add_custom_target(marathon_dev_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-apps --bin marathon-dev
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_DEV_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-dev (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_DEV_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})

set(MARATHON_KEEL_HOST_BIN "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-keel-host")
add_custom_target(marathon_keel_host_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-keel --bin marathon-keel-host
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_KEEL_HOST_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-keel-host (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_KEEL_HOST_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})

set(MARATHON_STORE_HANDLER_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-store-handler")
add_custom_target(marathon_store_handler_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-store-handler
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_STORE_HANDLER_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-store-handler (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_STORE_HANDLER_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES marathon-store-handler/data/marathon-store-update.timer
    marathon-store-handler/data/marathon-store-update.service
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/user)
install(CODE "set(_wants \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd/user/graphical-session.target.wants\")
    file(MAKE_DIRECTORY \"\${_wants}\")
    file(CREATE_LINK ../marathon-store-update.timer \"\${_wants}/marathon-store-update.timer\" SYMBOLIC)")

# Weather service: org.marathonos.Weather on the session bus, bus-activated
# into a systemd user unit.
set(MARATHON_WEATHERD_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-weatherd")
add_custom_target(marathon_weatherd_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-weatherd
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_WEATHERD_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-weatherd (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_WEATHERD_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
configure_file(marathon-weatherd/data/marathon-weatherd.service.in
    marathon-weatherd.service @ONLY)
configure_file(marathon-weatherd/data/org.marathonos.Weather.service.in
    org.marathonos.Weather.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-weatherd.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/user)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/org.marathonos.Weather.service"
    DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/services)
install(FILES marathon-weatherd/data/marathon-bg-weather.timer
    marathon-weatherd/data/marathon-bg-weather.service
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/user)
install(CODE "set(_wants \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd/user/graphical-session.target.wants\")
    file(MAKE_DIRECTORY \"\${_wants}\")
    file(CREATE_LINK ../marathon-bg-weather.timer \"\${_wants}/marathon-bg-weather.timer\" SYMBOLIC)")

# Pilot's web search: socket-activated on 127.0.0.1:8089, DuckDuckGo
# results with each page's text, rendered in WPE when it needs JavaScript.
set(MARATHON_WEBSEARCH_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-websearch")
add_custom_target(marathon_websearch_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-websearch
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_WEBSEARCH_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-websearch (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_WEBSEARCH_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
configure_file(marathon-websearch/data/marathon-websearch.service.in
    marathon-websearch.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-websearch.service"
    marathon-websearch/data/marathon-websearch.socket
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/user)
install(CODE "set(_wants \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd/user/graphical-session.target.wants\")
    file(MAKE_DIRECTORY \"\${_wants}\")
    file(CREATE_LINK ../marathon-websearch.socket \"\${_wants}/marathon-websearch.socket\" SYMBOLIC)")

# Boot health check: holds boot-complete.target until the shell's first frame.
set(MARATHON_HEALTH_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-health")
add_custom_target(marathon_health_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-health
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_HEALTH_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-health (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_HEALTH_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
foreach(_unit marathon-boot-health marathon-tryboot marathon-tryboot-health)
    configure_file(marathon-health/data/${_unit}.service.in ${_unit}.service @ONLY)
    install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${_unit}.service"
        DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
endforeach()

# Declared background work (docs/BACKGROUND_WORK.md): one binary, run as the
# user generator, as tasks' ExecCondition=, and before suspend as root.
set(MARATHON_BACKGROUND_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-background")
add_custom_target(marathon_background_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-background
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_BACKGROUND_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-background (Rust)"
    USES_TERMINAL
    VERBATIM)
set(MARATHON_LIBEXECDIR ${CMAKE_INSTALL_PREFIX}/libexec)
install(PROGRAMS "${MARATHON_BACKGROUND_BIN}" DESTINATION ${MARATHON_LIBEXECDIR})
configure_file(marathon-background/data/marathon-background-wake.service.in
    marathon-background-wake.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-background-wake.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
install(CODE "set(_lib \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd\")
    file(MAKE_DIRECTORY \"\${_lib}/user-generators\" \"\${_lib}/system/sleep.target.wants\")
    file(CREATE_LINK ${MARATHON_LIBEXECDIR}/marathon-background
         \"\${_lib}/user-generators/marathon-background-generator\" SYMBOLIC)
    file(CREATE_LINK ../marathon-background-wake.service
         \"\${_lib}/system/sleep.target.wants/marathon-background-wake.service\" SYMBOLIC)")

# Audio service: org.marathonos.Audio, a PipeWire client bus-activated into a
# systemd user unit.
set(MARATHON_AUDIOD_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-audiod")
add_custom_target(marathon_audiod_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-audiod
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_AUDIOD_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-audiod (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_AUDIOD_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
configure_file(marathon-audiod/data/marathon-audiod.service.in
    marathon-audiod.service @ONLY)
configure_file(marathon-audiod/data/org.marathonos.Audio.service.in
    org.marathonos.Audio.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-audiod.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/user)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/org.marathonos.Audio.service"
    DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/services)
# WirePlumber's in-call routing reads the speakerphone setting audiod writes.
install(DIRECTORY marathon-audiod/data/wireplumber/
    DESTINATION ${CMAKE_INSTALL_DATADIR}/wireplumber)

# Power profiles: org.freedesktop.UPower.PowerProfiles, the CPU governor,
# a system service started at boot.
set(MARATHON_POWER_PROFILES_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-power-profiles")
add_custom_target(marathon_power_profiles_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-power-profiles
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_POWER_PROFILES_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-power-profiles (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_POWER_PROFILES_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
configure_file(marathon-power-profiles/data/marathon-power-profiles.service.in
    marathon-power-profiles.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-power-profiles.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
install(FILES marathon-power-profiles/data/org.marathonos.power-profiles.conf
    DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/system.d)
install(FILES marathon-power-profiles/data/org.marathonos.power-profiles.policy
    DESTINATION ${CMAKE_INSTALL_DATADIR}/polkit-1/actions)
install(CODE "set(_wants \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd/system/multi-user.target.wants\")
    file(MAKE_DIRECTORY \"\${_wants}\")
    file(CREATE_LINK ../marathon-power-profiles.service
         \"\${_wants}/marathon-power-profiles.service\" SYMBOLIC)")

# Ad blocking: org.marathonos.AdBlock and systemd-resolved's lookup hook,
# started at boot (off, it exits) and by Settings over the bus.
set(MARATHON_ADBLOCKD_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-adblockd")
add_custom_target(marathon_adblockd_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-adblock
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_ADBLOCKD_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-adblockd (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_ADBLOCKD_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
configure_file(marathon-adblock/data/marathon-adblockd.service.in
    marathon-adblockd.service @ONLY)
configure_file(marathon-adblock/data/org.marathonos.AdBlock.service.in
    org.marathonos.AdBlock.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-adblockd.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/org.marathonos.AdBlock.service"
    DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/system-services)
install(FILES marathon-adblock/data/org.marathonos.AdBlock.conf
    DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/system.d)
install(FILES marathon-adblock/data/org.marathonos.adblock.policy
    DESTINATION ${CMAKE_INSTALL_DATADIR}/polkit-1/actions)
install(CODE "set(_wants \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd/system/multi-user.target.wants\")
    file(MAKE_DIRECTORY \"\${_wants}\")
    file(CREATE_LINK ../marathon-adblockd.service
         \"\${_wants}/marathon-adblockd.service\" SYMBOLIC)")

# The charging screen a charger-started phone boots into instead of the
# session: a generator picks marathon-charging.target from the boot reason.
set(MARATHON_CHARGER_BIN
    "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/marathon-charger")
add_custom_target(marathon_charger_cargo ALL
    COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p marathon-charger
            ${_cargo_flags} ${_cargo_profile_flag}
    BYPRODUCTS "${MARATHON_CHARGER_BIN}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMENT "Building marathon-charger (Rust)"
    USES_TERMINAL
    VERBATIM)
install(PROGRAMS "${MARATHON_CHARGER_BIN}" DESTINATION ${CMAKE_INSTALL_BINDIR})
configure_file(marathon-charger/data/marathon-charger.service.in
    marathon-charger.service @ONLY)
configure_file(marathon-charger/data/marathon-charging-generator.in
    marathon-charging-generator @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-charger.service"
    marathon-charger/data/marathon-charging.target
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
install(PROGRAMS "${CMAKE_CURRENT_BINARY_DIR}/marathon-charging-generator"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system-generators)

# A session daemon that serves apps: bus-activated into its systemd user
# unit, and admitted by the shell as a session service
# (/usr/share/marathon-shell/services) that asks Permissions1.Admit.
function(marathon_daemon crate bus)
    set(_bin "${MARATHON_CARGO_TARGET_DIR}/${_cargo_profile_dir}/${crate}")
    add_custom_target(${crate}_cargo ALL
        COMMAND ${_cargo_env} "${MARATHON_CARGO}" build -p ${crate} ${_cargo_flags} ${_cargo_profile_flag}
        BYPRODUCTS "${_bin}"
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
        COMMENT "Building ${crate} (Rust)"
        USES_TERMINAL
        VERBATIM)
    install(PROGRAMS "${_bin}" DESTINATION ${CMAKE_INSTALL_BINDIR})
    foreach(_file ${crate}.service ${bus}.service ${crate}.service.json)
        configure_file(${crate}/data/${_file}.in ${_file} @ONLY)
    endforeach()
    install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${crate}.service"
        DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/user)
    install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${bus}.service"
        DESTINATION ${CMAKE_INSTALL_DATADIR}/dbus-1/services)
    install(FILES "${CMAKE_CURRENT_BINARY_DIR}/${crate}.service.json"
        DESTINATION ${CMAKE_INSTALL_DATADIR}/marathon-shell/services)
endfunction()

marathon_daemon(marathon-davd org.marathonos.Dav)
marathon_daemon(marathon-maild org.marathonos.Mail)
marathon_daemon(marathon-medialibd org.marathonos.MediaLibrary)
marathon_daemon(marathon-radiod org.marathonos.Radio)
marathon_daemon(marathon-telephonyd org.marathonos.Telephony)
# Root writes the own number to the SIM, which the session asks systemd for.
configure_file(marathon-telephonyd/data/marathon-own-number@.service.in
    marathon-own-number@.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-own-number@.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
install(FILES marathon-telephonyd/data/50-marathon-own-number.rules
    DESTINATION ${CMAKE_INSTALL_DATADIR}/polkit-1/rules.d)
# MMS on its own access point: root connects the bearer telephonyd asks for.
configure_file(marathon-telephonyd/data/marathon-mms-bearer@.service.in
    marathon-mms-bearer@.service @ONLY)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/marathon-mms-bearer@.service"
    DESTINATION ${CMAKE_INSTALL_PREFIX}/lib/systemd/system)
install(FILES marathon-telephonyd/data/50-marathon-mms.rules
    DESTINATION ${CMAKE_INSTALL_DATADIR}/polkit-1/rules.d)
# Mail's IDLE push runs from login, not only once the app opens.
install(CODE "set(_wants \"\$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/lib/systemd/user/graphical-session.target.wants\")
    file(MAKE_DIRECTORY \"\${_wants}\")
    file(CREATE_LINK ../marathon-maild.service \"\${_wants}/marathon-maild.service\" SYMBOLIC)")

if(BUILD_TESTING)
    add_test(NAME Rust_Crates
        COMMAND ${_cargo_env} "${MARATHON_CARGO}" test --workspace ${_cargo_flags}
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
