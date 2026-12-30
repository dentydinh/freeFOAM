#include "smlibModelingHelpers.hpp"
#include "cadRpcCodec.hpp"
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

#ifdef FREEFOAM_WITH_OCCT_BREP_IMPORT
namespace occt {
bool ConvertOcctFileToUsd(
    const std::string& rInputOcctPath,
    const std::string& rOutputUsdPath,
    std::string& rError
);
}
#endif

namespace ff {

SmlibSession::Summary SmlibSession::Impl::summary() const {
    std::lock_guard<std::mutex> lk(mu_);
    SmlibSession::Summary s;
    s.hasGeometry = !currentCadm_.empty();
    s.sourceName = sourceName_;
    s.sourceHash = sourceHash_;
    s.chainHash = chainHash_;
    s.numFaces = lastMesh_.numFaces;
    s.numTris = lastMesh_.numTris();
    s.numEdges = lastMesh_.numEdges();
    return s;
}

std::vector<uint8_t> SmlibSession::Impl::currentCadm() const {
    std::lock_guard<std::mutex> lk(mu_);
    return currentCadm_;
}

void SmlibSession::Impl::clearMemoryCache() {
    std::lock_guard<std::mutex> lk(mu_);
    ramCache_.clear();
    ramCacheOrder_.clear();
    cacheKeyByHash8_.clear();
}

namespace {


std::wstring utf8ToWide(const std::string& s) {
    if (s.empty()) return std::wstring();
#ifdef _WIN32
    const int needed = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
    if (needed <= 0) return std::wstring(s.begin(), s.end());
    std::wstring out(static_cast<size_t>(needed), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), out.data(), needed);
    return out;
#else
    return std::wstring(s.begin(), s.end());
#endif
}

}

bool buildPolyBrepFromCadm(const CadmMeshData& mesh, std::unique_ptr<SmPolyBrep>& outPoly) {
    outPoly.reset();
    const size_t nTris = mesh.indices.size() / 3;
    if (nTris == 0) return false;
    SmContext* ctx = SmApiGetOrCreateContext();
    if (!ctx) return false;
    SmTriangleBag bag(static_cast<ULONG>(std::min<size_t>(std::max<size_t>(nTris, 64), 10000)));
    for (size_t t = 0; t < nTris; ++t) {
        const uint32_t i0 = mesh.indices[t * 3];
        const uint32_t i1 = mesh.indices[t * 3 + 1];
        const uint32_t i2 = mesh.indices[t * 3 + 2];
        if (static_cast<size_t>(std::max({i0, i1, i2})) * 3 + 2 >= mesh.positions.size()) continue;
        const SmPoint3d p0(mesh.positions[i0 * 3], mesh.positions[i0 * 3 + 1], mesh.positions[i0 * 3 + 2]);
        const SmPoint3d p1(mesh.positions[i1 * 3], mesh.positions[i1 * 3 + 1], mesh.positions[i1 * 3 + 2]);
        const SmPoint3d p2(mesh.positions[i2 * 3], mesh.positions[i2 * 3 + 1], mesh.positions[i2 * 3 + 2]);
        SmTriangle* rawTri = nullptr;
        bag.AddTriangle(p0, p1, p2, rawTri);
    }
    if (bag.GetNumberTriangles() == 0) return false;
    SmPolyBrep* rawPoly = nullptr;
    const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return bag.CreatePolyBrep(*ctx, rawPoly);
    });
    if (st != SM_SUCCESS || !rawPoly) return false;
    outPoly.reset(rawPoly);
    return true;
}

namespace {

long encodeRoleCode(const std::string& role) {
    if (role == "fluid") return 1;
    if (role == "enclosure") return 2;
    if (role == "surface") return 3;
    if (role == "mrf") return 4;
    if (role == "porous") return 5;
    return 0;
}

std::string decodeRoleCode(long code) {
    if (code == 1) return "fluid";
    if (code == 2) return "enclosure";
    if (code == 3) return "surface";
    if (code == 4) return "mrf";
    if (code == 5) return "porous";
    return "solid";
}

bool bodyMetaAttrMatches(const SmBrep* brep, uint32_t bodyId, const std::string& name, const std::string& role) {
    if (!brep) return true;
    SmAttribute* raw = brep->FindAttribute(SM_AI_USER_1);
    if (!raw || raw->GetNumLongElements() < 2) return false;
    const long* longs = raw->GetLongElementsAddress();
    if (!longs) return false;
    if (longs[0] != static_cast<long>(bodyId) || longs[1] != encodeRoleCode(role)) return false;
    const ULONG nChars = raw->GetNumCharacterElements();
    const char* cptr = raw->GetCharacterElementsAddress();
    if (nChars != name.size()) return false;
    return nChars == 0 || (cptr && std::string(cptr, cptr + nChars) == name);
}

void attachBodyMetaAttr(SmBrep* brep, uint32_t bodyId, const std::string& name, const std::string& role) {
    if (!brep) return;
    if (bodyMetaAttrMatches(brep, bodyId, name, role)) return;
    if (SmAttribute* prev = brep->FindAttribute(SM_AI_USER_1)) {
        brep->RemoveAttribute(prev, FALSE);
    }
    SmTArray<long> longs;
    longs.Add(static_cast<long>(bodyId));
    longs.Add(encodeRoleCode(role));
    SmTArray<double> doubles;
    SmTArray<char> chars;
    for (char c : name) {
        chars.Add(c);
    }
    const SmContext* ctx = brep->GetContext();
    if (!ctx) ctx = SmApiGetOrCreateContext();
    auto* attr = new (*ctx) SmGenericAttribute(SM_AI_USER_1, SM_AB_COPY, longs, doubles, chars);
    brep->AddAttribute(attr);
}

void readBodyMetaAttr(SmBrep* brep, size_t fallbackIndex, uint32_t& outBodyId, std::string& outName, std::string& outRole) {
    outBodyId = static_cast<uint32_t>(fallbackIndex + 1);
    outName = "Body_" + std::to_string(outBodyId);
    outRole = "solid";
    if (!brep) return;
    SmAttribute* raw = brep->FindAttribute(SM_AI_USER_1);
    if (!raw) return;
    if (raw->GetNumLongElements() >= 2) {
        const long* longs = raw->GetLongElementsAddress();
        if (longs && longs[0] > 0) {
            outBodyId = static_cast<uint32_t>(longs[0]);
        }
        if (longs) {
            outRole = decodeRoleCode(longs[1]);
        }
    }
    const ULONG nChars = raw->GetNumCharacterElements();
    const char* cptr = raw->GetCharacterElementsAddress();
    if (nChars > 0 && cptr) {
        outName.assign(cptr, cptr + nChars);
    }
}

void attachCurveMetaAttr(SmCurve* curve, uint32_t curveId, uint32_t groupId, const std::string& label) {
    if (!curve) return;
    if (SmAttribute* prev = curve->FindAttribute(SM_AI_USER_1)) {
        curve->RemoveAttribute(prev, FALSE);
    }
    SmTArray<long> longs;
    longs.Add(static_cast<long>(curveId));
    longs.Add(static_cast<long>(groupId));
    SmTArray<double> doubles;
    SmTArray<char> chars;
    for (char c : label) {
        chars.Add(c);
    }
    const SmContext* ctx = curve->GetContext();
    if (!ctx) ctx = SmApiGetOrCreateContext();
    auto* attr = new (*ctx) SmGenericAttribute(SM_AI_USER_1, SM_AB_COPY, longs, doubles, chars);
    curve->AddAttribute(attr);
}

void readCurveMetaAttr(SmCurve* curve, size_t fallbackIndex, uint32_t& outCurveId, uint32_t& outGroupId, std::string& outLabel) {
    outCurveId = static_cast<uint32_t>(fallbackIndex + 1);
    outGroupId = 1;
    outLabel = "SketchCurve";
    if (!curve) return;
    SmAttribute* raw = curve->FindAttribute(SM_AI_USER_1);
    if (!raw) return;
    if (raw->GetNumLongElements() >= 2) {
        const long* longs = raw->GetLongElementsAddress();
        if (longs && longs[0] > 0) outCurveId = static_cast<uint32_t>(longs[0]);
        if (longs && longs[1] > 0) outGroupId = static_cast<uint32_t>(longs[1]);
    }
    const ULONG nChars = raw->GetNumCharacterElements();
    const char* cptr = raw->GetCharacterElementsAddress();
    if (nChars > 0 && cptr) {
        outLabel.assign(cptr, cptr + nChars);
    }
}

long encodeSecondaryTagType(long secondaryType) {
    if (secondaryType == SM_TI_START_OF_SWEEP) return 1;
    if (secondaryType == SM_TI_END_OF_SWEEP) return 2;
    if (secondaryType == SM_TI_GENERATOR_CURVE) return 3;
    if (secondaryType == SM_TI_ORDINAL) return 4;
    if (secondaryType == SM_TI_INTERSECTION_EDGES) return 5;
    return secondaryType & 0xFFFFL;
}

Eigen::Vector3d computeFaceCentroid(SmFace* face) {
    if (!face) return Eigen::Vector3d::Zero();
    double area = 0.0;
    SmPoint3d pt(0.0, 0.0, 0.0);
    const SmApiStatus cSt = ff::seh::guardStatus([&] {
        return SmApiFaceComputeCentroid(face, 1e-3, area, pt);
    });
    if (cSt == SM_SUCCESS) {
        return sm::toEigen(pt);
    }
    const SmApiStatus iSt = ff::seh::guardStatus([&] {
        return SmApiFaceInternalPoint(face, pt);
    });
    if (iSt == SM_SUCCESS) {
        return sm::toEigen(pt);
    }
    return Eigen::Vector3d::Zero();
}

struct TopoChangeGuard {
    SmContext* ctx = nullptr;
    SmNotifyCallback* prevCb = nullptr;
    SmTArray<SmTopology*> rmList;
    SmTArray<SmTopology*> addList;
    SmTArray<SmTopology*> chgList;
    SmTArray<SmNotifyEvent> events;
    SmTopologyChangeCallback cb;

