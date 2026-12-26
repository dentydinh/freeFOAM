#define FF_NEED_EXE_DIR
#include "engineCommon.hpp"
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <iostream>
#include <iterator>
#include <string>

#ifdef _WIN32
#include "engineTrayUi.hpp"
#include <windows.h>
#else
#include <dlfcn.h>
#include <unistd.h>
#endif

namespace fs = std::filesystem;

using EntryFn = int (*)(int, char**);

static void configurePluginEnv(const fs::path& thirdPartyDir) {
    if (const char* existing = std::getenv("OMNISOLID_PLUGIN_PATH"); !existing || !*existing) {
        std::error_code ec;
        fs::path omniRes = thirdPartyDir / "omniSolid" / "resources";
        if (fs::exists(omniRes, ec)) {
#ifdef _WIN32
            _putenv_s("OMNISOLID_PLUGIN_PATH", omniRes.string().c_str());
#else
            setenv("OMNISOLID_PLUGIN_PATH", omniRes.string().c_str(), 1);
#endif
        }
    }
}

static bool hasWorkerFlag(int argc, char** argv) {
    for (int i = 1; i < argc; ++i) {
        if (std::strcmp(argv[i], "--worker") == 0) {
            return true;
        }
    }
    return false;
}

int main(int argc, char** argv) {
    const fs::path exeDir = ff::resolveExecutableDir(argc > 0 ? argv[0] : ".");
    const fs::path thirdPartyDir = exeDir / "thirdParty";
    configurePluginEnv(thirdPartyDir);

#ifdef _WIN32
    if (argc == 1) {
        FreeConsole();
        wchar_t exeBuf[MAX_PATH] = {};
        GetModuleFileNameW(nullptr, exeBuf, MAX_PATH);
        return ff::runEngineManagerTrayUi(fs::path(exeBuf));
    }
#endif

    const bool workerMode = hasWorkerFlag(argc, argv);
#ifdef _WIN32
    SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    std::error_code ec;
    if (fs::is_directory(thirdPartyDir, ec)) {
        AddDllDirectory(thirdPartyDir.wstring().c_str());
    }
    const fs::path dllPath = exeDir / (workerMode ? "freeFOAMMeshing.dll" : "freeFOAMEngineHost.dll");
    const char* symName = workerMode ? "freeFOAMMeshingWorkerMain" : "freeFOAMEngineMain";
    HMODULE mod = LoadLibraryW(dllPath.wstring().c_str());
    if (!mod) {
        std::cerr << "[freeFOAMEngine] LoadLibraryW failed for " << dllPath.string()
                  << " (err=" << GetLastError() << ")\n";
        return 1;
    }
    auto entry = reinterpret_cast<EntryFn>(GetProcAddress(mod, symName));
    if (!entry) {
        std::cerr << "[freeFOAMEngine] Missing symbol " << symName << " in " << dllPath.string() << "\n";
        return 1;
    }
    return entry(argc, argv);
#else
    const fs::path soPath = exeDir / (workerMode ? "libfreeFOAMMeshing.so" : "libfreeFOAMEngineHost.so");
    const char* symName = workerMode ? "freeFOAMMeshingWorkerMain" : "freeFOAMEngineMain";
    void* mod = dlopen(soPath.c_str(), RTLD_NOW | RTLD_GLOBAL);
    if (!mod) {
        std::cerr << "[freeFOAMEngine] dlopen failed for " << soPath.string()
                  << ": " << (dlerror() ? dlerror() : "unknown") << "\n";
        return 1;
    }
    auto entry = reinterpret_cast<EntryFn>(dlsym(mod, symName));
    if (!entry) {
        std::cerr << "[freeFOAMEngine] Missing symbol " << symName << " in " << soPath.string() << "\n";
        return 1;
    }
    return entry(argc, argv);
#endif
}
