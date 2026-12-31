# Marathon Tests
# Logically grouped tests for the mono repo

cmake_minimum_required(VERSION 3.21)
enable_testing()

# Core library tests (registry, packager, permissions, installer, scanner, desktop parser)
add_subdirectory(core)

# Shell component tests (router, models)
add_subdirectory(shell)

# Keyboard component tests
add_subdirectory(keyboard)

# Every file importing Sailfish.Silica also imports Marathon.Silica after it
add_test(NAME Lint_SilicaImports COMMAND sh ${CMAKE_SOURCE_DIR}/tests/lint/check-silica-imports.sh ${CMAKE_SOURCE_DIR})

# WebEngineView backgrounds must be opaque or fully transparent
add_test(NAME Lint_WebEngineBackground COMMAND sh ${CMAKE_SOURCE_DIR}/tests/lint/check-webengine-background.sh ${CMAKE_SOURCE_DIR})

# Every in-tree app meets the manifest contract (docs/APP_MANIFEST_SCHEMA.md)
file(GLOB _app_manifests CONFIGURE_DEPENDS ${CMAKE_SOURCE_DIR}/apps/*/manifest.json)
list(TRANSFORM _app_manifests REPLACE "/manifest.json$" "")
add_test(NAME Lint_AppManifests COMMAND ${MARATHON_DEV_BIN} lint --system-app ${_app_manifests})
add_test(NAME Lint_DevInit COMMAND sh ${CMAKE_SOURCE_DIR}/tests/lint/check-dev-init.sh ${MARATHON_DEV_BIN})

# The session script's keyring, seeded when missing or empty
add_test(NAME Script_SessionKeyring COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-session-keyring.sh ${CMAKE_SOURCE_DIR}/packaging/packages/marathon-shell/marathon-shell-session)
# The modem's suspend hook (marathon-base-config) against stub mmcli/systemctl
add_test(NAME Script_ModemSleep COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-modem-sleep.sh ${CMAKE_SOURCE_DIR}/packaging/packages/marathon-base-config/marathon-modem-sleep)
# Mobile data's IPv6 behind Wi-Fi (marathon-base-config) against a stub busctl and ip
add_test(NAME Script_WifiOverMobile COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-wifi-over-mobile.sh ${CMAKE_SOURCE_DIR}/packaging/packages/marathon-base-config/50-marathon-wifi-over-mobile)
# The Wi-Fi country from the time zone (marathon-base-config) against a stub iw
add_test(NAME Script_WifiCountry COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-wifi-country.sh ${CMAKE_SOURCE_DIR}/packaging/packages/marathon-base-config/marathon-wifi-country)

# The splash's "Finishing update…" after an OS update (marathon-plymouth-theme)
add_test(NAME Script_UpdateSplash COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-update-splash.sh ${CMAKE_SOURCE_DIR}/packaging/packages/marathon-plymouth-theme/marathon-update-splash)

# The startup PIN's keyslot helper against a LUKS2 image (skips without cryptsetup)
add_test(NAME Script_DataKey COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-data-key.sh ${CMAKE_SOURCE_DIR}/tools/marathon-data-key/marathon-data-key)
# The fingerprint helper against fake fprintd tools
add_test(NAME Script_Fingerprint COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-fingerprint.sh ${CMAKE_SOURCE_DIR}/tools/marathon-fingerprint/marathon-fingerprint)
# The device CLI (scripts/marathon) against stub ssh, scp and sshpass
add_test(NAME Script_MarathonCli COMMAND sh ${CMAKE_SOURCE_DIR}/tests/packaging/test-marathon-cli.sh ${CMAKE_SOURCE_DIR}/scripts/marathon)

# Reef links Keel's SailfishApp, which only keel-silica-dev provides.
find_path(_KEEL_SAILFISHAPP sailfishapp.h PATHS /usr/include/keel/sailfishapp NO_DEFAULT_PATH)
if(_KEEL_SAILFISHAPP)
    add_test(NAME Rust_Reef COMMAND cargo test --workspace --locked
        WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}/apps/reef)
    set_tests_properties(Rust_Reef PROPERTIES ENVIRONMENT
        "KEEL_SAILFISHAPP_INCLUDEDIR=${_KEEL_SAILFISHAPP};KEEL_SAILFISHAPP_LIBDIR=/usr/lib")
endif()

# Pacific's browser core, and its app crate (CXX-Qt, needs Qt 6)
add_test(NAME Rust_PacificCore COMMAND cargo test --workspace --locked
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}/apps/pacific/core)
add_test(NAME Rust_PacificApp COMMAND cargo test --workspace --locked
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}/apps/pacific/app)

# Marathon Flash's desktop app, its own workspace on GPUI. CI's flash-gui
# job runs it; here it is opt-in, as it builds GPUI.
option(MARATHON_FLASH_GUI_TESTS "Run marathon-flash-gui's tests (builds GPUI)" OFF)
if(MARATHON_FLASH_GUI_TESTS)
    add_test(NAME Rust_FlashGui COMMAND cargo test --workspace --locked
        WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}/crates/marathon-flash-gui)
endif()

# QML suites that need Keel's Silica: set KEEL_QML to a Keel build's qml dir,
# or install keel-silica.
set(KEEL_QML "$ENV{KEEL_QML}" CACHE PATH "Keel build qml directory for the Silica QML tests")
find_path(_SILICA_QMLDIR Sailfish/Silica/qmldir PATHS ${KEEL_QML} /usr/lib/qt6/qml /usr/lib64/qt6/qml NO_DEFAULT_PATH)
if(_SILICA_QMLDIR)
    foreach(suite marathon-silica/tests tests/ui apps/notes/tests apps/files/tests apps/clock/tests apps/calculator/tests apps/gallery/tests apps/music/tests apps/phone/tests apps/messages/tests apps/calendar/tests apps/email/tests apps/camera/tests apps/settings/tests apps/template/tests apps/test/tests apps/maps/tests apps/pilot/tests apps/terminal/tests apps/pacific/ui/tests apps/pacific/tests)
        string(REPLACE "/" "_" name "Qml_${suite}")
        add_test(NAME ${name} COMMAND sh ${CMAKE_SOURCE_DIR}/${suite}/run.sh)
        set_tests_properties(${name} PROPERTIES ENVIRONMENT "KEEL_QML=${_SILICA_QMLDIR}")
    endforeach()
    if(TARGET test_keyboard_qml)
        add_test(NAME Keyboard_QML COMMAND test_keyboard_qml
            -import ${CMAKE_SOURCE_DIR}/tests/ui/stubs -import ${CMAKE_SOURCE_DIR}/marathon-silica
            -import ${_SILICA_QMLDIR} -input ${CMAKE_SOURCE_DIR}/tests/keyboard/qml)
        set_tests_properties(Keyboard_QML PROPERTIES ENVIRONMENT
            "QT_QPA_PLATFORM=offscreen;QT_IM_MODULE=marathon;QT_FORCE_STDERR_LOGGING=1;MARATHON_KEYBOARD_WORDS=${CMAKE_SOURCE_DIR}/tests/keyboard/words")
    endif()
    if(TARGET test_keyboard_textinput)
        add_test(NAME Keyboard_TextInput COMMAND test_keyboard_textinput)
        set_tests_properties(Keyboard_TextInput PROPERTIES ENVIRONMENT
            "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software;MARATHON_KEYBOARD_WORDS=${CMAKE_SOURCE_DIR}/tests/keyboard/words;MARATHON_TEST_QML_IMPORTS=${CMAKE_SOURCE_DIR}/tests/ui/stubs:${CMAKE_SOURCE_DIR}/marathon-silica:${_SILICA_QMLDIR}")
    endif()
    if(TARGET test_shell_keelshow AND TARGET marathon-app-runner)
        add_test(NAME Shell_KeelShow COMMAND test_shell_keelshow)
        set_tests_properties(Shell_KeelShow PROPERTIES ENVIRONMENT
            "KEEL_QML=${_SILICA_QMLDIR};MARATHON_APP_RUNNER=$<TARGET_FILE:marathon-app-runner>")
    endif()
    if(TARGET marathon-shell)
        add_test(NAME Shell_Loads COMMAND sh ${CMAKE_SOURCE_DIR}/tests/shell/loads.sh $<TARGET_FILE:marathon-shell> "${_SILICA_QMLDIR}:${CMAKE_SOURCE_DIR}/marathon-silica")
        add_test(NAME Shell_HomeUnlockLoads COMMAND sh ${CMAKE_SOURCE_DIR}/tests/shell/home-unlock-loads.sh $<TARGET_FILE:marathon-shell> "${_SILICA_QMLDIR}:${CMAKE_SOURCE_DIR}/marathon-silica")
    endif()
endif()

# Every theme icon name used by Keel's Silica or our QML has a Marathon icon
add_test(NAME Lint_IconMap COMMAND sh ${CMAKE_SOURCE_DIR}/tests/lint/check-icon-map.sh ${CMAKE_SOURCE_DIR} ${_SILICA_QMLDIR}/Sailfish/Silica)

# Sailfish RPM installer (needs rpmbuild to build its fixture; skips without)
find_package(Python3 COMPONENTS Interpreter)
if(Python3_FOUND)
    add_test(NAME Sailfish_Install COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tools/sailfish-install/test_install.py)
    # Every test source is registered here, and every registered path exists
    add_test(NAME Lint_TestReachability COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tests/lint/check-test-reachability.py ${CMAKE_SOURCE_DIR})
    add_test(NAME Lint_TestReachabilityCheck COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tests/lint/test_check_test_reachability.py)
    # User-facing QML strings are wrapped in qsTr()
    add_test(NAME Lint_Untranslated COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tests/lint/check-untranslated.py ${CMAKE_SOURCE_DIR}/shell/qml ${CMAKE_SOURCE_DIR}/marathon-silica ${CMAKE_SOURCE_DIR}/apps)
    add_test(NAME Lint_UntranslatedCheck COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tests/lint/test_check_untranslated.py)
    add_test(NAME Flash_PinePhone COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/flash/test_flash_pinephone.py)
    add_test(NAME Flash_Q25Install COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/flash/test_q25_install.py)
    add_test(NAME Flash_P26Install COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/flash/test_p26_install.py)
    # devices/ and socs/ manifests (needs the jsonschema module)
    add_test(NAME Devices_Check COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tools/devices/devices.py check)
    add_test(NAME Devices_Tests COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tools/devices/test_devices.py)
    add_test(NAME Q25_SessionProfile COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/qemu/test_q25_session_profile.py)
    add_test(NAME Q25_GpuPackaging COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/qemu/test_q25_gpu_packaging.py)
    add_test(NAME Q25_RootDiff COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/q25/test_q25_root_diff.py)
    add_test(NAME Q25_RootInstall COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/q25/test_q25_root_install.py)
    add_test(NAME Q25_StockCopy COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/q25/test_q25_stock_copy.py)
    add_test(NAME Phone_StockFirmware COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/device/test_stock_firmware.py)
    add_test(NAME Carrier_Hook COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/carrier/test_carrier_hook.py)
    add_test(NAME Carrier_HomeCrypt COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/carrier/test_carrier_home_crypt.py)
    add_test(NAME Carrier_UserdataImage COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/carrier/test_carrier_userdata_image.py)
    add_test(NAME Carrier_RootInstall COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/carrier/test_carrier_root_install.py)
    add_test(NAME Carrier_BootCheck COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/carrier/test_carrier_boot_check.py)
    add_test(NAME Q25_GnssFrames COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/devices/zinwa/q25/gnss/test_mtk_gnss_frames.py)
    # Alpine has no systemd-tmpfiles; CI runs this on its Ubuntu host as well.
    find_program(SYSTEMD_TMPFILES_EXECUTABLE systemd-tmpfiles)
    if(SYSTEMD_TMPFILES_EXECUTABLE)
        add_test(NAME Image_UserConfigSeed COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/qemu/test_userconfig_seed.py)
    endif()
endif()

# OTA feed publisher, and the image's sysupdate transfers run against its feed
if(Python3_FOUND)
    add_test(NAME Ota_Publish COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/ota/test_marathon_ota.py)
    add_test(NAME Ota_PiInitramfsHooks COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/ota/test_pi_hooks.py)
    add_test(NAME Ota_PiFactoryReset COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/ota/test_factory_reset.py)
    # The system image and device layers (docs/design/SYSTEM_DEVICE_SPLIT.md)
    add_test(NAME Layers_Split COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/layers/test_marathon_layer.py)
    add_test(NAME Ota_UpdateChannel COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/tools/marathon-update-channel/test_update_channel.py)
    # Which build of a package an image holds, and putting CI's builds in place
    add_test(NAME Ci_ApkIdentity COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/ci/test_apk_identity.py)
    add_test(NAME Ci_ClaimGroup COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/scripts/ci/test_claim_group.py)
endif()