    TopoChangeGuard()
        : ctx(SmApiGetOrCreateContext())
        , cb(&rmList, &addList, &chgList, &events) {
        if (ctx) {
            prevCb = ctx->GetUserNotifyCallback();
            ctx->SetUserNotifyCallback(&cb);
        }
    }

    ~TopoChangeGuard() {
        if (ctx) {
            ctx->SetUserNotifyCallback(prevCb);
        }
    }

    TopoChangeGuard(const TopoChangeGuard&) = delete;
    TopoChangeGuard& operator=(const TopoChangeGuard&) = delete;
};

}

bool SmlibSession::Impl::handleRpc(
    const ff::cad::CadRpcRequestT& req,
    const std::string& resolvedCacheDir,
    ff::cad::CadRpcResponseT& resp
) {
    resp.ok = true;
    resp.httpStatus = 200;
    std::string err;

    const ff::cad::CadOpParamsT emptyParams;
    const ff::cad::CadOpParamsT& params = req.params ? *req.params : emptyParams;
    const ff::cad::ImportOptsT emptyImportOpts;
    const ff::cad::ImportOptsT& importOpts = req.importOpts ? *req.importOpts : emptyImportOpts;

    bool ok = false;
    uint16_t failStatus = 422;

    switch (req.kind) {
        case ff::cad::CadRpcKind::Probe:
            ok = probeFiles(req.paths, resp, err);
            failStatus = req.paths.empty() ? 400 : 422;
            break;
        case ff::cad::CadRpcKind::Import:
            ok = importFiles(req.paths, resolvedCacheDir, importOpts, resp, err);
            failStatus = req.paths.empty() ? 400 : 422;
            break;
        case ff::cad::CadRpcKind::LoadCache:
            ok = loadFromCache(resolvedCacheDir, req.chainHash, resp, err);
            failStatus = 404;
            break;
        case ff::cad::CadRpcKind::LiveOp:
            if (req.livePhase != ff::cad::LivePhase::Abort && req.opCode == ff::cad::CadOpCode::None) {
                err = "missing opCode";
                failStatus = 400;
                ok = false;
            } else {
                const auto phase = (req.livePhase == ff::cad::LivePhase::None)
                    ? ff::cad::LivePhase::Update
                    : req.livePhase;
                ok = applyLiveOperation(phase, req.opCode, params, resolvedCacheDir, resp, err);
            }
            break;
        case ff::cad::CadRpcKind::Op:
        default:
            if (req.opCode == ff::cad::CadOpCode::None) {
                err = "missing opCode";
                failStatus = 400;
                ok = false;
            } else {
                ok = applyOperation(req.opCode, params, resolvedCacheDir, resp, err);
            }
            break;
    }

    if (!ok) {
        resp.ok = false;
        resp.httpStatus = failStatus;
        resp.errorMsg = err;
    }
    return ok;
}

bool SmlibSession::Impl::loadFromCache(
    const std::string& cacheDir,
    const std::string& chainHash,
    ff::cad::CadRpcResponseT& resp,
    std::string& err
) {
    std::lock_guard<std::mutex> lk(mu_);
    clearLiveTxnLocked();
    if (chainHash.empty()) {
        err = "chainHash is required";
        return false;
    }
    auto ramIt = ramCache_.find(chainHash);
    if (ramIt != ramCache_.end()) {
        ramCacheOrder_.remove(chainHash);
        ramCacheOrder_.push_back(chainHash);
        restoreSnapshotLocked(cloneSnapshot(ramIt->second.snap));
        currentCadm_ = ramIt->second.cadmBytes;
        resp.cadmBytes = currentCadm_;
        chainHash_ = chainHash;
        resp.chainHash = chainHash_;
        if (!curves_.empty()) {
            exportSessionCurves2dToRespLocked(lastSketchPlane_, resp);
        }
        populateResponseMetaLocked(resp, "Loaded cached CAD state (RAM)");
        return true;
    }
    if (cacheDir.empty()) {
        err = "cacheDir and chainHash are required";
        return false;
    }
    const fs::path smbPath = ff::pathFromUtf8(cacheDir) / "smb" / (chainHash + ".smb");
    const fs::path cadmPath = ff::pathFromUtf8(cacheDir) / "cadm" / (chainHash + ".cadm");

    if (fs::exists(smbPath)) {
        std::vector<BodyEntry> loadedBodies;
        std::vector<CurveEntry> loadedCurves;
        if (readPartSmbFile(pathToUtf8(smbPath), loadedBodies, loadedCurves)) {
            bodies_ = std::move(loadedBodies);
            curves_ = std::move(loadedCurves);
            polyStlShells_.clear();
            activeStlPath_.clear();
            syncFaceRangesAndNextTagLocked();
        }
    } else {
        bodies_.clear();
        curves_.clear();
        polyStlShells_.clear();
        activeStlPath_.clear();
        nextBodyId_ = 1;
        nextCurveId_ = 1;
    }

    if (fs::exists(cadmPath) && readBinaryFile(cadmPath, resp.cadmBytes)) {
        currentCadm_ = resp.cadmBytes;
        chainHash_ = chainHash;
        resp.chainHash = chainHash_;
        putRamCacheLocked(chainHash_);
        if (!curves_.empty()) {
            exportSessionCurves2dToRespLocked(lastSketchPlane_, resp);
        }
        populateResponseMetaLocked(resp, "Loaded cached CAD state");
        return true;
    }

    if (!bodies_.empty() || !curves_.empty()) {
        chainHash_ = chainHash;
        if (!rebuildCadmLocked(resp.cadmBytes, err)) return false;
        writeCacheLocked(cacheDir, chainHash_, false);
        resp.chainHash = chainHash_;
        if (!curves_.empty()) {
            exportSessionCurves2dToRespLocked(lastSketchPlane_, resp);
        }
        populateResponseMetaLocked(resp, "Rebuilt CADM from cached SMB");
        return true;
    }

    err = "Cache miss for chainHash=" + chainHash;
    return false;
}

