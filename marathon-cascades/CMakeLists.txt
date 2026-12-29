# Marathon Cascades: BlackBerry 10's Cascades API (bb.cascades and friends,
# in QML and C++) on Qt 6, so that open-source BlackBerry 10 apps can be built
# for Marathon. docs/CASCADES.md is the porting guide. Also builds by itself:
#   cmake -S marathon-cascades -B build && cmake --build build
cmake_minimum_required(VERSION 3.21)
if(CMAKE_SOURCE_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
    project(marathon-cascades VERSION 0.1.0 LANGUAGES CXX)
    include(CTest)
endif()

set(CASCADES_VERSION 0.1.0)
set(CASCADES_QT_COMPONENTS Core Gui Network Qml Quick DBus Sql)
find_package(Qt6 6.8 REQUIRED COMPONENTS ${CASCADES_QT_COMPONENTS})
qt_policy(SET QTP0001 NEW)
qt_policy(SET QTP0004 NEW)
include(GNUInstallDirs)

file(GLOB_RECURSE _headers CONFIGURE_DEPENDS include/*.h)
file(GLOB _sources CONFIGURE_DEPENDS src/*.cpp src/*.h)
file(GLOB _skins CONFIGURE_DEPENDS qml/*.qml)
foreach(_skin IN LISTS _skins)
    get_filename_component(_name ${_skin} NAME)
    set_source_files_properties(${_skin} PROPERTIES QT_RESOURCE_ALIAS ${_name})
endforeach()

# <bb/cascades/Label> and the rest: one file per exported class, naming the
# header that declares it.
set(_forward ${CMAKE_CURRENT_BINARY_DIR}/include)
foreach(_header IN LISTS _headers)
    file(RELATIVE_PATH _path ${CMAKE_CURRENT_SOURCE_DIR}/include ${_header})
    get_filename_component(_dir ${_path} DIRECTORY)
    file(STRINGS ${_header} _classes REGEX
        "^ *(class BB_EXPORT [A-Za-z0-9]+|BB_ENUM\\([A-Za-z0-9]+,)|^    (class|using) Q[A-Za-z]+ +[:=] ")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${_header})
    foreach(_class IN LISTS _classes)
        string(REGEX REPLACE "^ *(class BB_EXPORT |BB_ENUM\\(|class |using )([A-Za-z0-9]+).*" "\\2" _class "${_class}")
        file(CONFIGURE OUTPUT ${_forward}/${_dir}/${_class} CONTENT "#include <${_path}>\n" @ONLY)
    endforeach()
endforeach()

add_library(marathon-cascades SHARED ${_sources} ${_headers})
set_target_properties(marathon-cascades PROPERTIES
    AUTOMOC ON
    CXX_STANDARD 20
    CXX_VISIBILITY_PRESET hidden
    VISIBILITY_INLINES_HIDDEN ON
    VERSION ${CASCADES_VERSION}
    SOVERSION 0
    EXPORT_NAME Cascades)
target_compile_features(marathon-cascades INTERFACE cxx_std_17)
target_compile_definitions(marathon-cascades PRIVATE BB_BUILD_LIBRARY)
target_include_directories(marathon-cascades
    PRIVATE src
    PUBLIC $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include> $<BUILD_INTERFACE:${_forward}>
        $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}/marathon-cascades>)
target_link_libraries(marathon-cascades PUBLIC Qt6::Core Qt6::Gui Qt6::Network Qt6::Qml Qt6::Quick Qt6::Sql PRIVATE Qt6::DBus)
qt_add_qml_module(marathon-cascades
    URI Marathon.Cascades
    VERSION 1.0
    NO_PLUGIN
    OUTPUT_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/qml/Marathon/Cascades
    RESOURCE_PREFIX /qt/qml
    DEPENDENCIES QtQuick
    QML_FILES ${_skins})
add_library(Marathon::Cascades ALIAS marathon-cascades)

# <qt4compat.h> and QtDeclarative's headers, for apps' own Qt 4 code.
add_library(marathon-cascades-qt4 INTERFACE)
set_target_properties(marathon-cascades-qt4 PROPERTIES EXPORT_NAME CascadesQt4)
target_include_directories(marathon-cascades-qt4 INTERFACE
    $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/qt4>
    $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}/marathon-cascades/qt4>)
target_compile_options(marathon-cascades-qt4 INTERFACE
    "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include qt4compat.h>")
target_link_libraries(marathon-cascades-qt4 INTERFACE marathon-cascades)
add_library(Marathon::CascadesQt4 ALIAS marathon-cascades-qt4)

# --- Install: the library, and what building an app on it takes ---

install(TARGETS marathon-cascades marathon-cascades-qt4 EXPORT marathon-cascades
    LIBRARY DESTINATION ${CMAKE_INSTALL_LIBDIR})
install(DIRECTORY include/ ${_forward}/ DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}/marathon-cascades)
install(DIRECTORY qt4 DESTINATION ${CMAKE_INSTALL_INCLUDEDIR}/marathon-cascades)

include(CMakePackageConfigHelpers)
set(_package ${CMAKE_INSTALL_LIBDIR}/cmake/MarathonCascades)
install(EXPORT marathon-cascades NAMESPACE Marathon:: DESTINATION ${_package}
    FILE MarathonCascadesTargets.cmake)
configure_package_config_file(MarathonCascadesConfig.cmake.in MarathonCascadesConfig.cmake
    INSTALL_DESTINATION ${_package})
write_basic_package_version_file(MarathonCascadesConfigVersion.cmake
    VERSION ${CASCADES_VERSION} COMPATIBILITY SameMinorVersion)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/MarathonCascadesConfig.cmake
    ${CMAKE_CURRENT_BINARY_DIR}/MarathonCascadesConfigVersion.cmake
    DESTINATION ${_package})
configure_file(marathon-cascades.pc.in marathon-cascades.pc @ONLY)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/marathon-cascades.pc
    DESTINATION ${CMAKE_INSTALL_LIBDIR}/pkgconfig)

if(NOT DEFINED CASCADES_MKSPECS_DIR)
    get_target_property(_qmake Qt6::qmake IMPORTED_LOCATION)
    execute_process(COMMAND ${_qmake} -query QT_INSTALL_ARCHDATA
        OUTPUT_VARIABLE _archdata OUTPUT_STRIP_TRAILING_WHITESPACE)
    set(CASCADES_MKSPECS_DIR ${_archdata}/mkspecs CACHE PATH "Where qmake6 keeps its features/")
endif()
install(FILES mkspecs/cascades10.prf DESTINATION ${CASCADES_MKSPECS_DIR}/features)

if(BUILD_TESTING)
    add_subdirectory(tests)
endif()
