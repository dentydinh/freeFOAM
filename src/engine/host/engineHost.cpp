#include "ffExport.hpp"
#include "cadRpcCodec.hpp"
#include "cadmEncoder.hpp"
#define FF_NEED_EXE_DIR
#include "engineCommon.hpp"
#include "httpServer.hpp"
#include "smlibSession.hpp"
#include "vtkMeshBridge.hpp"

#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <iterator>
#include <mutex>
#include <unordered_map>
#include <sstream>
#include <string>
#include <thread>

#ifdef _WIN32
#include <windows.h>
#include <shellapi.h>
#else
#include <csignal>
#include <dlfcn.h>
#include <unistd.h>
#endif

namespace fs = std::filesystem;

static bool startComputeDll(const std::string& host, uint16_t port) {
    if (port == 0) return true;
    using ComputeStartFn = int (*)(const char*, uint16_t);
    const fs::path exeDir = ff::resolveExecutableDir();
#ifdef _WIN32
    const fs::path dllPath = exeDir / "freeFOAMCompute.dll";
    HMODULE mod = LoadLibraryW(dllPath.wstring().c_str());
    if (!mod) {
        std::cerr << "[freeFOAMEngine] LoadLibraryW failed for " << ff::pathToUtf8(dllPath)
                  << " (err=" << GetLastError() << ")\n";
        return false;
    }
    auto fn = reinterpret_cast<ComputeStartFn>(GetProcAddress(mod, "freeFOAMComputeStart"));
    if (!fn) {
        std::cerr << "[freeFOAMEngine] Missing freeFOAMComputeStart in " << ff::pathToUtf8(dllPath) << "\n";
        return false;
    }
    return fn(host.c_str(), port) == 0;
#else
    const fs::path soPath = exeDir / "libfreeFOAMCompute.so";
    void* mod = dlopen(soPath.c_str(), RTLD_NOW | RTLD_GLOBAL);
    if (!mod) {
        std::cerr << "[freeFOAMEngine] dlopen failed for " << ff::pathToUtf8(soPath) << "\n";
        return false;
    }
    auto fn = reinterpret_cast<ComputeStartFn>(dlsym(mod, "freeFOAMComputeStart"));
    if (!fn) {
        std::cerr << "[freeFOAMEngine] Missing freeFOAMComputeStart in " << ff::pathToUtf8(soPath) << "\n";
        return false;
    }
    return fn(host.c_str(), port) == 0;
#endif
}

static bool isParentAlive(uint32_t pid) {
    if (pid == 0) return true;
#ifdef _WIN32
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, static_cast<DWORD>(pid));
    if (!h) return false;
    DWORD code = 0;
    const BOOL ok = GetExitCodeProcess(h, &code);
    CloseHandle(h);
    return ok && code == STILL_ACTIVE;
#else
    return ::kill(static_cast<pid_t>(pid), 0) == 0;
#endif
}

static void startParentWatchdog(uint32_t parentPid) {
    if (parentPid == 0) return;
    std::thread([parentPid]() {
        while (true) {
            std::this_thread::sleep_for(std::chrono::seconds(2));
            if (!isParentAlive(parentPid)) {
                std::_Exit(0);
            }
        }
    }).detach();
}

static fs::path uploadStagingDir() {
    std::error_code ec;
    fs::path dir = fs::temp_directory_path(ec) / "freeFOAMEngineUploads";
    fs::create_directories(dir, ec);
    return dir;
}

static fs::path defaultEngineCacheDir() {
#ifdef _WIN32
    if (const char* v = std::getenv("LOCALAPPDATA"); v && *v) {
        return fs::path(v) / "freeFOAM" / "engineCache";
    }
#else
    if (const char* v = std::getenv("XDG_CACHE_HOME"); v && *v) {
        return fs::path(v) / "freeFOAM" / "engineCache";
    }
    if (const char* h = std::getenv("HOME"); h && *h) {
        return fs::path(h) / ".cache" / "freeFOAM" / "engineCache";
    }
#endif
    std::error_code ec;
    return fs::temp_directory_path(ec) / "freeFOAMEngineCache";
}

