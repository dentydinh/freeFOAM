#pragma once

#include "cadRpcGenerated.h"
#include "cadmEncoder.hpp"
#include "engineCommon.hpp"
#include "occtBridge.hpp"
#include "smlibMath.hpp"
#include "smlibSession.hpp"
#include "stlLoader.hpp"

#include <SmApiFillets.h>
#include <SmApiGeneral.h>
#include <SmApiImportExport.h>
#include <SmApiPolygons.h>
#include <SmApiUsd.h>
#include <SmAttribute.h>
#include <SmBrepCutting.h>
#include <SmBrepData.h>
#include <SmCurveFilletExecutive.h>
#include <SmCutter.h>
#include <SmFeatureExecutive.h>
#include <SmFilletExecutive.h>
#include <SmFilletSolver.h>
#include <SmPoly.h>
#include <SmTrackTopologyChanges.h>

#include <algorithm>
#include <array>
#include <cmath>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <ctime>
#include <deque>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <list>
#include <memory>
#include <mutex>
#include <sstream>
#include <string>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <vector>

namespace ff {

namespace fs = std::filesystem;
namespace sm = ff::smlib;

struct PlaneFrame {
    Eigen::Vector3d origin = Eigen::Vector3d::Zero();
    Eigen::Vector3d xAxis = Eigen::Vector3d::UnitX();
    Eigen::Vector3d yAxis = Eigen::Vector3d::UnitY();
    Eigen::Vector3d normal = Eigen::Vector3d::UnitZ();

    SmAxis2Placement toPlacement() const {
        return SmAxis2Placement(sm::toSmPoint(origin), sm::toSmVec(xAxis), sm::toSmVec(yAxis));
    }
};

struct SmlibSession::Impl {
    struct CachedBodyTess {
        bool valid = false;
        uint64_t revision = 0;
        double tessAngleDeg = -1.0;
        std::vector<float> positions;
        std::vector<float> normals;
        std::vector<uint32_t> indices;
        std::vector<uint32_t> triLocalFaceIds;
        std::vector<uint32_t> edgeIndices;
        std::vector<uint32_t> edgeLocalIds;
        uint32_t localFaceCount = 0;
        uint32_t localEdgeCount = 0;
    };

    struct CachedBodyDiag {
        bool valid = false;
        uint64_t revision = 0;
        bool hasMass = false;
        sm::BrepDiag diag;
    };

    struct BodyEntry {
        uint32_t bodyId = 1;
        std::string name;
        std::string role = "solid";
        std::shared_ptr<SmBrep> brep;
        uint32_t firstFaceId = 0;
        uint32_t lastFaceId = 0;
        uint32_t firstEdgeId = 0;
        uint32_t edgeCountCached = 0;
        uint64_t revision = 1;
        bool tagsClean = false;
        bool edgesClean = false;
        std::shared_ptr<const CachedBodyTess> cachedTess;
        mutable std::shared_ptr<const CachedBodyDiag> cachedDiag;

        void ensureUniqueBrep() {
            if (brep && brep.use_count() > 1) {
                if (auto cloned = sm::cloneBrep(brep.get())) {
                    brep = std::move(cloned);
                }
            }
        }

        void markDirty() {
            ++revision;
            cachedTess.reset();
            cachedDiag.reset();
            tagsClean = false;
            edgesClean = false;
        }
    };

    struct CurveEntry {
        uint32_t curveId = 1;
        uint32_t groupId = 1;
        std::string label;
        std::unique_ptr<SmCurve> curve;
    };

    struct SessionSnapshot {
        std::vector<BodyEntry> bodies;
        std::vector<CurveEntry> curves;
        uint32_t nextBodyId = 1;
        uint32_t nextCurveId = 1;
        long nextTagOpId = 1;
        std::string sourceName;
        std::string chainHash;
        PlaneFrame lastSketchPlane;
    };

    struct RamCacheEntry {
        SessionSnapshot snap;
        std::vector<uint8_t> cadmBytes;
    };

    struct CadmWriteJob {
        fs::path path;
        std::vector<uint8_t> bytes;
    };

