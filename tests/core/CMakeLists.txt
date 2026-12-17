# Marathon Core Test Suite

cmake_minimum_required(VERSION 3.21)
enable_testing()

find_package(Qt6 REQUIRED COMPONENTS Test Core DBus Gui Network)

# Permissions1 authorisation: self-only, except Settings

# Marathon.Platform: the runner's service clients under their QML names
find_package(Qt6 REQUIRED COMPONENTS Qml)
add_executable(test_core_platformtypes
    test_platformtypes.cpp
    ../../tools/marathon-app-runner/platformtypes.cpp
)
target_link_libraries(test_core_platformtypes Qt6::Test Qt6::Core Qt6::Qml)
target_include_directories(test_core_platformtypes PRIVATE
    ${CMAKE_SOURCE_DIR}/tools/marathon-app-runner
)
add_test(NAME Core_PlatformTypes COMMAND test_core_platformtypes)

# E-paper input: only keys that type put the panel in its text waveform
add_executable(test_core_einkinput test_einkinput.cpp)
set_target_properties(test_core_einkinput PROPERTIES AUTOMOC ON)
target_link_libraries(test_core_einkinput Qt6::Test Qt6::Gui Qt6::GuiPrivate)
target_include_directories(test_core_einkinput PRIVATE
    ${CMAKE_SOURCE_DIR}/shell/src ${CMAKE_CURRENT_SOURCE_DIR}/stubs)
add_test(NAME Core_EinkInput COMMAND test_core_einkinput)
set_tests_properties(Core_EinkInput PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

# WAKE_ON_KEY: a key wakes a blanked screen without reaching apps
add_executable(test_core_wakeonkeyfilter
    test_wakeonkeyfilter.cpp
    ../../shell/src/services/wakeonkeyfilter.cpp
)
set_target_properties(test_core_wakeonkeyfilter PROPERTIES AUTOMOC ON)
target_link_libraries(test_core_wakeonkeyfilter Qt6::Test Qt6::Gui Qt6::GuiPrivate)
target_include_directories(test_core_wakeonkeyfilter PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Core_WakeOnKeyFilter COMMAND test_core_wakeonkeyfilter)
set_tests_properties(Core_WakeOnKeyFilter PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

# Sound names format locally, shared by the shell and the app runner


# Wake touch hygiene: no touch for 100 ms after wake, none until a fresh one
add_executable(test_core_waketouchfilter
    test_waketouchfilter.cpp
    ../../shell/src/services/waketouchfilter.cpp
)
set_target_properties(test_core_waketouchfilter PROPERTIES AUTOMOC ON)
target_link_libraries(test_core_waketouchfilter Qt6::Test Qt6::Gui Qt6::Qml Qt6::Quick)
target_include_directories(test_core_waketouchfilter PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Core_WakeTouchFilter COMMAND test_core_waketouchfilter)
set_tests_properties(Core_WakeTouchFilter PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

# A panel mounted turned: the scene stands upright from the first frame
add_executable(test_core_sceneturn
    test_sceneturn.cpp
    ../../shell/src/services/sceneturn.cpp
)
set_target_properties(test_core_sceneturn PROPERTIES AUTOMOC ON)
target_link_libraries(test_core_sceneturn Qt6::Test Qt6::Gui Qt6::Quick)
target_include_directories(test_core_sceneturn PRIVATE ${CMAKE_SOURCE_DIR}/shell/src)
add_test(NAME Core_SceneTurn COMMAND test_core_sceneturn)
set_tests_properties(Core_SceneTurn PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software")