static bool isCacheDirWritable(const fs::path& dir) {
    if (dir.empty()) {
        return false;
    }
    static std::mutex cacheMu;
    static std::unordered_map<std::string, bool> cacheResults;
    const std::string key = ff::pathToUtf8(dir);
    {
        std::lock_guard<std::mutex> lk(cacheMu);
        auto it = cacheResults.find(key);
        if (it != cacheResults.end()) return it->second;
    }
    std::error_code ec;
    fs::path brep = dir / "brep";
    fs::create_directories(brep, ec);
    bool ok = false;
    if (!ec && fs::is_directory(brep, ec)) {
        fs::path probe = brep / ".ffWriteProbe";
        {
            std::ofstream ofs(probe, std::ios::binary | std::ios::trunc);
            if (ofs.is_open()) {
                ofs.write("ok", 2);
                ofs.flush();
                ok = ofs.good();
            }
        }
        fs::remove(probe, ec);
    }
    {
        std::lock_guard<std::mutex> lk(cacheMu);
        cacheResults[key] = ok;
    }
    return ok;
}

static std::string resolveEngineCacheDir(const std::string& requested, const fs::path& fallbackDir) {
    if (requested.empty()) {
        return std::string();
    }
    if (isCacheDirWritable(ff::pathFromUtf8(requested))) {
        return requested;
    }
    if (isCacheDirWritable(fallbackDir)) {
        return ff::pathToUtf8(fallbackDir);
    }
    std::error_code ec;
    fs::path tmpDir = fs::temp_directory_path(ec) / "freeFOAMEngineCache";
    fs::create_directories(tmpDir / "brep", ec);
    return ff::pathToUtf8(tmpDir);
}

static bool saveUploadedPayload(
    const std::string& rawName,
    const std::string& payload,
    std::string& outPath,
    std::string& err
) {
    if (payload.empty()) {
        err = "empty upload payload";
        return false;
    }
    std::string safe = ff::pathToUtf8(ff::pathFromUtf8(rawName.empty() ? "upload.bin" : rawName).filename());
    for (char& c : safe) {
        if (c == '/' || c == '\\' || c == ':' || c == '*' || c == '?' || c == '"' || c == '<' || c == '>' || c == '|') {
            c = '_';
        }
    }
    const auto ts = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now().time_since_epoch()
    ).count();
    fs::path dst = uploadStagingDir() / ff::pathFromUtf8(std::to_string(ts) + "_" + safe);
    std::ofstream ofs(dst, std::ios::binary);
    if (!ofs) {
        err = "failed to write upload staging file";
        return false;
    }
    ofs.write(payload.data(), static_cast<std::streamsize>(payload.size()));
    outPath = ff::pathToUtf8(dst);
    return true;
}

static std::unique_ptr<ff::engine::MeshLoadStatsFbT> packMeshStats(const ff::MeshLoadStats& st) {
    auto out = std::make_unique<ff::engine::MeshLoadStatsFbT>();
    out->loaded = st.loaded;
    out->decomposed = st.decomposed;
    out->processorCount = st.processorCount;
    out->numCells = st.numCells;
    out->numPoints = st.numPoints;
    out->numFaces = st.numFaces;
    out->format = st.format;
    out->sourcePath = st.sourcePath;
    out->patches = st.patches;
    out->patchDetails.reserve(st.patchDetails.size());
    for (const auto& pd : st.patchDetails) {
        auto item = std::make_unique<ff::engine::MeshPatchStatsFbT>();
        item->name = pd.name;
        item->patchType = pd.patchType;
        item->nFaces = pd.nFaces;
        item->areaM2 = pd.areaM2;
        out->patchDetails.push_back(std::move(item));
    }
    out->bboxMin = std::make_unique<ff::engine::Vec3f>(st.bboxMin[0], st.bboxMin[1], st.bboxMin[2]);
    out->bboxMax = std::make_unique<ff::engine::Vec3f>(st.bboxMax[0], st.bboxMax[1], st.bboxMax[2]);
    return out;
}

static std::unique_ptr<ff::engine::QualityStatsFbT> packQualityStats(const ff::QualityStats& qs) {
    auto out = std::make_unique<ff::engine::QualityStatsFbT>();
    out->metric = qs.metric;
    out->minVal = qs.minVal;
    out->maxVal = qs.maxVal;
    out->avgVal = qs.avgVal;
    out->badCells = qs.badCells;
    out->totalCells = qs.totalCells;
    out->histogram.assign(qs.histogram.begin(), qs.histogram.end());
    return out;
}