    class UndoTxn {
    public:
        explicit UndoTxn(Impl& owner)
            : owner_(owner)
            , hadState_(!owner.bodies_.empty() || !owner.curves_.empty()) {
            if (hadState_) {
                preSnap_ = owner_.captureSnapshotLocked();
            }
        }

        UndoTxn(const UndoTxn&) = delete;
        UndoTxn& operator=(const UndoTxn&) = delete;

        void commit() {
            if (committed_) return;
            committed_ = true;
            preSnap_.bodies.clear();
            preSnap_.curves.clear();
        }

        ~UndoTxn() {
            if (!committed_ && hadState_ && (!preSnap_.bodies.empty() || !preSnap_.curves.empty())) {
                owner_.restoreSnapshotLocked(std::move(preSnap_));
            }
        }

    private:
        Impl& owner_;
        bool hadState_ = false;
        bool committed_ = false;
        SessionSnapshot preSnap_;
    };

    struct OpOutcome {
        std::string note;
        ULONG openOverride = 0;
        bool hasOpenOverride = false;
        bool skipRebuildCadm = false;
        bool clampedLimit = false;
        bool hasClampedValue = false;
        double clampedValue = 0.0;
        uint32_t sectionCurveCount = 0;
        uint32_t offsetCurveCount = 0;
        uint32_t filletCurveCount = 0;
        uint32_t filletedCorners = 0;
        uint32_t boolean2dFaces = 0;
        uint32_t createdSurfaceBodyId = 0;
        std::vector<std::vector<std::array<double, 2>>> polylines2d;
        std::vector<std::array<double, 2>> intersectionPoints2d;
    };

    Impl() {
        SmApiCreateContext();
        SmApiUsdEnsurePluginRegistered();
        ioThread_ = std::thread([this]() {
            while (true) {
                CadmWriteJob job;
                {
                    std::unique_lock<std::mutex> lk(ioMu_);
                    ioCv_.wait(lk, [this]() { return ioStop_ || !ioQueue_.empty(); });
                    if (ioStop_ && ioQueue_.empty()) return;
                    job = std::move(ioQueue_.front());
                    ioQueue_.pop_front();
                }
                std::error_code ec;
                if (job.path.has_parent_path()) {
                    fs::create_directories(job.path.parent_path(), ec);
                }
                if (!job.bytes.empty()) {
                    fs::path tmpPath = job.path;
                    tmpPath += ".tmp";
                    bool wroteOk = false;
                    {
                        std::ofstream ofs(tmpPath, std::ios::binary | std::ios::trunc);
                        if (ofs) {
                            ofs.write(reinterpret_cast<const char*>(job.bytes.data()), static_cast<std::streamsize>(job.bytes.size()));
                            ofs.flush();
                            wroteOk = ofs.good();
                        }
                    }
                    if (wroteOk) {
                        ec.clear();
                        fs::rename(tmpPath, job.path, ec);
                        if (ec) {
                            ec.clear();
                            fs::remove(job.path, ec);
                            ec.clear();
                            fs::rename(tmpPath, job.path, ec);
                            if (ec) {
                                ec.clear();
                                fs::remove(tmpPath, ec);
                            }
                        }
                    } else {
                        ec.clear();
                        fs::remove(tmpPath, ec);
                    }
                }
            }
        });
    }

    ~Impl() {
        {
            std::lock_guard<std::mutex> lk(ioMu_);
            ioStop_ = true;
        }
        ioCv_.notify_all();
        if (ioThread_.joinable()) {
            ioThread_.join();
        }
    }

    Impl(const Impl&) = delete;
    Impl& operator=(const Impl&) = delete;