bool SmlibSession::Impl::probeFiles(
    const std::vector<std::string>& paths,
    ff::cad::CadRpcResponseT& resp,
    std::string& err
) const {
    if (paths.empty()) {
        err = "no paths provided for probe";
        return false;
    }
    const std::string ext = ff::lowerExt(paths[0]);
    uint64_t totalBytes = 0;
    std::error_code ec;
    for (const auto& p : paths) {
        if (!fs::exists(pathFromUtf8(p), ec)) {
            err = "file not found: " + p;
            return false;
        }
        totalBytes += fs::file_size(pathFromUtf8(p), ec);
    }

    auto pr = std::make_unique<ff::cad::ProbeMetaT>();
    pr->fileCount = static_cast<uint32_t>(paths.size());
    pr->fileSizeBytes = totalBytes;

    if (ext == "stl") {
        StlDiagnostics diag;
        if (!probeStlFiles(paths, diag, err)) return false;
        const Eigen::Vector3d extVec(
            static_cast<double>(diag.bboxMax[0] - diag.bboxMin[0]),
            static_cast<double>(diag.bboxMax[1] - diag.bboxMin[1]),
            static_cast<double>(diag.bboxMax[2] - diag.bboxMin[2])
        );
        const double maxExt = extVec.maxCoeff();
        pr->format = "STL";
        pr->isStl = true;
        pr->isAscii = diag.isAscii;
        pr->isMultiSolid = diag.isMultiSolid;
        pr->watertight = diag.watertight;
        pr->triCount = diag.triCount;
        pr->vertexCount = diag.vertexCount;
        pr->openEdges = diag.openEdges;
        pr->nonManifoldEdges = diag.nonManifoldEdges;
        pr->connectedShells = diag.connectedShells;
        pr->hasBbox = true;
        pr->bboxMin = std::make_unique<ff::cad::Vec3d>(diag.bboxMin[0], diag.bboxMin[1], diag.bboxMin[2]);
        pr->bboxMax = std::make_unique<ff::cad::Vec3d>(diag.bboxMax[0], diag.bboxMax[1], diag.bboxMax[2]);
        pr->detectedUnit = "unitless";
        pr->suggestedUnit = (maxExt > 100.0) ? "mm" : "m";
        pr->suggestedScale = (maxExt > 100.0) ? 0.001 : 1.0;
        pr->solidNames = diag.solidNames;
        resp.probe = std::move(pr);
        return true;
    }

    std::string fmt = "CAD";
    if (ext == "stp" || ext == "step") fmt = "STEP";
    else if (ext == "igs" || ext == "iges") fmt = "IGES";
    else if (ext == "brep") fmt = "BREP";
    else if (ext == "smb") fmt = "SMB";
    else if (ext == "usd" || ext == "usda" || ext == "usdc") fmt = "USD";

    const std::string det = (fmt == "STEP" || fmt == "IGES") ? detectStepIgesUnit(paths[0]) : "unknown";
    const double sugScale = unitToSiScale(det);

    pr->format = fmt;
    pr->isStl = false;
    pr->watertight = true;
    pr->connectedShells = 1;
    pr->hasBbox = false;
    pr->bboxMin = std::make_unique<ff::cad::Vec3d>(0.0, 0.0, 0.0);
    pr->bboxMax = std::make_unique<ff::cad::Vec3d>(0.0, 0.0, 0.0);
    pr->detectedUnit = det;
    pr->suggestedUnit = (det == "unknown") ? "m" : det;
    pr->suggestedScale = sugScale;
    resp.probe = std::move(pr);
    return true;
}