static ff::engine::EngineRpcResponseT buildHealthResp(
    const ff::SmlibSession& cadSession,
    const ff::VtkMeshSession& meshSession
) {
    const auto s = cadSession.summary();
    const auto ms = meshSession.stats();
    ff::engine::EngineRpcResponseT r;
    r.ok = true;
    r.httpStatus = 200;
    r.vtkEnabled = ff::VtkMeshSession::isVtkEnabled();
    r.vtkParallel = ff::VtkMeshSession::hasParallelOpenfoam();
    r.smpThreads = meshSession.currentThreads();
    r.maxThreads = meshSession.maxThreads();
    r.idleUnloadMin = meshSession.idleUnloadMinutes();
    r.hasGeometry = s.hasGeometry;
    r.hasMesh = ms.loaded;
    r.meshCells = ms.numCells;
    r.source = s.sourceName;
    r.sourceHash = s.sourceHash;
    r.chainHash = s.chainHash;
    r.numFaces = s.numFaces;
    r.numTris = s.numTris;
    r.numEdges = s.numEdges;
    return r;
}

extern "C" FF_HOST_API int freeFOAMEngineMain(int argc, char** argv) {
    std::string host = "127.0.0.1";
    uint16_t port = 12346;
    uint16_t computePort = 12345;
    bool computeOnly = false;
    bool disableCompute = false;
    int initialThreads = 0;
    int maxThreads = 0;
    int idleUnloadMin = 30;
    uint32_t parentPid = 0;
    std::string authToken;
    fs::path engineCacheDir = defaultEngineCacheDir();

    if (const char* envTok = std::getenv("FREEFOAM_ENGINE_TOKEN"); envTok && *envTok) {
        authToken = envTok;
    }

    for (int i = 1; i < argc; ++i) {
        std::string arg = argv[i];
        if (arg == "--compute-only") {
            computeOnly = true;
        } else if (arg == "--no-compute") {
            disableCompute = true;
        } else if (i + 1 < argc) {
            if (arg == "--host") host = argv[++i];
            else if (arg == "--port") port = static_cast<uint16_t>(std::stoi(argv[++i]));
            else if (arg == "--compute-port") computePort = static_cast<uint16_t>(std::stoi(argv[++i]));
            else if (arg == "--threads") initialThreads = std::stoi(argv[++i]);
            else if (arg == "--max-threads") maxThreads = std::stoi(argv[++i]);
            else if (arg == "--idle-unload-min") idleUnloadMin = std::stoi(argv[++i]);
            else if (arg == "--token") authToken = argv[++i];
            else if (arg == "--cache-dir") engineCacheDir = ff::pathFromUtf8(argv[++i]);
            else if (arg == "--parent-pid") parentPid = static_cast<uint32_t>(std::stoul(argv[++i]));
        }
    }

    startParentWatchdog(parentPid);

    if (!disableCompute && computePort > 0) {
        startComputeDll(host, computePort);
    }

    if (computeOnly) {
        while (true) {
            std::this_thread::sleep_for(std::chrono::seconds(60));
        }
    }

    ff::SmlibSession cadSession;
    ff::VtkMeshSession meshSession(initialThreads, maxThreads, idleUnloadMin);
    ff::MiniHttpServer server;

    bool ok = server.serve(host, port, authToken, [&](const ff::HttpRequest& req) -> ff::HttpResponse {
        if (req.method == "GET" && req.path == "/api/health") {
            auto r = buildHealthResp(cadSession, meshSession);
            return ff::HttpResponse::binary(ff::encodeEngineRpcResponse(r));
        }

        if (req.method == "POST" && req.path == "/api/engine/rpc") {
            ff::engine::EngineRpcRequestT eReq;
            ff::engine::EngineRpcResponseT eResp;
            std::string decErr;
            if (!ff::decodeEngineRpcRequest(
                    reinterpret_cast<const uint8_t*>(req.body.data()),
                    req.body.size(),
                    eReq,
                    decErr)) {
                eResp.ok = false;
                eResp.httpStatus = 400;
                eResp.errorMsg = decErr;
                return ff::HttpResponse::binary(ff::encodeEngineRpcResponse(eResp));
            }

            switch (eReq.kind) {
                case ff::engine::EngineRpcKind::Health:
                    eResp = buildHealthResp(cadSession, meshSession);
                    break;
                case ff::engine::EngineRpcKind::Config:
                    if (eReq.threads > 0) meshSession.setThreads(eReq.threads);
                    if (eReq.idleUnloadMin >= 0) meshSession.setIdleUnloadMinutes(eReq.idleUnloadMin);
                    eResp = buildHealthResp(cadSession, meshSession);
                    break;
                case ff::engine::EngineRpcKind::MeshLoad: {
                    if (eReq.path.empty()) {
                        eResp.ok = false;
                        eResp.httpStatus = 400;
                        eResp.errorMsg = "missing path";
                        break;
                    }
                    ff::MeshLoadStats st;
                    std::string err;
                    if (!meshSession.loadMesh(eReq.path, eReq.caseType, eResp.cadmBytes, st, err)) {
                        eResp.ok = false;
                        eResp.httpStatus = 422;
                        eResp.errorMsg = err;
                        break;
                    }
                    eResp.ok = true;
                    eResp.httpStatus = 200;
                    eResp.meshStats = packMeshStats(st);
                    break;
                }
                case ff::engine::EngineRpcKind::MeshSlice: {
                    std::vector<ff::SectionPlaneInput> planes;
                    if (!eReq.planes.empty()) {
                        planes.reserve(eReq.planes.size());
                        for (const auto& p : eReq.planes) {
                            if (!p) continue;
                            ff::SectionPlaneInput sp;
                            if (p->origin) sp.origin = {p->origin->x(), p->origin->y(), p->origin->z()};
                            if (p->normal) sp.normal = {p->normal->x(), p->normal->y(), p->normal->z()};
                            sp.flip = p->flip;
                            planes.push_back(sp);
                        }
                    } else {
                        ff::SectionPlaneInput sp;
                        if (eReq.origin) sp.origin = {eReq.origin->x(), eReq.origin->y(), eReq.origin->z()};
                        if (eReq.normal) sp.normal = {eReq.normal->x(), eReq.normal->y(), eReq.normal->z()};
                        sp.flip = eReq.flip;
                        planes.push_back(sp);
                    }
                    bool skippedStale = false;
                    std::string err;
                    if (!meshSession.planarSlice(planes, eReq.sliceGen, eReq.lod, eReq.scalar, eResp.cadmBytes, skippedStale, err)) {
                        eResp.ok = false;
                        eResp.httpStatus = 422;
                        eResp.errorMsg = err;
                        break;
                    }
                    eResp.ok = true;
                    eResp.httpStatus = skippedStale ? 204 : 200;
                    eResp.skippedStale = skippedStale;
                    eResp.sliceGen = eReq.sliceGen;
                    eResp.sliceLod = eReq.lod;
                    break;
                }
                case ff::engine::EngineRpcKind::MeshCrinkleSlice: {
                    std::vector<ff::SectionPlaneInput> planes;
                    if (!eReq.planes.empty()) {
                        planes.reserve(eReq.planes.size());
                        for (const auto& p : eReq.planes) {
                            if (!p) continue;
                            ff::SectionPlaneInput sp;
                            if (p->origin) sp.origin = {p->origin->x(), p->origin->y(), p->origin->z()};
                            if (p->normal) sp.normal = {p->normal->x(), p->normal->y(), p->normal->z()};
                            sp.flip = p->flip;
                            planes.push_back(sp);
                        }
                    } else {
                        ff::SectionPlaneInput sp;
                        if (eReq.origin) sp.origin = {eReq.origin->x(), eReq.origin->y(), eReq.origin->z()};
                        if (eReq.normal) sp.normal = {eReq.normal->x(), eReq.normal->y(), eReq.normal->z()};
                        sp.flip = eReq.flip;
                        planes.push_back(sp);
                    }
                    bool skippedStale = false;
                    std::string err;
                    if (!meshSession.crinkleSlice(planes, eReq.sliceGen, eResp.cadmBytes, skippedStale, err)) {
                        eResp.ok = false;
                        eResp.httpStatus = 422;
                        eResp.errorMsg = err;
                        break;
                    }
                    eResp.ok = true;
                    eResp.httpStatus = skippedStale ? 204 : 200;
                    eResp.skippedStale = skippedStale;
                    eResp.sliceGen = eReq.sliceGen;
                    break;
                }
                case ff::engine::EngineRpcKind::MeshQuality: {
                    ff::QualityStats qs;
                    std::string err;
                    const std::string met = eReq.metric.empty() ? "nonOrtho" : eReq.metric;
                    if (!meshSession.computeQuality(met, eReq.threshold, eResp.cadmBytes, qs, err)) {
                        eResp.ok = false;
                        eResp.httpStatus = 422;
                        eResp.errorMsg = err;
                        break;
                    }
                    eResp.ok = true;
                    eResp.httpStatus = 200;
                    eResp.qualityStats = packQualityStats(qs);
                    break;
                }
                case ff::engine::EngineRpcKind::ClearCache: {
                    namespace fs = std::filesystem;
                    cadSession.clearMemoryCache();
                    std::error_code ec;
                    const fs::path baseDir = ff::pathFromUtf8(eReq.path);
                    if (eReq.path.empty() || !fs::exists(baseDir, ec)) {
                        eResp.ok = true;
                        eResp.httpStatus = 200;
                        break;
                    }
                    for (const char* sub : {"brep", "smb", "cadm"}) {
                        const fs::path p = baseDir / sub;
                        if (fs::exists(p, ec)) {
#ifdef _WIN32
                            std::wstring w = p.wstring();
                            w.push_back(L'\0');
                            w.push_back(L'\0');
                            SHFILEOPSTRUCTW op{};
                            op.wFunc = FO_DELETE;
                            op.pFrom = w.c_str();
                            op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI;
                            SHFileOperationW(&op);
#else
                            fs::remove_all(p, ec);
#endif
                        }
                        fs::create_directories(p, ec);
                    }
                    eResp.ok = true;
                    eResp.httpStatus = 200;
                    break;
                }
                case ff::engine::EngineRpcKind::MeshUnload:
                    meshSession.unload();
                    eResp.ok = true;
                    eResp.httpStatus = 200;
                    break;
            }
            return ff::HttpResponse::binary(ff::encodeEngineRpcResponse(eResp));
        }

        if (req.method == "POST" && (req.path == "/api/cad/upload" || req.path == "/api/mesh/upload")) {
            ff::engine::EngineRpcResponseT eResp;
            std::string savedPath, err;
            if (!saveUploadedPayload(req.header("x-file-name"), req.body, savedPath, err)) {
                eResp.ok = false;
                eResp.httpStatus = 400;
                eResp.errorMsg = err;
            } else {
                eResp.ok = true;
                eResp.httpStatus = 200;
                eResp.savedPath = savedPath;
            }
            return ff::HttpResponse::binary(ff::encodeEngineRpcResponse(eResp));
        }

        if (req.method == "GET" && req.path == "/api/cad/current.cadm") {
            auto bytes = cadSession.currentCadm();
            if (bytes.empty()) {
                return ff::HttpResponse::text(404, "Not Found", "No active geometry");
            }
            return ff::HttpResponse::binary(std::move(bytes));
        }

        if (req.method == "POST" && req.path == "/api/cad/rpc") {
            ff::cad::CadRpcRequestT rpcReq;
            ff::cad::CadRpcResponseT rpcResp;
            std::string decErr;
            if (!ff::decodeCadRpcRequest(
                    reinterpret_cast<const uint8_t*>(req.body.data()),
                    req.body.size(),
                    rpcReq,
                    decErr)) {
                rpcResp.ok = false;
                rpcResp.httpStatus = 400;
                rpcResp.errorMsg = decErr;
                return ff::HttpResponse::binary(ff::encodeCadRpcResponse(rpcResp));
            }
            const std::string cacheDir = resolveEngineCacheDir(rpcReq.cacheDir, engineCacheDir);
            cadSession.handleRpc(rpcReq, cacheDir, rpcResp);
            return ff::HttpResponse::binary(ff::encodeCadRpcResponse(rpcResp));
        }

        return ff::HttpResponse::text(404, "Not Found", "Not Found");
    });
    return ok ? 0 : 1;
}