    SmlibSession::Summary summary() const;
    std::vector<uint8_t> currentCadm() const;
    void clearMemoryCache();
    bool handleRpc(
        const ff::cad::CadRpcRequestT& req,
        const std::string& resolvedCacheDir,
        ff::cad::CadRpcResponseT& resp
    );
    bool loadFromCache(
        const std::string& cacheDir,
        const std::string& chainHash,
        ff::cad::CadRpcResponseT& resp,
        std::string& err
    );
    bool probeFiles(
        const std::vector<std::string>& paths,
        ff::cad::CadRpcResponseT& resp,
        std::string& err
    ) const;
    bool importFiles(
        const std::vector<std::string>& paths,
        const std::string& cacheDir,
        const ff::cad::ImportOptsT& opts,
        ff::cad::CadRpcResponseT& resp,
        std::string& err
    );
    bool applyOperation(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        const std::string& cacheDir,
        ff::cad::CadRpcResponseT& resp,
        std::string& err
    );
    bool applyLiveOperation(
        ff::cad::LivePhase phase,
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        const std::string& cacheDir,
        ff::cad::CadRpcResponseT& resp,
        std::string& err
    );
    bool applyOperationLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        const std::string& cacheDir,
        ff::cad::CadRpcResponseT& resp,
        std::string& err
    );