bool SmlibSession::Impl::importFiles(
    const std::vector<std::string>& paths,
    const std::string& cacheDir,
    const ff::cad::ImportOptsT& opts,
    ff::cad::CadRpcResponseT& resp,
    std::string& err
) {
    std::lock_guard<std::mutex> lk(mu_);
    clearLiveTxnLocked();
    if (paths.empty()) {
        err = "no input paths provided";
        return false;
    }
    const std::string& path = paths[0];
    const std::string ext = ff::lowerExt(path);
    const std::string unitMode = opts.unitMode.empty() ? "auto" : opts.unitMode;
    const std::string originMode = opts.originMode.empty() ? "keep" : opts.originMode;
    const std::string importMode = opts.importMode.empty() ? "overwrite" : opts.importMode;
    const bool appendMode = (importMode == "append");
    resp.patchNames.clear();
    resp.stlInfo.clear();

    if (!appendMode && opts.clearCache && !cacheDir.empty()) {
        ramCache_.clear();
        ramCacheOrder_.clear();
        cacheKeyByHash8_.clear();
        std::error_code cec;
        for (const char* sub : {"brep", "smb", "cadm"}) {
            const fs::path sp = ff::pathFromUtf8(cacheDir) / sub;
            if (fs::exists(sp, cec)) {
                for (const auto& entry : fs::directory_iterator(sp, cec)) {
                    fs::remove_all(entry.path(), cec);
                }
            }
        }
    }

    uint64_t h = 14695981039346656037ULL;
    auto hashBytes = [&](const uint8_t* data, size_t len) {
        for (size_t i = 0; i < len; ++i) {
            h ^= data[i];
            h *= 1099511628211ULL;
        }
    };
    auto hashStr = [&](const std::string& s) {
        hashBytes(reinterpret_cast<const uint8_t*>(s.data()), s.size());
    };

    for (const auto& p : paths) {
        std::vector<uint8_t> fbytes;
        if (!readBinaryFile(pathFromUtf8(p), fbytes) || fbytes.empty()) {
            err = "cannot read input file: " + p;
            return false;
        }
        hashBytes(fbytes.data(), fbytes.size());
    }
    const std::string rawFileHash = hashToHex(h);

    std::ostringstream optSig;
    optSig << "|u=" << unitMode
           << "|s=" << std::setprecision(9) << opts.scale
           << "|t=" << std::setprecision(4) << opts.tessAngleDeg
           << "|f=" << std::setprecision(4) << opts.featureAngleDeg
           << "|k=" << (opts.keepStlSolids ? 1 : 0)
           << "|o=" << originMode;
    hashStr(optSig.str());

    const std::string srcHash = hashToHex(h);
    const std::string baseStem = sanitizeCacheStem(ff::filenameOnly(path));
    const std::string cacheKey = resolveOrMakeCacheKey(cacheDir, "cadm", baseStem, srcHash, "cadm");

    sourceHash_ = srcHash;
    chainHash_ = cacheKey;
    sourceName_ = (paths.size() > 1)
        ? (ff::filenameOnly(path) + " (+" + std::to_string(paths.size() - 1) + ")")
        : ff::filenameOnly(path);
    resp.sourceHash = sourceHash_;
    resp.chainHash = chainHash_;
    tessAngleDeg_ = std::clamp(opts.tessAngleDeg, 3.0, 45.0);

    if (!appendMode && !cacheDir.empty()) {
        const fs::path cachedSmb = ff::pathFromUtf8(cacheDir) / "smb" / (cacheKey + ".smb");
        const fs::path cachedCadm = ff::pathFromUtf8(cacheDir) / "cadm" / (cacheKey + ".cadm");
        const fs::path cachedPatches = ff::pathFromUtf8(cacheDir) / "cadm" / (cacheKey + ".patches");
        if (ext == "stl") {
            if (fs::exists(cachedCadm) && fs::exists(cachedPatches) && readBinaryFile(cachedCadm, resp.cadmBytes)) {
                bodies_.clear();
                curves_.clear();
                polyStlShells_.clear();
                lastMesh_ = CadmMeshData{};
                activeStlPath_ = path;
                activeStlPaths_ = paths;
                activeStlScale_ = (opts.scale > 1e-12) ? opts.scale : 1.0;
                activeStlFeatureAngleDeg_ = opts.featureAngleDeg;
                activeStlKeepSolids_ = opts.keepStlSolids;
                activeStlOriginMode_ = originMode;
                nextBodyId_ = 1;
                nextCurveId_ = 1;
                std::ifstream pifs(cachedPatches, std::ios::binary);
                std::string line;
                if (std::getline(pifs, line)) {
                    if (!line.empty() && line.back() == '\r') line.pop_back();
                    resp.stlInfo = line;
                }
                resp.patchNames.clear();
                while (std::getline(pifs, line)) {
                    if (!line.empty() && line.back() == '\r') line.pop_back();
                    if (!line.empty()) resp.patchNames.push_back(line);
                }
                currentCadm_ = resp.cadmBytes;
                populateResponseMetaLocked(resp, "Loaded cached STL import");
                return true;
            }
        } else if (fs::exists(cachedCadm) && readBinaryFile(cachedCadm, resp.cadmBytes)) {
            if (fs::exists(cachedSmb)) {
                std::vector<BodyEntry> loadedBodies;
                std::vector<CurveEntry> loadedCurves;
                if (readPartSmbFile(pathToUtf8(cachedSmb), loadedBodies, loadedCurves)) {
                    bodies_ = std::move(loadedBodies);
                    curves_ = std::move(loadedCurves);
                    polyStlShells_.clear();
                    activeStlPath_.clear();
                    activeStlPaths_.clear();
                    syncFaceRangesAndNextTagLocked();
                }
            } else {
                bodies_.clear();
                curves_.clear();
                polyStlShells_.clear();
                activeStlPath_.clear();
                activeStlPaths_.clear();
                nextBodyId_ = 1;
                nextCurveId_ = 1;
            }
            currentCadm_ = resp.cadmBytes;
            populateResponseMetaLocked(resp, "Loaded cached import");
            return true;
        }
    }

    if (ext == "stl") {
        CadmMeshData mesh;
        StlDiagnostics diag;
        const double stlScale = (opts.scale > 1e-12) ? opts.scale : 1.0;
        if (!loadStlFilesToCadm(
                paths, stlScale, opts.featureAngleDeg,
                opts.keepStlSolids, originMode,
                mesh, resp.patchNames, diag, err)) {
            return false;
        }
        polyStlShells_.clear();
        if (!appendMode) {
            bodies_.clear();
            curves_.clear();
            nextBodyId_ = 1;
            nextCurveId_ = 1;
            lastMesh_ = std::move(mesh);
            activeStlPaths_ = paths;
        } else {
            activeStlPaths_.insert(activeStlPaths_.end(), paths.begin(), paths.end());
            if (bodies_.empty()) {
                const uint32_t vOff = lastMesh_.numVerts();
                const uint32_t fOff = lastMesh_.numFaces;
                lastMesh_.positions.insert(lastMesh_.positions.end(), mesh.positions.begin(), mesh.positions.end());
                lastMesh_.normals.insert(lastMesh_.normals.end(), mesh.normals.begin(), mesh.normals.end());
                lastMesh_.indices.reserve(lastMesh_.indices.size() + mesh.indices.size());
                for (uint32_t idx : mesh.indices) {
                    lastMesh_.indices.push_back(idx + vOff);
                }
                lastMesh_.triFaceIds.reserve(lastMesh_.triFaceIds.size() + mesh.triFaceIds.size());
                for (uint32_t fid : mesh.triFaceIds) {
                    lastMesh_.triFaceIds.push_back(fid + fOff);
                }
                lastMesh_.edgeIndices.reserve(lastMesh_.edgeIndices.size() + mesh.edgeIndices.size());
                for (uint32_t eidx : mesh.edgeIndices) {
                    lastMesh_.edgeIndices.push_back(eidx + vOff);
                }
                lastMesh_.numFaces = fOff + mesh.numFaces;
                lastMesh_.recomputeBbox();
            }
        }
        activeStlPath_ = path;
        activeStlScale_ = stlScale;
        activeStlFeatureAngleDeg_ = opts.featureAngleDeg;
        activeStlKeepSolids_ = opts.keepStlSolids;
        activeStlOriginMode_ = originMode;
        currentCadm_ = lastMesh_.encodeCadmV1();
        writeCacheLocked(cacheDir, chainHash_, false);
        resp.cadmBytes = currentCadm_;

        std::ostringstream info;
        info << "watertight=" << (diag.watertight ? 1 : 0)
             << ";open=" << diag.openEdges
             << ";nonManifold=" << diag.nonManifoldEdges
             << ";shells=" << diag.connectedShells
             << ";solids=" << diag.solidNames.size();
        resp.stlInfo = info.str();
        if (!appendMode && !cacheDir.empty()) {
            ensureCacheDirs(cacheDir);
            const fs::path cachedPatches = ff::pathFromUtf8(cacheDir) / "cadm" / (chainHash_ + ".patches");
            std::ofstream pofs(cachedPatches, std::ios::binary | std::ios::trunc);
            if (pofs) {
                pofs << resp.stlInfo << "\n";
                for (const auto& pn : resp.patchNames) {
                    pofs << pn << "\n";
                }
            }
        }
        populateResponseMetaLocked(resp, "Imported STL");
        return true;
    }

    if (ext == "smb") {
        std::vector<BodyEntry> loadedBodies;
        std::vector<CurveEntry> loadedCurves;
        if (!readPartSmbFile(path, loadedBodies, loadedCurves)) {
            err = "SmApiReadPartFromFile failed for: " + path;
            return false;
        }
        if (appendMode) {
            for (auto& b : loadedBodies) {
                addBodyLocked(std::move(b.brep), b.name.empty() ? baseStem : b.name, b.role);
            }
            for (auto& ce : loadedCurves) {
                ce.curveId = nextCurveId_++;
                curves_.push_back(std::move(ce));
            }
        } else {
            bodies_ = std::move(loadedBodies);
            curves_ = std::move(loadedCurves);
            polyStlShells_.clear();
            activeStlPath_.clear();
            syncFaceRangesAndNextTagLocked();
        }
        stampUntaggedFacesLocked(nextTagOpId_++);
        stampEdgeIdsLocked();
        if (!rebuildCadmLocked(resp.cadmBytes, err)) return false;
        writeCacheLocked(cacheDir, chainHash_, true);
        populateResponseMetaLocked(resp, "Imported SMB");
        return true;
    }

    if (ext == "usda" || ext == "usdc" || ext == "usd") {
        const size_t startIdx = appendMode ? bodies_.size() : 0;
        if (!importUsdBrepLocked(path, baseStem, appendMode, err)) return false;
        if (!appendMode) {
            polyStlShells_.clear();
            activeStlPath_.clear();
        }
        for (size_t i = startIdx; i < bodies_.size(); ++i) {
            sm::canonicalizeImportedBrep(bodies_[i].brep);
            bodies_[i].markDirty();
        }
        stampUntaggedFacesLocked(nextTagOpId_++);
        stampEdgeIdsLocked();
        if (!rebuildCadmLocked(resp.cadmBytes, err)) return false;
        writeCacheLocked(cacheDir, chainHash_, true);
        populateResponseMetaLocked(resp, "Imported USD");
        return true;
    }

    if (ext == "brep" || ext == "stp" || ext == "step" || ext == "igs" || ext == "iges") {
        std::error_code ec;
        fs::path workDir = !cacheDir.empty() ? (ff::pathFromUtf8(cacheDir) / "brep") : fs::temp_directory_path(ec);
        fs::create_directories(workDir, ec);
        if (ec || !fs::is_directory(workDir, ec)) {
            ec.clear();
            workDir = fs::temp_directory_path(ec) / "freeFOAM_engine_cache" / "brep";
            fs::create_directories(workDir, ec);
        }

        fs::path brepPath;
        if (ext == "brep") {
            brepPath = ff::pathFromUtf8(path);
        } else {
            const std::string brepKey = resolveOrMakeCacheKeyInDir(workDir, baseStem, rawFileHash, "brep");
            brepPath = workDir / (brepKey + ".brep");
            if (!fs::exists(brepPath)) {
                if (!occtConvertStepIgesToBrep(path, pathToUtf8(brepPath), err)) return false;
            }
        }

        const fs::path tmpUsd = workDir / (cacheKey + ".tmp.usdc");
#ifdef FREEFOAM_WITH_OCCT_BREP_IMPORT
        {
            std::string convErr;
            if (!occt::ConvertOcctFileToUsd(pathToUtf8(brepPath), pathToUtf8(tmpUsd), convErr)) {
                err = "OCCT_BREP_IMPORT failed: " + convErr + " (intermediate .brep preserved at " + pathToUtf8(brepPath) + ")";
                return false;
            }
        }
#else
        if (!runExternalTool("FREEFOAM_BREP2USD", "occt-brep2usd.exe", pathToUtf8(brepPath), pathToUtf8(tmpUsd), err)) {
            err += " (intermediate .brep preserved at " + pathToUtf8(brepPath) + ")";
            return false;
        }
#endif
        const size_t startIdx = appendMode ? bodies_.size() : 0;
        const bool ok = importUsdBrepLocked(pathToUtf8(tmpUsd), baseStem, appendMode, err);
        fs::remove(tmpUsd, ec);
        if (!ok) return false;
        if (!appendMode) {
            polyStlShells_.clear();
            activeStlPath_.clear();
        }

        const double siScale = (unitMode == "auto")
            ? unitToSiScale(detectStepIgesUnit(path))
            : ((opts.scale > 1e-12) ? opts.scale : 1.0);
        if (!applyBrepScaleAndOriginLocked(startIdx, siScale, originMode, err)) return false;
        for (size_t i = startIdx; i < bodies_.size(); ++i) {
            sm::canonicalizeImportedBrep(bodies_[i].brep);
            bodies_[i].markDirty();
        }
        stampUntaggedFacesLocked(nextTagOpId_++);
        stampEdgeIdsLocked();
        if (!rebuildCadmLocked(resp.cadmBytes, err)) return false;
        writeCacheLocked(cacheDir, chainHash_, true);
        populateResponseMetaLocked(resp, "Imported CAD");
        return true;
    }

    err = "Unsupported CAD format '." + ext + "' (native: .stl, .smb, .usda/.usdc/.usd; via OCCT bridge: .brep, .stp, .igs)";
    return false;
}

