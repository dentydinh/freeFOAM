#pragma once

#ifdef _WIN32
#define FF_DLL_EXPORT __declspec(dllexport)
#define FF_DLL_IMPORT __declspec(dllimport)
#else
#define FF_DLL_EXPORT __attribute__((visibility("default")))
#define FF_DLL_IMPORT __attribute__((visibility("default")))
#endif

#ifdef FREEFOAM_CORE_EXPORTS
#define FF_CORE_API FF_DLL_EXPORT
#else
#define FF_CORE_API FF_DLL_IMPORT
#endif

#ifdef FREEFOAM_OCCT_EXPORTS
#define FF_OCCT_API FF_DLL_EXPORT
#else
#define FF_OCCT_API FF_DLL_IMPORT
#endif

#ifdef FREEFOAM_CAD_EXPORTS
#define FF_CAD_API FF_DLL_EXPORT
#else
#define FF_CAD_API FF_DLL_IMPORT
#endif

#ifdef FREEFOAM_VTK_EXPORTS
#define FF_VTK_API FF_DLL_EXPORT
#else
#define FF_VTK_API FF_DLL_IMPORT
#endif

#ifdef FREEFOAM_HOST_EXPORTS
#define FF_HOST_API FF_DLL_EXPORT
#else
#define FF_HOST_API FF_DLL_IMPORT
#endif

#ifdef FREEFOAM_COMPUTE_EXPORTS
#define FF_COMPUTE_API FF_DLL_EXPORT
#else
#define FF_COMPUTE_API FF_DLL_IMPORT
#endif
