find_package(Qt6 REQUIRED COMPONENTS Test)

# Drives a whole app from a script (driver/driver.cpp).
add_library(cascadesdriver MODULE driver/driver.cpp)
set_target_properties(cascadesdriver PROPERTIES AUTOMOC ON CXX_STANDARD 20
    LIBRARY_OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/plugins/generic)
target_link_libraries(cascadesdriver PRIVATE Qt6::Gui Qt6::Quick Qt6::Test)

foreach(_test layout lists controls panes data)
    add_executable(tst_cascades_${_test} tst_${_test}.cpp harness.h)
    set_target_properties(tst_cascades_${_test} PROPERTIES AUTOMOC ON CXX_STANDARD 20)
    target_compile_definitions(tst_cascades_${_test} PRIVATE TEST_DATA="${CMAKE_CURRENT_SOURCE_DIR}/data")
    target_link_libraries(tst_cascades_${_test} PRIVATE marathon-cascades Qt6::Test)
    add_test(NAME Cascades_${_test} COMMAND tst_cascades_${_test})
    set_tests_properties(Cascades_${_test} PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_QUICK_BACKEND=software;QT_FORCE_STDERR_LOGGING=1")
endforeach()