bool SmlibSession::Impl::applyOperation(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    const std::string& cacheDir,
    ff::cad::CadRpcResponseT& resp,
    std::string& err
) {
    std::lock_guard<std::mutex> lk(mu_);
    if (opCode == ff::cad::CadOpCode::QueryHandleFrame) {
        bool handled = false;
        return tryHandleReadOnlyOpLocked(opCode, params, resp, err, handled);
    }
    if (liveTxnActive_) {
        restoreSnapshotLocked(std::move(liveBaseSnap_));
        if (!liveBaseCadm_.empty()) {
            currentCadm_ = liveBaseCadm_;
        }
        clearLiveTxnLocked();
    }
    return applyOperationLocked(opCode, params, cacheDir, resp, err);
}

bool SmlibSession::Impl::applyLiveOperation(
    ff::cad::LivePhase phase,
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    const std::string& cacheDir,
    ff::cad::CadRpcResponseT& resp,
    std::string& err
) {
    std::lock_guard<std::mutex> lk(mu_);

    if (phase == ff::cad::LivePhase::Abort) {
        if (liveTxnActive_) {
            restoreSnapshotLocked(std::move(liveBaseSnap_));
            if (!liveBaseCadm_.empty()) {
                resp.cadmBytes = liveBaseCadm_;
                currentCadm_ = liveBaseCadm_;
            } else if (!bodies_.empty() || !curves_.empty()) {
                rebuildCadmLocked(resp.cadmBytes, err);
            }
            resp.chainHash = chainHash_;
            populateResponseMetaLocked(resp, "Live drag aborted");
            clearLiveTxnLocked();
            return true;
        }
        resp.cadmBytes = currentCadm_;
        resp.chainHash = chainHash_;
        populateResponseMetaLocked(resp, "Live drag idle");
        return true;
    }

    if (phase == ff::cad::LivePhase::Commit) {
        if (liveTxnActive_) {
            restoreSnapshotLocked(std::move(liveBaseSnap_));
            if (!liveBaseCadm_.empty()) {
                currentCadm_ = liveBaseCadm_;
            }
            clearLiveTxnLocked();
        }
        return applyOperationLocked(opCode, params, cacheDir, resp, err);
    }

    if (!liveTxnActive_) {
        liveBaseSnap_ = captureSnapshotLocked();
        liveBaseCadm_ = currentCadm_;
        liveTxnActive_ = true;
    } else {
        restoreSnapshotLocked(cloneSnapshot(liveBaseSnap_));
    }

    OpOutcome outcome;
    bool handled = false;
    bool ok = tryHandleSketchOpLocked(opCode, params, outcome, err, handled);
    if (ok && !handled) {
        ok = tryHandleModelingOpLocked(opCode, params, chainHash_, resp, outcome, err, handled);
    }
    if (!ok || !handled) {
        restoreSnapshotLocked(cloneSnapshot(liveBaseSnap_));
        if (!handled && err.empty()) {
            err = std::string("Live operation '") + opCodeName(opCode) + "' not supported.";
        }
        return false;
    }
    if (!outcome.skipRebuildCadm) {
        stampEdgeIdsLocked();
        if (!rebuildCadmLocked(resp.cadmBytes, err)) {
            restoreSnapshotLocked(cloneSnapshot(liveBaseSnap_));
            return false;
        }
    } else {
        resp.cadmBytes = currentCadm_;
    }
    resp.chainHash = chainHash_;
    applyOutcomeToResponse(outcome, resp);
    populateResponseMetaLocked(resp, outcome.note, outcome.hasOpenOverride, outcome.openOverride);
    return true;
}

bool SmlibSession::Impl::applyOperationLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    const std::string& cacheDir,
    ff::cad::CadRpcResponseT& resp,
    std::string& err
) {
    bool handled = false;
    if (!tryHandlePolyStlOpLocked(opCode, params, resp, err, handled)) return false;
    if (handled) return true;
    if (!tryHandleReadOnlyOpLocked(opCode, params, resp, err, handled)) {
        return false;
    }
    if (handled) return true;

    const std::string opName = opCodeName(opCode);
    const std::string nextHash = fnv1a64Str(chainHash_ + "|" + opName + "|" + hashOpParams(opCode, params));
    const std::string opBase = sourceName_.empty()
        ? opName
        : (sanitizeCacheStem(sourceName_) + "-" + sanitizeCacheStem(opName));
    const std::string nextKey = resolveOrMakeCacheKey(cacheDir, "cadm", opBase, nextHash, "cadm");

    UndoTxn txn(*this);
    OpOutcome outcome;
    ULONG topoAdded = 0;
    ULONG topoRemoved = 0;
    ULONG topoChanged = 0;
    {
        TopoChangeGuard topoGuard;
        handled = false;
        if (!tryHandleSketchOpLocked(opCode, params, outcome, err, handled)) return false;
        if (!handled) {
            if (!tryHandleModelingOpLocked(opCode, params, nextKey, resp, outcome, err, handled)) {
                return false;
            }
        }
        topoAdded = topoGuard.addList.GetSize();
        topoRemoved = topoGuard.rmList.GetSize();
        topoChanged = topoGuard.chgList.GetSize();
    }
    if (!handled) {
        err = "Operation '" + opName + "' is not yet implemented on Server 1.";
        return false;
    }

    if (outcome.skipRebuildCadm) {
        if (opCode == ff::cad::CadOpCode::RenameBody) {
            chainHash_ = nextKey;
            resp.chainHash = chainHash_;
            writeCacheLocked(cacheDir, chainHash_, true);
        } else if (opCode == ff::cad::CadOpCode::DeleteBody && bodies_.empty() && curves_.empty()) {
            putRamCacheLocked(chainHash_);
        }
        if (resp.cadmBytes.empty()
            && opCode != ff::cad::CadOpCode::RenameBody
            && opCode != ff::cad::CadOpCode::SketchSectionFromBrep
            && (!bodies_.empty() || !curves_.empty())) {
            resp.cadmBytes = currentCadm_;
        }
        if (resp.chainHash.empty()) resp.chainHash = chainHash_;
        applyOutcomeToResponse(outcome, resp);
        populateResponseMetaLocked(resp, outcome.note, outcome.hasOpenOverride, outcome.openOverride);
        txn.commit();
        return true;
    }

    stampUntaggedFacesLocked(nextTagOpId_++);
    stampEdgeIdsLocked();
    if (!rebuildCadmLocked(resp.cadmBytes, err)) return false;
    txn.commit();
    chainHash_ = nextKey;
    resp.chainHash = chainHash_;
    resp.topoAdded = static_cast<uint32_t>(topoAdded);
    resp.topoRemoved = static_cast<uint32_t>(topoRemoved);
    resp.topoChanged = static_cast<uint32_t>(topoChanged);
    applyOutcomeToResponse(outcome, resp);
    populateResponseMetaLocked(resp, outcome.note, outcome.hasOpenOverride, outcome.openOverride);
    writeCacheLocked(cacheDir, chainHash_, true);
    return true;
}

bool SmlibSession::Impl::importUsdBrepLocked(const std::string& usdPath, const std::string& stem, bool append, std::string& err) {
    SmApiUsdEnsurePluginRegistered();
    std::vector<SmBrep*> breps;
    SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return SmApiUsdImportBreps(usdPath.c_str(), breps, TRUE);
    });
    if (st != SM_SUCCESS || breps.empty()) {
        sm::destroySmVec(breps);
        err = "SmApiUsdImportBreps failed (" + sm::statusToString(st) + ")";
        return false;
    }
    if (!append) {
        bodies_.clear();
        curves_.clear();
        nextCurveId_ = 1;
        nextBodyId_ = 1;
        nextTagOpId_ = 1;
    }
    for (size_t i = 0; i < breps.size(); ++i) {
        const std::string nm = (breps.size() == 1) ? stem : (stem + "_" + std::to_string(i + 1));
        addBodyLocked(std::unique_ptr<SmBrep>(breps[i]), nm, "solid");
    }
    return true;
}

