#!/usr/bin/env bash
set -euo pipefail

VTK_SOURCE="${1:-$HOME/VTK-9.4.2}"
BUILD_DIR="${2:-$HOME/VTK-9.4.2-minimal-build}"
INSTALL_DIR="${3:-$HOME/VTK-9.4.2-minimal}"
JOBS="${JOBS:-$(nproc)}"
FLUENT_CFF="${FLUENT_CFF:-YES}"
CGNS="${CGNS:-YES}"

GEN_ARGS=()
if command -v ninja >/dev/null 2>&1; then
    GEN_ARGS=(-G Ninja)
fi

cmake "${GEN_ARGS[@]}" \
    -S "$VTK_SOURCE" \
    -B "$BUILD_DIR" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$INSTALL_DIR" \
    -DBUILD_SHARED_LIBS=OFF \
    -DCMAKE_C_FLAGS_RELEASE="-O3 -DNDEBUG -ffunction-sections -fdata-sections" \
    -DCMAKE_CXX_FLAGS_RELEASE="-O3 -DNDEBUG -ffunction-sections -fdata-sections" \
    -DVTK_BUILD_TESTING=OFF \
    -DVTK_BUILD_EXAMPLES=OFF \
    -DVTK_WRAP_PYTHON=OFF \
    -DVTK_WRAP_JAVA=OFF \
    -DVTK_LEGACY_REMOVE=ON \
    -DVTK_USE_MPI=OFF \
    -DVTK_SMP_IMPLEMENTATION_TYPE=STDThread \
    -DVTK_GROUP_ENABLE_StandAlone=DONT_WANT \
    -DVTK_GROUP_ENABLE_Rendering=DONT_WANT \
    -DVTK_GROUP_ENABLE_Views=NO \
    -DVTK_GROUP_ENABLE_Imaging=DONT_WANT \
    -DVTK_GROUP_ENABLE_Web=NO \
    -DVTK_GROUP_ENABLE_Qt=NO \
    -DVTK_MODULE_ENABLE_VTK_RenderingOpenGL2=NO \
    -DVTK_MODULE_ENABLE_VTK_RenderingUI=NO \
    -DVTK_MODULE_ENABLE_VTK_RenderingContextOpenGL2=NO \
    -DVTK_MODULE_ENABLE_VTK_InteractionStyle=NO \
    -DVTK_MODULE_ENABLE_VTK_InteractionWidgets=NO \
    -DVTK_MODULE_DEFAULT_ENABLE=DONT_WANT \
    -DVTK_MODULE_ENABLE_VTK_CommonCore=YES \
    -DVTK_MODULE_ENABLE_VTK_CommonDataModel=YES \
    -DVTK_MODULE_ENABLE_VTK_CommonExecutionModel=YES \
    -DVTK_MODULE_ENABLE_VTK_FiltersCore=YES \
    -DVTK_MODULE_ENABLE_VTK_FiltersGeneral=YES \
    -DVTK_MODULE_ENABLE_VTK_FiltersGeometry=YES \
    -DVTK_MODULE_ENABLE_VTK_FiltersExtraction=YES \
    -DVTK_MODULE_ENABLE_VTK_FiltersVerdict=YES \
    -DVTK_MODULE_ENABLE_VTK_FiltersModeling=YES \
    -DVTK_MODULE_ENABLE_VTK_IOGeometry=YES \
    -DVTK_MODULE_ENABLE_VTK_IOParallel=YES \
    -DVTK_MODULE_ENABLE_VTK_IOLegacy=YES \
    -DVTK_MODULE_ENABLE_VTK_IOXML=YES \
    -DVTK_MODULE_ENABLE_VTK_IOFLUENTCFF="$FLUENT_CFF" \
    -DVTK_MODULE_ENABLE_VTK_IOCGNSReader="$CGNS"

cmake --build "$BUILD_DIR" --parallel "$JOBS"
cmake --install "$BUILD_DIR"
echo "Done. Pass -DVTK_DIR=$INSTALL_DIR/lib/cmake/vtk-9.4 to freeFOAM-engine."
