cmake_minimum_required(VERSION 3.22)
project(freeFOAMEngine LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
if(UNIX)
    set(CMAKE_BUILD_RPATH "$ORIGIN:$ORIGIN/thirdParty")
    set(CMAKE_INSTALL_RPATH "$ORIGIN:$ORIGIN/thirdParty")
endif()

set(SMLIB_ROOT "" CACHE PATH "Path to NVIDIA SMLib SDK")
if(NOT SMLIB_ROOT AND DEFINED ENV{SMLIB_ROOT})
    set(SMLIB_ROOT "$ENV{SMLIB_ROOT}")
endif()

if(NOT SMLIB_ROOT OR NOT EXISTS "${SMLIB_ROOT}/include/SM_API/SmApiBrep.h")
    message(FATAL_ERROR "SMLIB_ROOT not set or invalid. Pass -DSMLIB_ROOT=<path-to-smlib-extracted>")
endif()

set(OCCT_ROOT "" CACHE PATH "Path to OpenCASCADE SDK")
if(NOT OCCT_ROOT AND DEFINED ENV{OCCT_ROOT})
    set(OCCT_ROOT "$ENV{OCCT_ROOT}")
endif()

set(ZSTD_ROOT "" CACHE PATH "Optional path to zstd static library")
if(NOT ZSTD_ROOT AND DEFINED ENV{ZSTD_ROOT})
    set(ZSTD_ROOT "$ENV{ZSTD_ROOT}")
endif()

set(EIGEN3_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../vendor/eigen" CACHE PATH "Path to official Eigen3 headers")
if(NOT EXISTS "${EIGEN3_ROOT}/Eigen/Dense")
    message(FATAL_ERROR "EIGEN3_ROOT invalid (${EIGEN3_ROOT}): missing Eigen/Dense")
endif()

set(FLATBUFFERS_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../vendor/flatbuffers/include" CACHE PATH "Path to FlatBuffers C++ headers")
if(NOT EXISTS "${FLATBUFFERS_ROOT}/flatbuffers/flatbuffers.h")
    message(FATAL_ERROR "FLATBUFFERS_ROOT invalid (${FLATBUFFERS_ROOT}): missing flatbuffers/flatbuffers.h")
endif()

function(ffApplyCommonOptions targetName)
    if(WIN32)
        target_compile_definitions(${targetName} PRIVATE
            _CRT_SECURE_NO_WARNINGS
            NOMINMAX
            WIN32_LEAN_AND_MEAN
            UNICODE
            _UNICODE
        )
    endif()
    if(MSVC)
        get_filename_component(FF_TRIM_WORKSPACE_RAW "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
        file(TO_NATIVE_PATH "${FF_TRIM_WORKSPACE_RAW}" FF_TRIM_WORKSPACE)
        get_filename_component(FF_TRIM_SDK_RAW "${SMLIB_ROOT}/../.." ABSOLUTE)
        file(TO_NATIVE_PATH "${FF_TRIM_SDK_RAW}" FF_TRIM_SDK)
        target_compile_options(${targetName} PRIVATE
            /W3 /EHsc /MP
            "/d1trimfile:${FF_TRIM_WORKSPACE}"
            "/d1trimfile:${FF_TRIM_SDK}"
        )
        target_link_options(${targetName} PRIVATE $<$<CONFIG:Release>:/OPT:REF /OPT:ICF /PDBALTPATH:%_PDB%>)
    else()
        target_compile_options(${targetName} PRIVATE -Wall -fvisibility=hidden -ffunction-sections -fdata-sections)
        target_link_options(${targetName} PRIVATE -Wl,--gc-sections)
    endif()
endfunction()

set(ZSTD_SRC_DIR "$ENV{ZSTD_SRC_DIR}" CACHE PATH "Path to vendored zstd C sources")
if(NOT ZSTD_SRC_DIR OR NOT EXISTS "${ZSTD_SRC_DIR}/zstd.h")
    set(FF_ZSTD_CANDIDATES "")
    if(DEFINED ENV{USERPROFILE} AND NOT "$ENV{USERPROFILE}" STREQUAL "")
        file(TO_CMAKE_PATH "$ENV{USERPROFILE}" FF_USER_HOME)
        file(GLOB FF_ZSTD_WIN "${FF_USER_HOME}/.cargo/registry/src/*/zstd-sys-*/zstd/lib")
        list(APPEND FF_ZSTD_CANDIDATES ${FF_ZSTD_WIN})
    endif()
    if(DEFINED ENV{HOME} AND NOT "$ENV{HOME}" STREQUAL "")
        file(TO_CMAKE_PATH "$ENV{HOME}" FF_UNIX_HOME)
        file(GLOB FF_ZSTD_UNIX "${FF_UNIX_HOME}/.cargo/registry/src/*/zstd-sys-*/zstd/lib")
        list(APPEND FF_ZSTD_CANDIDATES ${FF_ZSTD_UNIX})
    endif()
    foreach(FF_ZSTD_CAND ${FF_ZSTD_CANDIDATES})
        if(EXISTS "${FF_ZSTD_CAND}/zstd.h")
            set(ZSTD_SRC_DIR "${FF_ZSTD_CAND}" CACHE PATH "Path to vendored zstd C sources" FORCE)
            break()
        endif()
    endforeach()
endif()
set(ZSTD_LIBRARY "")
set(ZSTD_INCLUDE_DIR "")
if(ZSTD_ROOT AND EXISTS "${ZSTD_ROOT}/include/zstd.h")
    find_library(ZSTD_LIBRARY NAMES zstd zstd_static libzstd PATHS "${ZSTD_ROOT}/lib" NO_DEFAULT_PATH)
    if(ZSTD_LIBRARY)
        set(ZSTD_INCLUDE_DIR "${ZSTD_ROOT}/include")
    endif()
endif()
if(NOT ZSTD_LIBRARY AND EXISTS "${ZSTD_SRC_DIR}/zstd.h")
    file(GLOB FF_ZSTD_COMMON "${ZSTD_SRC_DIR}/common/*.c")
    file(GLOB FF_ZSTD_COMPRESS "${ZSTD_SRC_DIR}/compress/*.c")
    file(GLOB FF_ZSTD_DECOMPRESS "${ZSTD_SRC_DIR}/decompress/*.c")
    add_library(ffZstd STATIC ${FF_ZSTD_COMMON} ${FF_ZSTD_COMPRESS} ${FF_ZSTD_DECOMPRESS})
    target_include_directories(ffZstd PUBLIC "${ZSTD_SRC_DIR}" "${ZSTD_SRC_DIR}/common")
    target_compile_definitions(ffZstd PRIVATE ZSTD_DISABLE_ASM=1 XXH_NAMESPACE=ZSTD_)
    if(MSVC)
        target_compile_options(ffZstd PRIVATE /W0 /MP)
    else()
        target_compile_options(ffZstd PRIVATE -w)
    endif()
    set(ZSTD_LIBRARY ffZstd)
    set(ZSTD_INCLUDE_DIR "${ZSTD_SRC_DIR}")
    message(STATUS "Building bundled static ffZstd from ${ZSTD_SRC_DIR}")
endif()

add_library(freeFOAMCore SHARED
    core/cadmEncoder.cpp
    core/cadRpcCodec.cpp
)
target_compile_definitions(freeFOAMCore PRIVATE FREEFOAM_CORE_EXPORTS)
target_include_directories(freeFOAMCore PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/core"
    "${FLATBUFFERS_ROOT}"
)
if(ZSTD_LIBRARY)
    target_compile_definitions(freeFOAMCore PRIVATE FREEFOAM_WITH_ZSTD=1)
    target_include_directories(freeFOAMCore PRIVATE "${ZSTD_INCLUDE_DIR}")
    target_link_libraries(freeFOAMCore PRIVATE "${ZSTD_LIBRARY}")
endif()
ffApplyCommonOptions(freeFOAMCore)

add_library(freeFOAMOcct SHARED
    occt/occtBridge.cpp
)
target_compile_definitions(freeFOAMOcct PRIVATE FREEFOAM_OCCT_EXPORTS)
target_include_directories(freeFOAMOcct PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/occt"
)
target_link_libraries(freeFOAMOcct PRIVATE freeFOAMCore)
if(OCCT_ROOT)
    if(EXISTS "${OCCT_ROOT}/build/include/STEPControl_Reader.hxx")
        set(OCCT_INC_DIR "${OCCT_ROOT}/build/include")
        set(OCCT_LIB_DIR "${OCCT_ROOT}/build/lib")
        set(OCCT_BIN_DIR "${OCCT_ROOT}/runtimes/win64")
    elseif(EXISTS "${OCCT_ROOT}/inc/STEPControl_Reader.hxx")
        set(OCCT_INC_DIR "${OCCT_ROOT}/inc")
        if(EXISTS "${OCCT_ROOT}/win64/vc14/lib")
            set(OCCT_LIB_DIR "${OCCT_ROOT}/win64/vc14/lib")
            set(OCCT_BIN_DIR "${OCCT_ROOT}/win64/vc14/bin")
        else()
            set(OCCT_LIB_DIR "${OCCT_ROOT}/lib")
            set(OCCT_BIN_DIR "${OCCT_ROOT}/bin")
        endif()
    endif()
endif()
if(OCCT_INC_DIR)
    target_compile_definitions(freeFOAMOcct PRIVATE FREEFOAM_WITH_OCCT=1)
    target_include_directories(freeFOAMOcct PRIVATE "${OCCT_INC_DIR}")
    target_link_directories(freeFOAMOcct PRIVATE "${OCCT_LIB_DIR}")
    target_link_libraries(freeFOAMOcct PRIVATE
        TKDESTEP TKDEIGES TKXSBase TKBRep TKTopAlgo TKGeomAlgo
        TKGeomBase TKShHealing TKG3d TKG2d TKMath TKernel
    )
endif()
ffApplyCommonOptions(freeFOAMOcct)

add_library(freeFOAMCad SHARED
    cad/smlibSession.cpp
    cad/smlibOpsSketch.cpp
    cad/smlibOpsPrimitives.cpp
    cad/smlibOpsPullShell.cpp
    cad/smlibOpsBooleanFluid.cpp
    cad/smlibOpsQueryTess.cpp
    cad/smlibExportStl.cpp
    cad/smlibOpsPolyStl.cpp
)
target_compile_definitions(freeFOAMCad PRIVATE FREEFOAM_CAD_EXPORTS)
target_include_directories(freeFOAMCad PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/cad"
)
target_include_directories(freeFOAMCad PRIVATE
    "${EIGEN3_ROOT}"
    "${SMLIB_ROOT}/include/SM_API"
    "${SMLIB_ROOT}/include/SM_API_USD"
    "${SMLIB_ROOT}/include/SMLib"
)
target_link_directories(freeFOAMCad PRIVATE "${SMLIB_ROOT}/lib")
target_link_libraries(freeFOAMCad PRIVATE freeFOAMCore freeFOAMOcct SM_API SM_API_USD SMLib)

set(FF_REQUIRED_USD_LIBS
    usd_ar usd_arch usd_gf usd_js usd_kind usd_pcp usd_plug
    usd_python usd_sdf usd_sdr usd_tf usd_trace usd_ts
    usd_usd usd_usdGeom usd_usdShade usd_usdUtils usd_vt usd_work
)

if(WIN32)
    set(FF_OCCT_BREP_LIB "${SMLIB_ROOT}/lib/OCCT_BREP_IMPORT.lib")
    set(FF_USD_SENTINEL "${SMLIB_ROOT}/extraLibs_lib/usd_usd.lib")
else()
    set(FF_OCCT_BREP_LIB "${SMLIB_ROOT}/lib/libOCCT_BREP_IMPORT.a")
    set(FF_USD_SENTINEL "${SMLIB_ROOT}/extraLibs_lib/libusd_usd.so")
endif()

if(EXISTS "${FF_OCCT_BREP_LIB}" AND EXISTS "${FF_USD_SENTINEL}")
    target_compile_definitions(freeFOAMCad PRIVATE FREEFOAM_WITH_OCCT_BREP_IMPORT=1)
    target_link_directories(freeFOAMCad PRIVATE "${SMLIB_ROOT}/extraLibs_lib")
    set(USD_LINK_LIST "")
    foreach(ulib IN LISTS FF_REQUIRED_USD_LIBS)
        if(EXISTS "${SMLIB_ROOT}/extraLibs_lib/${ulib}.lib" OR EXISTS "${SMLIB_ROOT}/extraLibs_lib/lib${ulib}.so")
            list(APPEND USD_LINK_LIST "${ulib}")
        endif()
    endforeach()
    target_link_libraries(freeFOAMCad PRIVATE
        OCCT_BREP_IMPORT
        BREP_STAGING
        BREP_USD_DATA
        BREP_SM_USD
        USD_BREP_UTILS
        ${USD_LINK_LIST}
    )
endif()
ffApplyCommonOptions(freeFOAMCad)

add_library(freeFOAMVtk SHARED
    vtk/vtkMeshBridge.cpp
)
target_compile_definitions(freeFOAMVtk PRIVATE FREEFOAM_VTK_EXPORTS)
target_include_directories(freeFOAMVtk PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/vtk"
)
target_include_directories(freeFOAMVtk PRIVATE
    "${EIGEN3_ROOT}"
)
target_link_libraries(freeFOAMVtk PRIVATE freeFOAMCore)

find_package(OpenMP QUIET)
if(OpenMP_CXX_FOUND)
    message(STATUS "Enabling OpenMP for freeFOAMVtk")
    target_compile_definitions(freeFOAMVtk PRIVATE FREEFOAM_WITH_OPENMP=1)
    target_link_libraries(freeFOAMVtk PRIVATE OpenMP::OpenMP_CXX)
endif()

find_package(VTK QUIET COMPONENTS
    CommonCore
    CommonDataModel
    CommonExecutionModel
    FiltersCore
    FiltersGeneral
    FiltersGeometry
    FiltersExtraction
    FiltersVerdict
    FiltersModeling
    IOGeometry
    IOLegacy
    IOXML
    OPTIONAL_COMPONENTS
    IOParallel
    IOFLUENTCFF
    IOCGNSReader
)

if(VTK_FOUND)
    message(STATUS "Enabling VTK Minimal Data-Only (${VTK_VERSION})")
    target_compile_definitions(freeFOAMVtk PRIVATE FREEFOAM_WITH_VTK=1)
    set(FF_VTK_LIBS
        VTK::CommonCore
        VTK::CommonDataModel
        VTK::CommonExecutionModel
        VTK::FiltersCore
        VTK::FiltersGeneral
        VTK::FiltersGeometry
        VTK::FiltersExtraction
        VTK::FiltersVerdict
        VTK::FiltersModeling
        VTK::IOGeometry
        VTK::IOLegacy
        VTK::IOXML
    )
    if(TARGET VTK::IOParallel)
        target_compile_definitions(freeFOAMVtk PRIVATE FREEFOAM_WITH_VTK_PARALLEL=1)
        list(APPEND FF_VTK_LIBS VTK::IOParallel)
    endif()
    if(TARGET VTK::IOFLUENTCFF)
        target_compile_definitions(freeFOAMVtk PRIVATE FREEFOAM_WITH_VTK_FLUENTCFF=1)
        list(APPEND FF_VTK_LIBS VTK::IOFLUENTCFF)
    endif()
    if(TARGET VTK::IOCGNSReader)
        target_compile_definitions(freeFOAMVtk PRIVATE FREEFOAM_WITH_VTK_CGNS=1)
        list(APPEND FF_VTK_LIBS VTK::IOCGNSReader)
    endif()
    target_link_libraries(freeFOAMVtk PRIVATE ${FF_VTK_LIBS})
    vtk_module_autoinit(TARGETS freeFOAMVtk MODULES ${FF_VTK_LIBS})
endif()
ffApplyCommonOptions(freeFOAMVtk)

add_library(freeFOAMCompute SHARED
    compute/computeServer.cpp
    compute/wslConpty.cpp
    compute/jobRunner.cpp
    compute/foamDictAgent.cpp
    compute/dictSpanPatcher.cpp
    compute/mesherDictWriter.cpp
    compute/caseMesher.cpp
)
target_compile_definitions(freeFOAMCompute PRIVATE FREEFOAM_COMPUTE_EXPORTS)
target_include_directories(freeFOAMCompute PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/compute"
)
target_include_directories(freeFOAMCompute PRIVATE
    "${EIGEN3_ROOT}"
)
target_link_libraries(freeFOAMCompute PRIVATE freeFOAMCore)
if(ZSTD_LIBRARY)
    target_compile_definitions(freeFOAMCompute PRIVATE FREEFOAM_WITH_ZSTD=1)
    target_include_directories(freeFOAMCompute PRIVATE "${ZSTD_INCLUDE_DIR}")
    target_link_libraries(freeFOAMCompute PRIVATE "${ZSTD_LIBRARY}")
endif()
if(WIN32)
    target_link_libraries(freeFOAMCompute PRIVATE ws2_32 bcrypt)
else()
    find_package(Threads REQUIRED)
    target_link_libraries(freeFOAMCompute PRIVATE Threads::Threads)
endif()
ffApplyCommonOptions(freeFOAMCompute)

add_library(freeFOAMEngineHost SHARED
    host/engineHost.cpp
)
target_compile_definitions(freeFOAMEngineHost PRIVATE FREEFOAM_HOST_EXPORTS)
target_include_directories(freeFOAMEngineHost PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/host"
)
target_link_libraries(freeFOAMEngineHost PRIVATE freeFOAMCore freeFOAMCad freeFOAMVtk)
if(WIN32)
    target_link_libraries(freeFOAMEngineHost PRIVATE ws2_32)
else()
    find_package(Threads REQUIRED)
    target_link_libraries(freeFOAMEngineHost PRIVATE Threads::Threads)
endif()
ffApplyCommonOptions(freeFOAMEngineHost)

if(WIN32)
    add_executable(freeFOAMEngine main.cpp host/engineTrayUi.cpp)
    target_include_directories(freeFOAMEngine PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/core" "${CMAKE_CURRENT_SOURCE_DIR}/host")
    target_link_libraries(freeFOAMEngine PRIVATE comctl32 dwmapi shell32 iphlpapi ws2_32 ole32 gdi32 user32 advapi32)
else()
    add_executable(freeFOAMEngine main.cpp)
    target_include_directories(freeFOAMEngine PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/core")
    target_link_libraries(freeFOAMEngine PRIVATE ${CMAKE_DL_LIBS})
endif()
add_dependencies(freeFOAMEngine freeFOAMCore freeFOAMOcct freeFOAMCad freeFOAMVtk freeFOAMCompute freeFOAMEngineHost)
ffApplyCommonOptions(freeFOAMEngine)

if(WIN32)
    add_custom_command(TARGET freeFOAMEngine POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E make_directory "$<TARGET_FILE_DIR:freeFOAMEngine>/thirdParty"
    )
    if(OCCT_BIN_DIR AND EXISTS "${OCCT_BIN_DIR}")
        set(FF_REQUIRED_OCCT_DLLS
            TKBO.dll TKBool.dll TKBRep.dll TKCAF.dll TKCDF.dll
            TKDE.dll TKDEIGES.dll TKDESTEP.dll TKernel.dll TKG2d.dll
            TKG3d.dll TKGeomAlgo.dll TKGeomBase.dll TKHLR.dll TKLCAF.dll
            TKMath.dll TKMesh.dll TKPrim.dll TKService.dll TKShHealing.dll
            TKTopAlgo.dll TKV3d.dll TKVCAF.dll TKXCAF.dll TKXSBase.dll
        )
        foreach(dllName IN LISTS FF_REQUIRED_OCCT_DLLS)
            if(EXISTS "${OCCT_BIN_DIR}/${dllName}")
                add_custom_command(TARGET freeFOAMEngine POST_BUILD
                    COMMAND ${CMAKE_COMMAND} -E copy_if_different
                        "${OCCT_BIN_DIR}/${dllName}"
                        "$<TARGET_FILE_DIR:freeFOAMEngine>/thirdParty"
                )
            endif()
        endforeach()
    endif()
    set(FF_REQUIRED_SMLIB_DLLS
        BREP_SM_USD.dll BREP_USD_DATA.dll SM_API.dll SM_API_USD.dll
        SMLib.dll USD_BREP_UTILS.dll
    )
    set(FF_REQUIRED_EXTRA_DLLS
        python312.dll tbb12.dll zlib1.dll
        usd_ar.dll usd_arch.dll usd_gf.dll usd_js.dll usd_kind.dll
        usd_pcp.dll usd_plug.dll usd_python.dll usd_sdf.dll usd_sdr.dll
        usd_tf.dll usd_trace.dll usd_ts.dll usd_usd.dll usd_usdGeom.dll
        usd_usdShade.dll usd_usdUtils.dll usd_vt.dll usd_work.dll
    )
    foreach(dllName IN LISTS FF_REQUIRED_SMLIB_DLLS)
        if(EXISTS "${SMLIB_ROOT}/lib/${dllName}")
            add_custom_command(TARGET freeFOAMEngine POST_BUILD
                COMMAND ${CMAKE_COMMAND} -E copy_if_different
                    "${SMLIB_ROOT}/lib/${dllName}"
                    "$<TARGET_FILE_DIR:freeFOAMEngine>/thirdParty"
            )
        endif()
    endforeach()
    foreach(dllName IN LISTS FF_REQUIRED_EXTRA_DLLS)
        if(EXISTS "${SMLIB_ROOT}/extraLibs/${dllName}")
            add_custom_command(TARGET freeFOAMEngine POST_BUILD
                COMMAND ${CMAKE_COMMAND} -E copy_if_different
                    "${SMLIB_ROOT}/extraLibs/${dllName}"
                    "$<TARGET_FILE_DIR:freeFOAMEngine>/thirdParty"
            )
        endif()
    endforeach()
endif()

if(EXISTS "${SMLIB_ROOT}/omniSolid/resources")
    add_custom_command(TARGET freeFOAMEngine POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_directory
            "${SMLIB_ROOT}/omniSolid/resources"
            "$<TARGET_FILE_DIR:freeFOAMEngine>/thirdParty/omniSolid/resources"
    )
endif()

if(EXISTS "${SMLIB_ROOT}/extraLibs/usd")
    add_custom_command(TARGET freeFOAMEngine POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_directory
            "${SMLIB_ROOT}/extraLibs/usd"
            "$<TARGET_FILE_DIR:freeFOAMEngine>/thirdParty/usd"
    )
endif()