bool SmlibSession::Impl::applyBrepScaleAndOriginLocked(
    size_t startIdx,
    double siScale,
    const std::string& originMode,
    std::string& err
) {
    if (startIdx >= bodies_.size()) {
        err = "No active B-Rep to transform";
        return false;
    }
    if (std::isfinite(siScale) && siScale > 1e-12 && std::abs(siScale - 1.0) > 1e-9) {
        for (size_t i = startIdx; i < bodies_.size(); ++i) {
            bodies_[i].ensureUniqueBrep();
            const SmApiStatus sst = ff::seh::guardStatus([&] {
                return SmApiScale(bodies_[i].brep.get(), SmVector3d(siScale, siScale, siScale));
            });
            if (sst != SM_SUCCESS) {
                err = "SmApiScale failed (" + sm::statusToString(sst) + ")";
                return false;
            }
            bodies_[i].markDirty();
        }
    }
    for (size_t i = startIdx; i < bodies_.size(); ++i) {
        if (!bodies_[i].brep) continue;
        bodies_[i].ensureUniqueBrep();
        Eigen::AlignedBox3d sbb;
        if (sm::brepBoundingBox(bodies_[i].brep.get(), sbb) && !sbb.isEmpty()) {
            const double diag = sbb.diagonal().norm();
            if (std::isfinite(diag) && diag > sm::kZeroEps) {
                SmTol::SetModelSizeEstimate(*bodies_[i].brep, diag);
            }
        }
    }
    if (originMode == "center" || originMode == "minZ") {
        Eigen::AlignedBox3d allBox;
        for (size_t i = startIdx; i < bodies_.size(); ++i) {
            Eigen::AlignedBox3d bb;
            if (sm::brepBoundingBox(bodies_[i].brep.get(), bb)) allBox.extend(bb);
        }
        if (!allBox.isEmpty()) {
            const Eigen::Vector3d shift(
                -allBox.center().x(),
                -allBox.center().y(),
                (originMode == "center") ? -allBox.center().z() : -allBox.min().z()
            );
            if (shift.norm() > sm::kZeroEps) {
                for (size_t i = startIdx; i < bodies_.size(); ++i) {
                    bodies_[i].ensureUniqueBrep();
                    const SmApiStatus tst = ff::seh::guardStatus([&] {
                        return SmApiTranslate(bodies_[i].brep.get(), sm::toSmVec(shift));
                    });
                    if (tst != SM_SUCCESS) {
                        err = "SmApiTranslate failed (" + sm::statusToString(tst) + ")";
                        return false;
                    }
                    bodies_[i].markDirty();
                }
            }
        }
    }
    return true;
}

uint64_t SmlibSession::Impl::packFaceTag(long primaryId, long primaryOrdinal, long secondaryType, long secondaryId) {
    if (primaryId <= 0) return 0ULL;
    const uint64_t p = static_cast<uint64_t>(static_cast<uint32_t>(primaryId) & 0x00FFFFFFu);
    const uint64_t t = static_cast<uint64_t>(static_cast<uint32_t>(encodeSecondaryTagType(secondaryType)) & 0xFFFFu);
    const uint64_t s = static_cast<uint64_t>(static_cast<uint32_t>(secondaryId) & 0x0FFFu);
    const uint64_t o = static_cast<uint64_t>(static_cast<uint32_t>(primaryOrdinal) & 0x0FFFu);
    return (p << 40) | (t << 24) | (s << 12) | o;
}

uint64_t SmlibSession::Impl::readFaceTag(const SmFace* face) {
    if (!face) return 0ULL;
    SmAttribute* attr = face->FindAttribute(SM_AI_TAG);
    if (!attr) return 0ULL;
    if (attr->IsKindOf(SmTagAttribute_TYPE)) {
        const auto* tag = static_cast<const SmTagAttribute*>(attr);
        return packFaceTag(tag->m_lPrimaryID, tag->m_lPrimaryOrdinal, tag->m_lSecondaryIDType, tag->m_lSecondaryID);
    }
    if (attr->GetNumLongElements() >= 4) {
        const long* v = attr->GetLongElementsAddress();
        if (v) {
            return packFaceTag(v[0], v[1], v[2], v[3]);
        }
    }
    return 0ULL;
}

void SmlibSession::Impl::stampUntaggedFacesLocked(long opTagId) {
    auto centroidLess = [](const std::pair<Eigen::Vector3d, SmFace*>& a, const std::pair<Eigen::Vector3d, SmFace*>& b) {
        const double eps = 1e-6;
        if (std::abs(a.first.x() - b.first.x()) > eps) return a.first.x() < b.first.x();
        if (std::abs(a.first.y() - b.first.y()) > eps) return a.first.y() < b.first.y();
        return a.first.z() < b.first.z();
    };
    for (auto& entry : bodies_) {
        if (!entry.brep || entry.tagsClean) continue;
        SmTArray<SmFace*> faces;
        SmApiGetFaces(entry.brep.get(), faces);

        std::vector<SmFace*> untaggedRaw;
        std::unordered_map<uint64_t, std::vector<SmFace*>> tagGroupsRaw;
        for (ULONG i = 0; i < faces.GetSize(); ++i) {
            SmFace* f = faces[i];
            if (!f) continue;
            const uint64_t existing = readFaceTag(f);
            if (existing == 0ULL) {
                untaggedRaw.push_back(f);
            } else {
                tagGroupsRaw[existing].push_back(f);
            }
        }

        bool hasDupes = false;
        for (const auto& kv : tagGroupsRaw) {
            if (kv.second.size() > 1) {
                hasDupes = true;
                break;
            }
        }
        if (untaggedRaw.empty() && !hasDupes) {
            entry.tagsClean = true;
            continue;
        }

        if (entry.brep.use_count() > 1) {
            entry.ensureUniqueBrep();
            faces.RemoveAll();
            SmApiGetFaces(entry.brep.get(), faces);
            untaggedRaw.clear();
            tagGroupsRaw.clear();
            for (ULONG i = 0; i < faces.GetSize(); ++i) {
                SmFace* f = faces[i];
                if (!f) continue;
                const uint64_t existing = readFaceTag(f);
                if (existing == 0ULL) {
                    untaggedRaw.push_back(f);
                } else {
                    tagGroupsRaw[existing].push_back(f);
                }
            }
        }

        const SmContext* ctx = entry.brep->GetContext();
        if (!ctx) ctx = SmApiGetOrCreateContext();

        std::vector<std::pair<Eigen::Vector3d, SmFace*>> untagged;
        untagged.reserve(untaggedRaw.size());
        for (SmFace* f : untaggedRaw) {
            untagged.emplace_back(computeFaceCentroid(f), f);
        }
        std::sort(untagged.begin(), untagged.end(), centroidLess);
        long nextOrdinal = 1;
        for (const auto& item : untagged) {
            SmFace* f = item.second;
            if (SmAttribute* prev = f->FindAttribute(SM_AI_TAG)) {
                f->RemoveAttribute(prev, FALSE);
            }
            auto* tag = new (*ctx) SmTagAttribute(
                SM_AI_TAG, opTagId, 0, SM_TI_ORDINAL, nextOrdinal++, 0, 0, 0, 0, SM_AB_COPY
            );
            f->AddAttribute(tag);
        }

        for (auto& kv : tagGroupsRaw) {
            if (kv.second.size() <= 1) continue;
            std::vector<std::pair<Eigen::Vector3d, SmFace*>> dupes;
            dupes.reserve(kv.second.size());
            for (SmFace* f : kv.second) {
                dupes.emplace_back(computeFaceCentroid(f), f);
            }
            std::sort(dupes.begin(), dupes.end(), centroidLess);
            long splitOrd = 1;
            for (const auto& item : dupes) {
                SmFace* f = item.second;
                SmAttribute* raw = f->FindAttribute(SM_AI_TAG);
                long pId = opTagId;
                long sType = SM_TI_ORDINAL;
                long sId = 0;
                if (raw && raw->IsKindOf(SmTagAttribute_TYPE)) {
                    const auto* oldTag = static_cast<const SmTagAttribute*>(raw);
                    pId = oldTag->m_lPrimaryID;
                    sType = oldTag->m_lSecondaryIDType;
                    sId = oldTag->m_lSecondaryID;
                } else if (raw && raw->GetNumLongElements() >= 4 && raw->GetLongElementsAddress()) {
                    const long* v = raw->GetLongElementsAddress();
                    pId = v[0];
                    sType = v[2];
                    sId = v[3];
                }
                if (raw) {
                    f->RemoveAttribute(raw, FALSE);
                }
                auto* newTag = new (*ctx) SmTagAttribute(
                    SM_AI_TAG, pId, splitOrd++, sType, sId, 0, 0, 0, 0, SM_AB_COPY
                );
                f->AddAttribute(newTag);
            }
        }
        entry.tagsClean = true;
    }
}

void SmlibSession::Impl::stampEdgeIdsLocked() {
    uint32_t nextEdgeId = 1;
    for (auto& entry : bodies_) {
        if (!entry.brep) {
            entry.firstEdgeId = nextEdgeId;
            continue;
        }
        if (entry.edgesClean && entry.firstEdgeId == nextEdgeId) {
            nextEdgeId += entry.edgeCountCached;
            continue;
        }
        entry.ensureUniqueBrep();
        entry.firstEdgeId = nextEdgeId;
        SmTArray<SmEdge*> edges;
        SmApiGetEdges(entry.brep.get(), edges);
        for (ULONG i = 0; i < edges.GetSize(); ++i) {
            if (SmEdge* e = edges[i]) {
                attachEdgeIdAttr(e, nextEdgeId++);
            }
        }
        entry.edgeCountCached = static_cast<uint32_t>(edges.GetSize());
        entry.edgesClean = true;
    }
}