    bool tryHandlePolyStlOpLocked(ff::cad::CadOpCode opCode, const ff::cad::CadOpParamsT& params, ff::cad::CadRpcResponseT& resp, std::string& err, bool& handled);
    bool tryHandleReadOnlyOpLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        ff::cad::CadRpcResponseT& resp,
        std::string& err,
        bool& handled
    );
    void populateResponseMetaLocked(
        ff::cad::CadRpcResponseT& resp,
        const std::string& note,
        bool hasOpenOverride = false,
        ULONG openOverride = 0,
        bool includeMass = false
    ) const;
    void exportSessionCurves2dLocked(
        const PlaneFrame& pf,
        std::vector<std::vector<std::array<double, 2>>>& outPolys
    ) const;
    void exportSessionCurves2dToRespLocked(
        const PlaneFrame& pf,
        ff::cad::CadRpcResponseT& resp
    ) const;
    void replaceActiveGroupCurvesLocked(
        uint32_t groupId,
        const std::string& label,
        std::vector<std::unique_ptr<SmCurve>>&& newCurves
    );
    void putRamCacheLocked(const std::string& key);
    void enqueueCadmWrite(const fs::path& path, std::vector<uint8_t> bytes);
    void applyOutcomeToResponse(const OpOutcome& outcome, ff::cad::CadRpcResponseT& resp) const;
    bool rebuildCadmLocked(std::vector<uint8_t>& outCadm, std::string& err);

    bool tryHandleSketchOpLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        OpOutcome& outcome,
        std::string& err,
        bool& handled
    );

    bool tryHandleModelingOpLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        const std::string& nextKey,
        ff::cad::CadRpcResponseT& resp,
        OpOutcome& outcome,
        std::string& err,
        bool& handled
    );
    bool tryHandlePrimitivesOpLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        const std::string& nextKey,
        ff::cad::CadRpcResponseT& resp,
        OpOutcome& outcome,
        std::string& err,
        bool& handled
    );
    bool tryHandlePullShellOpLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        OpOutcome& outcome,
        std::string& err,
        bool& handled
    );
    bool tryHandleBooleanFluidOpLocked(
        ff::cad::CadOpCode opCode,
        const ff::cad::CadOpParamsT& params,
        OpOutcome& outcome,
        std::string& err,
        bool& handled
    );

    static const char* opCodeName(ff::cad::CadOpCode code) {
        const char* nm = ff::cad::EnumNameCadOpCode(code);
        return (nm && *nm) ? nm : "Unknown";
    }

    static PlaneFrame parseAxisPlane(
        const ff::cad::CadOpParamsT& p,
        const Eigen::Vector3d& defaultOrigin = Eigen::Vector3d::Zero(),
        const Eigen::Vector3d& defaultNormal = Eigen::Vector3d::UnitZ()
    ) {
        PlaneFrame pf;
        pf.origin = sm::optFbVec3(p.origin, p.hasOrigin, defaultOrigin);
        const Eigen::Vector3d rawNorm = sm::optFbVec3(p.normal, p.hasNormal, defaultNormal);
        pf.normal = sm::safeNormalized(rawNorm, defaultNormal);
        if (p.hasXAxis && p.xAxis) {
            const Eigen::Vector3d xh = sm::toEigen(*p.xAxis);
            const Eigen::Vector3d proj = xh - xh.dot(pf.normal) * pf.normal;
            if (proj.norm() > 1e-9) {
                pf.xAxis = proj.normalized();
                pf.yAxis = pf.normal.cross(pf.xAxis).normalized();
                return pf;
            }
        }
        sm::orthonormalBasis(pf.normal, pf.xAxis, pf.yAxis, pf.normal);
        return pf;
    }

    static SmAxis2Placement parseSketchPlane(const ff::cad::CadOpParamsT& p) {
        return parseAxisPlane(p, Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitZ()).toPlacement();
    }

    BodyEntry* findBodyLocked(uint32_t bid) {
        if (bid == 0) return bodies_.empty() ? nullptr : &bodies_[0];
        for (auto& b : bodies_) {
            if (b.bodyId == bid) return &b;
        }
        return nullptr;
    }

    BodyEntry* resolveTargetBodyLocked(const ff::cad::CadOpParamsT& p) {
        return findBodyLocked(p.bodyId);
    }

    static std::vector<SmFace*> findFacesByGlobalIdsLocked(
        SmBrep* brep,
        uint32_t firstFaceId,
        const std::unordered_set<uint32_t>& wantIds
    ) {
        std::vector<SmFace*> out;
        if (!brep || wantIds.empty()) return out;
        SmTArray<SmFace*> allFaces;
        SmApiGetFaces(brep, allFaces);
        for (ULONG i = 0; i < allFaces.GetSize(); ++i) {
            if (!allFaces[i]) continue;
            const uint32_t gFid = (firstFaceId > 0)
                ? (firstFaceId + static_cast<uint32_t>(i))
                : static_cast<uint32_t>(i + 1);
            if (wantIds.count(gFid)) {
                out.push_back(allFaces[i]);
            }
        }
        return out;
    }

    void addBodyLocked(std::shared_ptr<SmBrep> brep, const std::string& name, const std::string& role) {
        if (!brep) return;
        BodyEntry e;
        e.bodyId = nextBodyId_++;
        e.name = name.empty() ? ("Body_" + std::to_string(e.bodyId)) : name;
        e.role = role.empty() ? "solid" : role;
        e.brep = std::move(brep);
        bodies_.push_back(std::move(e));
    }

    void setSingleBodyLocked(std::shared_ptr<SmBrep> brep, const std::string& name, const std::string& role) {
        bodies_.clear();
        nextBodyId_ = 1;
        addBodyLocked(std::move(brep), name, role);
    }

    static std::unique_ptr<SmCurve> cloneCurve(const SmCurve* src) {
        if (!src) return nullptr;
        const SmContext* ctx = src->GetContext();
        if (!ctx) ctx = SmApiGetOrCreateContext();
        SmCurve* raw = nullptr;
        if (src->Copy(*ctx, raw) != SM_SUCCESS || !raw) return nullptr;
        return std::unique_ptr<SmCurve>(raw);
    }

    static void attachEdgeIdAttr(SmEdge* edge, uint32_t edgeId) {
        if (!edge || edgeId == 0) return;
        if (SmAttribute* prev = edge->FindAttribute(SM_AI_USER_2)) {
            edge->RemoveAttribute(prev, FALSE);
        }
        SmTArray<long> longs;
        longs.Add(static_cast<long>(edgeId));
        SmTArray<double> doubles;
        SmTArray<char> chars;
        const SmContext* ctx = edge->GetContext();
        if (!ctx) ctx = SmApiGetOrCreateContext();
        auto* attr = new (*ctx) SmGenericAttribute(SM_AI_USER_2, SM_AB_COPY, longs, doubles, chars);
        edge->AddAttribute(attr);
    }

    static uint32_t readEdgeIdAttr(const SmEdge* edge) {
        if (!edge) return 0;
        SmAttribute* raw = edge->FindAttribute(SM_AI_USER_2);
        if (!raw || raw->GetNumLongElements() < 1) return 0;
        const long* longs = raw->GetLongElementsAddress();
        if (!longs || longs[0] <= 0) return 0;
        return static_cast<uint32_t>(longs[0]);
    }

    static bool isConstructionCurveLabel(const std::string& label) {
        return label == "construction"
            || label.rfind("construction:", 0) == 0
            || label.rfind("Construction", 0) == 0;
    }

    bool areCurvesClosedLocked() const {
        if (curves_.empty()) return false;
        const uint32_t activeGroup = curves_.back().groupId;
        sm::SmCurvePool pool;
        for (const auto& ce : curves_) {
            if (!ce.curve) continue;
            if (ce.groupId != activeGroup) continue;
            if (isConstructionCurveLabel(ce.label)) continue;
            if (auto cloned = cloneCurve(ce.curve.get())) {
                pool.addCurve(cloned.release());
            }
        }
        if (pool.curves.GetSize() == 0) return false;
        SmBrep* rawFace = nullptr;
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiCreatePlanarFaces(pool.curves, rawFace);
        });
        if (st == SM_SUCCESS && rawFace) {
            pool.releaseAll();
            std::unique_ptr<SmBrep> probe(rawFace);
            SmTArray<SmFace*> faces;
            SmApiGetFaces(probe.get(), faces);
            return faces.GetSize() > 0;
        }
        return false;
    }

    static SessionSnapshot cloneSnapshot(const SessionSnapshot& src) {
        SessionSnapshot dst;
        dst.nextBodyId = src.nextBodyId;
        dst.nextCurveId = src.nextCurveId;
        dst.nextTagOpId = src.nextTagOpId;
        dst.sourceName = src.sourceName;
        dst.chainHash = src.chainHash;
        dst.lastSketchPlane = src.lastSketchPlane;
        dst.bodies = src.bodies;
        dst.curves.reserve(src.curves.size());
        for (const auto& ce : src.curves) {
            if (auto cc = cloneCurve(ce.curve.get())) {
                CurveEntry e;
                e.curveId = ce.curveId;
                e.groupId = ce.groupId;
                e.label = ce.label;
                e.curve = std::move(cc);
                dst.curves.push_back(std::move(e));
            }
        }
        return dst;
    }

    SessionSnapshot captureSnapshotLocked() const {
        SessionSnapshot snap;
        snap.nextBodyId = nextBodyId_;
        snap.nextCurveId = nextCurveId_;
        snap.nextTagOpId = nextTagOpId_;
        snap.sourceName = sourceName_;
        snap.chainHash = chainHash_;
        snap.lastSketchPlane = lastSketchPlane_;
        snap.bodies = bodies_;
        snap.curves.reserve(curves_.size());
        for (const auto& ce : curves_) {
            if (auto cc = cloneCurve(ce.curve.get())) {
                CurveEntry e;
                e.curveId = ce.curveId;
                e.groupId = ce.groupId;
                e.label = ce.label;
                e.curve = std::move(cc);
                snap.curves.push_back(std::move(e));
            }
        }
        return snap;
    }

    void restoreSnapshotLocked(SessionSnapshot&& snap) {
        bodies_ = std::move(snap.bodies);
        curves_ = std::move(snap.curves);
        nextBodyId_ = snap.nextBodyId;
        nextCurveId_ = snap.nextCurveId;
        nextTagOpId_ = snap.nextTagOpId;
        sourceName_ = std::move(snap.sourceName);
        chainHash_ = std::move(snap.chainHash);
        lastSketchPlane_ = snap.lastSketchPlane;
    }

    void clearLiveTxnLocked() {
        liveTxnActive_ = false;
        liveBaseSnap_.bodies.clear();
        liveBaseSnap_.curves.clear();
        liveBaseCadm_.clear();
    }

    static bool createPaddedBoundingBoxBrep(
        const Eigen::AlignedBox3d& baseBox,
        const Eigen::Vector3d& padNeg,
        const Eigen::Vector3d& padPos,
        const std::string& shape,
        std::unique_ptr<SmBrep>& outEnv,
        std::string& err
    ) {
        const Eigen::AlignedBox3d box(baseBox.min() - padNeg, baseBox.max() + padPos);
        const Eigen::Vector3d ext = box.sizes().cwiseMax(Eigen::Vector3d::Constant(1e-3));
        const Eigen::Vector3d ctr = box.center();
        if (shape == "cylinder") {
            const double r = std::max(0.05, 0.5 * std::max(ext.x(), ext.y()));
            return sm::createPrimitiveBrep("cylinder", Eigen::Vector3d(ctr.x(), ctr.y(), box.min().z()), ext, r, 0.0, outEnv, err);
        }
        return sm::createPrimitiveBrep("box", box.min(), ext, 0.0, 0.0, outEnv, err);
    }

    bool importUsdBrepLocked(const std::string& usdPath, const std::string& stem, bool append, std::string& err);
    bool applyBrepScaleAndOriginLocked(size_t startIdx, double siScale, const std::string& originMode, std::string& err);
    void writeCacheLocked(const std::string& cacheDir, const std::string& hash, bool writeSmb);
    bool writePartSmbFileLocked(const std::string& path);
    bool exportNamedStlLocked(
        const std::string& path,
        double angleDeg,
        const std::string& patchSpec,
        const std::vector<uint32_t>& hiddenBodies,
        size_t& outTriCount,
        std::string& err
    );
    void stampUntaggedFacesLocked(long opTagId);
    void syncFaceRangesAndNextTagLocked();
    void stampEdgeIdsLocked();

    static uint64_t packFaceTag(long primaryId, long primaryOrdinal, long secondaryType, long secondaryId);
    static uint64_t readFaceTag(const SmFace* face);
    static bool readPartSmbFile(const std::string& path, std::vector<BodyEntry>& outBodies, std::vector<CurveEntry>& outCurves);
    static bool readBinaryFile(const fs::path& p, std::vector<uint8_t>& out);
    static void ensureCacheDirs(const std::string& cacheDir);
    static bool runExternalTool(const char* envVar, const char* defaultExe, const std::string& inPath, const std::string& outPath, std::string& err);
    static double unitToSiScale(const std::string& unit);
    static std::string hashToHex(uint64_t h);
    static std::string fnv1a64Hex(const uint8_t* data, size_t len);
    static std::string fnv1a64Str(const std::string& s);
    static std::string hashOpParams(ff::cad::CadOpCode opCode, const ff::cad::CadOpParamsT& params);
    static std::string sanitizeCacheStem(const std::string& rawName);
    static std::string localTimestampCompact();
    static std::string findExistingCacheKey(const fs::path& dir, const std::string& hash8, const std::string& ext);
    std::string resolveOrMakeCacheKeyInDir(const fs::path& dir, const std::string& rawStem, const std::string& hash16, const std::string& ext) const;
    std::string resolveOrMakeCacheKey(const std::string& cacheDir, const char* subDir, const std::string& rawStem, const std::string& hash16, const std::string& ext) const;

    mutable std::mutex mu_;
    std::vector<BodyEntry> bodies_;
    std::vector<CurveEntry> curves_;
    uint32_t nextBodyId_ = 1;
    uint32_t nextCurveId_ = 1;
    long nextTagOpId_ = 1;
    double tessAngleDeg_ = 15.0;
    std::string sourceName_;
    std::string sourceHash_;
    std::string chainHash_;
    CadmMeshData lastMesh_;
    std::vector<uint8_t> currentCadm_;
    PlaneFrame lastSketchPlane_;
    bool liveTxnActive_ = false;
    SessionSnapshot liveBaseSnap_;
    std::vector<uint8_t> liveBaseCadm_;
    std::list<std::string> ramCacheOrder_;
    std::unordered_map<std::string, RamCacheEntry> ramCache_;
    mutable std::unordered_map<std::string, std::string> cacheKeyByHash8_;
    std::mutex ioMu_;
    std::condition_variable ioCv_;
    std::deque<CadmWriteJob> ioQueue_;
    bool ioStop_ = false;
    std::thread ioThread_;
    std::vector<std::unique_ptr<SmPolyBrep>> polyStlShells_;
    std::string activeStlPath_;
    std::vector<std::string> activeStlPaths_;
    double activeStlScale_ = 1.0;
    double activeStlFeatureAngleDeg_ = 30.0;
    bool activeStlKeepSolids_ = true;
    std::string activeStlOriginMode_;
};

bool buildPolyBrepFromCadm(const CadmMeshData& mesh, std::unique_ptr<SmPolyBrep>& outPoly);

}