void SmlibSession::Impl::syncFaceRangesAndNextTagLocked() {
    uint32_t maxBid = 0;
    uint32_t globalNextFid = 1;
    long maxPrimary = nextTagOpId_ - 1;
    for (auto& entry : bodies_) {
        maxBid = std::max(maxBid, entry.bodyId);
        entry.firstFaceId = globalNextFid;
        if (entry.brep) {
            SmTArray<SmFace*> faces;
            SmApiGetFaces(entry.brep.get(), faces);
            for (ULONG i = 0; i < faces.GetSize(); ++i) {
                if (SmFace* f = faces[i]) {
                    if (SmAttribute* raw = f->FindAttribute(SM_AI_TAG)) {
                        if (raw->IsKindOf(SmTagAttribute_TYPE)) {
                            maxPrimary = std::max(maxPrimary, static_cast<const SmTagAttribute*>(raw)->m_lPrimaryID);
                        } else if (raw->GetNumLongElements() >= 1 && raw->GetLongElementsAddress()) {
                            maxPrimary = std::max(maxPrimary, raw->GetLongElementsAddress()[0]);
                        }
                    }
                }
            }
            globalNextFid += static_cast<uint32_t>(faces.GetSize());
        }
        entry.lastFaceId = (globalNextFid > entry.firstFaceId) ? (globalNextFid - 1) : entry.firstFaceId;
    }
    nextBodyId_ = std::max<uint32_t>(1, maxBid + 1);
    nextTagOpId_ = std::max<long>(1, maxPrimary + 1);
    uint32_t maxCid = 0;
    for (const auto& ce : curves_) {
        maxCid = std::max(maxCid, ce.curveId);
    }
    nextCurveId_ = std::max<uint32_t>(1, maxCid + 1);
    stampEdgeIdsLocked();
}

bool SmlibSession::Impl::writePartSmbFileLocked(const std::string& path) {
    if (bodies_.empty() && curves_.empty()) return false;
    SmTArray<SmCurve*> smCurves;
    SmTArray<SmSurface*> emptySurfaces;
    SmTArray<long> emptyTrees;
    SmTArray<SmBrep*> breps;
    for (const auto& ce : curves_) {
        if (!ce.curve) continue;
        attachCurveMetaAttr(ce.curve.get(), ce.curveId, ce.groupId, ce.label);
        smCurves.Add(ce.curve.get());
    }
    for (auto& entry : bodies_) {
        if (!entry.brep) continue;
        if (!bodyMetaAttrMatches(entry.brep.get(), entry.bodyId, entry.name, entry.role)) {
            entry.ensureUniqueBrep();
            attachBodyMetaAttr(entry.brep.get(), entry.bodyId, entry.name, entry.role);
        }
        breps.Add(entry.brep.get());
    }
    if (breps.GetSize() == 0 && smCurves.GetSize() == 0) return false;

    const fs::path dstPath = ff::pathFromUtf8(path);
    const std::wstring wtmp = utf8ToWide(path + ".tmp");
    const fs::path tmpPath(wtmp);
    const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return SmBrepData::WritePartToFile(
            wtmp.c_str(), smCurves, emptySurfaces, emptyTrees, breps, SM_BINARY, TRUE
        );
    });
    std::error_code ec;
    if (st != SM_SUCCESS || !fs::exists(tmpPath, ec)) {
        fs::remove(tmpPath, ec);
        return false;
    }
    fs::rename(tmpPath, dstPath, ec);
    if (ec) {
        ec.clear();
        fs::remove(dstPath, ec);
        ec.clear();
        fs::rename(tmpPath, dstPath, ec);
        if (ec) {
            fs::remove(tmpPath, ec);
            return false;
        }
    }
    return true;
}

bool SmlibSession::Impl::readPartSmbFile(
    const std::string& path,
    std::vector<BodyEntry>& outBodies,
    std::vector<CurveEntry>& outCurves
) {
    outBodies.clear();
    outCurves.clear();
    SmTArray<SmCurve*> curves;
    SmTArray<SmSurface*> surfaces;
    SmTArray<long> trees;
    SmTArray<SmBrep*> breps;
    const std::wstring wpath = utf8ToWide(path);
    const SmApiStatus st = ff::seh::guardStatus([&] {
        return SmApiReadPartFromFile(wpath.c_str(), FALSE, curves, surfaces, trees, breps);
    });
    sm::destroySmArray(surfaces);
    if (st != SM_SUCCESS || (breps.GetSize() == 0 && curves.GetSize() == 0)) {
        sm::destroySmArray(curves);
        sm::destroySmArray(breps);
        return false;
    }
    outBodies.reserve(breps.GetSize());
    for (ULONG i = 0; i < breps.GetSize(); ++i) {
        SmBrep* raw = breps[i];
        if (!raw) continue;
        BodyEntry entry;
        readBodyMetaAttr(raw, static_cast<size_t>(i), entry.bodyId, entry.name, entry.role);
        entry.brep.reset(raw);
        outBodies.push_back(std::move(entry));
    }
    outCurves.reserve(curves.GetSize());
    for (ULONG i = 0; i < curves.GetSize(); ++i) {
        SmCurve* raw = curves[i];
        if (!raw) continue;
        CurveEntry ce;
        readCurveMetaAttr(raw, static_cast<size_t>(i), ce.curveId, ce.groupId, ce.label);
        ce.curve.reset(raw);
        outCurves.push_back(std::move(ce));
    }
    return !outBodies.empty() || !outCurves.empty();
}

bool SmlibSession::Impl::readBinaryFile(const fs::path& p, std::vector<uint8_t>& out) {
    std::ifstream ifs(p, std::ios::binary | std::ios::ate);
    if (!ifs) return false;
    const std::streamsize sz = ifs.tellg();
    if (sz < 0) return false;
    ifs.seekg(0, std::ios::beg);
    out.resize(static_cast<size_t>(sz));
    return sz == 0 || static_cast<bool>(ifs.read(reinterpret_cast<char*>(out.data()), sz));
}

void SmlibSession::Impl::ensureCacheDirs(const std::string& cacheDir) {
    if (cacheDir.empty()) return;
    std::error_code ec;
    const fs::path base = ff::pathFromUtf8(cacheDir);
    fs::create_directories(base / "brep", ec);
    fs::create_directories(base / "smb", ec);
    fs::create_directories(base / "cadm", ec);
}

void SmlibSession::Impl::putRamCacheLocked(const std::string& key) {
    if (key.empty()) return;
    constexpr size_t kMaxRamSlots = 16;
    RamCacheEntry entry;
    entry.snap = captureSnapshotLocked();
    entry.cadmBytes = currentCadm_;
    auto it = ramCache_.find(key);
    if (it != ramCache_.end()) {
        ramCacheOrder_.remove(key);
        it->second = std::move(entry);
    } else {
        while (ramCache_.size() >= kMaxRamSlots && !ramCacheOrder_.empty()) {
            const std::string oldest = ramCacheOrder_.front();
            ramCacheOrder_.pop_front();
            ramCache_.erase(oldest);
        }
        ramCache_.emplace(key, std::move(entry));
    }
    ramCacheOrder_.push_back(key);
}

void SmlibSession::Impl::enqueueCadmWrite(const fs::path& path, std::vector<uint8_t> bytes) {
    if (path.empty() || bytes.empty()) return;
    {
        std::lock_guard<std::mutex> lk(ioMu_);
        ioQueue_.push_back(CadmWriteJob{path, std::move(bytes)});
    }
    ioCv_.notify_one();
}

void SmlibSession::Impl::writeCacheLocked(const std::string& cacheDir, const std::string& hash, bool writeSmb) {
    if (hash.empty()) return;
    putRamCacheLocked(hash);
    if (cacheDir.empty()) return;
    ensureCacheDirs(cacheDir);
    const fs::path base = ff::pathFromUtf8(cacheDir);
    const std::string hash8 = hash.size() >= 8 ? hash.substr(hash.size() - 8) : hash;
    if (writeSmb && (!bodies_.empty() || !curves_.empty())) {
        const fs::path smbDir = base / "smb";
        const std::string smbStr = pathToUtf8(smbDir / (hash + ".smb"));
        writePartSmbFileLocked(smbStr);
        cacheKeyByHash8_[pathToUtf8(smbDir) + "|smb|" + hash8] = hash;
    }
    if (!currentCadm_.empty()) {
        const fs::path cadmDir = base / "cadm";
        const fs::path cadmPath = cadmDir / (hash + ".cadm");
        cacheKeyByHash8_[pathToUtf8(cadmDir) + "|cadm|" + hash8] = hash;
        enqueueCadmWrite(cadmPath, currentCadm_);
    }
}

bool SmlibSession::Impl::runExternalTool(
    const char* envVar,
    const char* defaultExe,
    const std::string& inPath,
    const std::string& outPath,
    std::string& err
) {
    std::string tool;
    if (const char* v = std::getenv(envVar); v && *v) {
        tool = v;
    } else if (fs::exists(defaultExe)) {
        tool = defaultExe;
    }
    if (tool.empty() || !fs::exists(tool)) {
        err = std::string("Converter '") + defaultExe + "' not found (set " + envVar + " or place beside freeFOAMEngine.exe)";
        return false;
    }
    const std::string cmd = "\"" + tool + "\" \"" + inPath + "\" \"" + outPath + "\"";
    const int rc = std::system(cmd.c_str());
    if (rc != 0 || !fs::exists(outPath)) {
        err = "Converter '" + tool + "' failed (exit=" + std::to_string(rc) + ")";
        return false;
    }
    return true;
}

double SmlibSession::Impl::unitToSiScale(const std::string& unit) {
    struct UnitScale { const char* name; double scale; };
    static constexpr UnitScale kScales[] = {
        {"mm", 0.001}, {"cm", 0.01}, {"in", 0.0254}, {"ft", 0.3048}, {"m", 1.0},
    };
    for (const auto& entry : kScales) {
        if (unit == entry.name) return entry.scale;
    }
    return 1.0;
}

std::string SmlibSession::Impl::hashToHex(uint64_t h) {
    std::ostringstream oss;
    oss << std::hex << std::setfill('0') << std::setw(16) << h;
    return oss.str();
}

std::string SmlibSession::Impl::fnv1a64Hex(const uint8_t* data, size_t len) {
    uint64_t h = 14695981039346656037ULL;
    for (size_t i = 0; i < len; ++i) {
        h ^= data[i];
        h *= 1099511628211ULL;
    }
    return hashToHex(h);
}

std::string SmlibSession::Impl::fnv1a64Str(const std::string& s) {
    return fnv1a64Hex(reinterpret_cast<const uint8_t*>(s.data()), s.size());
}

std::string SmlibSession::Impl::hashOpParams(ff::cad::CadOpCode opCode, const ff::cad::CadOpParamsT& params) {
    flatbuffers::FlatBufferBuilder fbb(256);
    const auto off = ff::cad::CadOpParams::Pack(fbb, &params);
    fbb.Finish(off);
    const std::string bodyHash = fnv1a64Hex(fbb.GetBufferPointer(), fbb.GetSize());
    return std::to_string(static_cast<uint16_t>(opCode)) + "_" + bodyHash;
}

std::string SmlibSession::Impl::sanitizeCacheStem(const std::string& rawName) {
    std::string s = ff::filenameOnly(rawName);
    const auto paren = s.find(" (+");
    if (paren != std::string::npos) s.resize(paren);
    const auto dot = s.find_last_of('.');
    if (dot != std::string::npos && dot > 0) s.resize(dot);
    std::string out;
    out.reserve(std::min<size_t>(s.size(), 32));
    bool prevDash = true;
    for (unsigned char ch : s) {
        if (std::isalnum(ch)) {
            out.push_back(static_cast<char>(ch));
            prevDash = false;
        } else if (!prevDash) {
            out.push_back('-');
            prevDash = true;
        }
        if (out.size() >= 32) break;
    }
    while (!out.empty() && out.back() == '-') out.pop_back();
    return out.empty() ? std::string("cad") : out;
}

std::string SmlibSession::Impl::localTimestampCompact() {
    const std::time_t now = std::time(nullptr);
    std::tm tmBuf{};
#ifdef _WIN32
    localtime_s(&tmBuf, &now);
#else
    localtime_r(&now, &tmBuf);
#endif
    char buf[32];
    std::snprintf(buf, sizeof(buf), "%04d%02d%02d_%02d%02d%02d",
        tmBuf.tm_year + 1900, tmBuf.tm_mon + 1, tmBuf.tm_mday,
        tmBuf.tm_hour, tmBuf.tm_min, tmBuf.tm_sec);
    return std::string(buf);
}

std::string SmlibSession::Impl::findExistingCacheKey(const fs::path& dir, const std::string& hash8, const std::string& ext) {
    if (dir.empty() || hash8.empty()) return {};
    std::error_code ec;
    if (!fs::is_directory(dir, ec)) return {};
    const std::string suffix = "_" + hash8 + "." + ext;
    for (const auto& entry : fs::directory_iterator(dir, ec)) {
        if (!entry.is_regular_file(ec)) continue;
        const std::string fname = ff::pathToUtf8(entry.path().filename());
        if (fname.size() > suffix.size() &&
            fname.compare(fname.size() - suffix.size(), suffix.size(), suffix) == 0) {
            return ff::pathToUtf8(entry.path().stem());
        }
    }
    return {};
}

std::string SmlibSession::Impl::resolveOrMakeCacheKeyInDir(const fs::path& dir, const std::string& rawStem, const std::string& hash16, const std::string& ext) const {
    const std::string hash8 = hash16.size() >= 8 ? hash16.substr(0, 8) : hash16;
    if (!dir.empty()) {
        const std::string mapKey = ff::pathToUtf8(dir) + "|" + ext + "|" + hash8;
        auto it = cacheKeyByHash8_.find(mapKey);
        if (it != cacheKeyByHash8_.end()) return it->second;
        const std::string hit = findExistingCacheKey(dir, hash8, ext);
        if (!hit.empty()) {
            cacheKeyByHash8_[mapKey] = hit;
            return hit;
        }
        const std::string made = sanitizeCacheStem(rawStem) + "_" + localTimestampCompact() + "_" + hash8;
        cacheKeyByHash8_[mapKey] = made;
        return made;
    }
    return sanitizeCacheStem(rawStem) + "_" + localTimestampCompact() + "_" + hash8;
}

std::string SmlibSession::Impl::resolveOrMakeCacheKey(const std::string& cacheDir, const char* subDir, const std::string& rawStem, const std::string& hash16, const std::string& ext) const {
    const std::string hash8 = hash16.size() >= 8 ? hash16.substr(0, 8) : hash16;
    if (!cacheDir.empty()) {
        const fs::path base = ff::pathFromUtf8(cacheDir);
        const fs::path subPath = base / subDir;
        const std::string mapKey = pathToUtf8(subPath) + "|" + ext + "|" + hash8;
        auto it = cacheKeyByHash8_.find(mapKey);
        if (it != cacheKeyByHash8_.end()) return it->second;
        const std::string hit = findExistingCacheKey(subPath, hash8, ext);
        if (!hit.empty()) {
            cacheKeyByHash8_[mapKey] = hit;
            return hit;
        }
        const fs::path smbPath = base / "smb";
        const std::string smbMapKey = pathToUtf8(smbPath) + "|smb|" + hash8;
        auto sit = cacheKeyByHash8_.find(smbMapKey);
        if (sit != cacheKeyByHash8_.end()) {
            cacheKeyByHash8_[mapKey] = sit->second;
            return sit->second;
        }
        const std::string smbHit = findExistingCacheKey(smbPath, hash8, "smb");
        if (!smbHit.empty()) {
            cacheKeyByHash8_[smbMapKey] = smbHit;
            cacheKeyByHash8_[mapKey] = smbHit;
            return smbHit;
        }
        const std::string made = sanitizeCacheStem(rawStem) + "_" + localTimestampCompact() + "_" + hash8;
        cacheKeyByHash8_[mapKey] = made;
        return made;
    }
    return sanitizeCacheStem(rawStem) + "_" + localTimestampCompact() + "_" + hash8;
}

SmlibSession::SmlibSession() : impl_(std::make_unique<Impl>()) {}
SmlibSession::~SmlibSession() = default;

SmlibSession::Summary SmlibSession::summary() const { return impl_->summary(); }
std::vector<uint8_t> SmlibSession::currentCadm() const { return impl_->currentCadm(); }
void SmlibSession::clearMemoryCache() { impl_->clearMemoryCache(); }

bool SmlibSession::handleRpc(
    const ff::cad::CadRpcRequestT& req,
    const std::string& resolvedCacheDir,
    ff::cad::CadRpcResponseT& resp
) {
    return impl_->handleRpc(req, resolvedCacheDir, resp);
}

}
