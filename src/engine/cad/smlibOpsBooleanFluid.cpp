#include "smlibModelingHelpers.hpp"
#include <queue>

namespace ff {

using namespace ff::modeling;

namespace {

bool extractFiniteVoidOrCappedRegions(
    SmBrep* work,
    const std::unordered_set<SmFace*>& newCapFaces,
    std::vector<SmRegion*>& outRegions
) {
    outRegions.clear();
    if (!work) return false;
    work->SetRegionIsVoidFlagsForNestedSolids();
    SmTArray<SmRegion*> regions;
    work->GetRegions(regions);

    std::vector<SmRegion*> voidRegions;
    std::vector<SmRegion*> cappedRegions;
    for (ULONG i = 0; i < regions.GetSize(); ++i) {
        SmRegion* r = regions[i];
        if (!r || r->IsInfiniteRegion() == TRUE) continue;
        if (r->IsVoid() == TRUE) {
            voidRegions.push_back(r);
            continue;
        }
        if (!newCapFaces.empty()) {
            bool touchesCap = false;
            SmTArray<SmShell*> rShells;
            r->GetShells(rShells);
            for (ULONG si = 0; si < rShells.GetSize() && !touchesCap; ++si) {
                if (!rShells[si]) continue;
                SmTArray<SmFaceuse*> rFus;
                rShells[si]->GetFaceuses(rFus);
                for (ULONG fi = 0; fi < rFus.GetSize(); ++fi) {
                    SmFace* f = rFus[fi] ? rFus[fi]->GetFace() : nullptr;
                    if (f && newCapFaces.count(f)) {
                        touchesCap = true;
                        break;
                    }
                }
            }
            if (touchesCap) {
                cappedRegions.push_back(r);
            }
        }
    }

    if (!voidRegions.empty()) {
        outRegions = std::move(voidRegions);
        return true;
    }
    if (!cappedRegions.empty()) {
        outRegions = std::move(cappedRegions);
        return true;
    }
    return false;
}

void removeShareProvAttrs(SmBrep* brep) {
    if (!brep) return;
    SmTArray<SmFace*> faces;
    SmApiGetFaces(brep, faces);
    for (ULONG i = 0; i < faces.GetSize(); ++i) {
        SmFace* f = faces[i];
        if (!f) continue;
        SmTArray<SmAttribute*> attrs;
        f->GetAttributes(attrs);
        for (ULONG ai = 0; ai < attrs.GetSize(); ++ai) {
            SmAttribute* attr = attrs[ai];
            if (attr && attr->GetAttributeID() == SM_AI_USER_3) {
                f->RemoveAttribute(attr, FALSE);
            }
        }
    }
}

void tagFacesForShareTopology(SmBrep* brep, long bodyId) {
    if (!brep) return;
    const SmContext* ctx = brep->GetContext();
    if (!ctx) ctx = SmApiGetOrCreateContext();
    SmTArray<SmFace*> faces;
    SmApiGetFaces(brep, faces);
    for (ULONG i = 0; i < faces.GetSize(); ++i) {
        SmFace* f = faces[i];
        if (!f) continue;
        if (SmAttribute* prev = f->FindAttribute(SM_AI_USER_3)) {
            f->RemoveAttribute(prev, FALSE);
        }
        auto* tag = new (*ctx) SmTagAttribute(
            SM_AI_USER_3, bodyId, 0, SM_TI_ORDINAL, 0, 0, 0, 0, 0, SM_AB_COPY
        );
        f->AddAttribute(tag);
    }
}

struct ShareRegCandidate {
    std::unique_ptr<SmBrep> brep;
    ULONG totalFaces = 0;
    double volumeM3 = 0.0;
    std::vector<ULONG> votes;
    std::vector<ULONG> exclusiveVotes;
};

}

bool SmlibSession::Impl::tryHandleBooleanFluidOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    OpOutcome& outcome,
    std::string& err,
    bool& handled
) {
    handled = false;

    if (opCode == ff::cad::CadOpCode::CombineBoolean) {
        handled = true;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid. Create Primitive/Enclosure or import CAD first.";
            return false;
        }
        const std::string& mode = params.mode;
        const uint32_t targetId = params.targetBodyId;
        const uint32_t toolId = params.toolBodyId;
        const std::string& prim = params.primitive;

        if (bodies_.size() >= 2 && (toolId != 0 || prim.empty())) {
            BodyEntry* tgt = targetId ? findBodyLocked(targetId) : &bodies_[0];
            BodyEntry* tl = toolId ? findBodyLocked(toolId) : &bodies_[1];
            if (!tgt || !tl || tgt == tl) {
                err = "Invalid targetBodyId/toolBodyId for multi-body CombineBoolean.";
                return false;
            }
            auto toolClone = sm::cloneBrep(tl->brep.get());
            if (!toolClone) {
                err = "SmApiBrepCopy failed for tool body";
                return false;
            }
            if (!sm::applyBooleanOnBody(tgt->brep, toolClone, mode, err)) return false;
            tgt->markDirty();
            if (!params.keepTool) {
                const uint32_t rmId = tl->bodyId;
                bodies_.erase(std::remove_if(bodies_.begin(), bodies_.end(), [&](const BodyEntry& b) { return b.bodyId == rmId; }), bodies_.end());
            }
            outcome.note = "Multi-Body SMLib Boolean " + mode;
        } else {
            BodyEntry* tgt = resolveTargetBodyLocked(params);
            if (!tgt || !tgt->brep) {
                err = "No active target SMLib B-Rep solid for Boolean.";
                return false;
            }
            Eigen::AlignedBox3d bb;
            if (!sm::brepBoundingBox(tgt->brep.get(), bb)) {
                err = "Failed querying B-Rep bounding box";
                return false;
            }
            const double ratio = std::clamp((params.sizeRatio > 1e-6) ? params.sizeRatio : 0.25, 0.05, 2.0);
            const Eigen::Vector3d off = sm::optFbVec3(params.centerOffset, params.hasCenterOffset, Eigen::Vector3d::Zero());
            const Eigen::Vector3d ext = bb.sizes().cwiseMax(Eigen::Vector3d::Constant(0.05));
            const Eigen::Vector3d ctr = bb.center() + off;

            std::unique_ptr<SmBrep> tool;
            if (prim == "box") {
                const Eigen::Vector3d s = ext * ratio;
                if (!sm::createPrimitiveBrep("box", ctr - 0.5 * s, s, 0.0, 0.0, tool, err)) return false;
            } else if (prim == "sphere") {
                const double r = 0.5 * ratio * ext.minCoeff();
                if (!sm::createPrimitiveBrep("sphere", ctr, ext, r, 0.0, tool, err)) return false;
            } else {
                const double r = 0.5 * ratio * std::min(ext.x(), ext.y());
                const double h = ext.z() * 1.4;
                if (!sm::createPrimitiveBrep("cylinder", Eigen::Vector3d(ctr.x(), ctr.y(), bb.min().z() - 0.2 * ext.z() + off.z()), Eigen::Vector3d(r * 2.0, r * 2.0, h), r, 0.0, tool, err)) {
                    return false;
                }
            }
            if (!sm::applyBooleanOnBody(tgt->brep, tool, mode, err)) return false;
            tgt->markDirty();
            outcome.note = "SMLib Boolean " + mode;
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SplitBody || opCode == ff::cad::CadOpCode::SplitFaceByPlane) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid to split.";
            return false;
        }
        Eigen::AlignedBox3d bb;
        sm::brepBoundingBox(target->brep.get(), bb);
        const PlaneFrame pf = parseAxisPlane(params, bb.center(), Eigen::Vector3d::UnitX());
        const double tol = sm::computeModelTol(target->brep.get());

        if (opCode == ff::cad::CadOpCode::SplitBody) {
            auto halfNeg = sm::cloneBrep(target->brep.get());
            std::unique_ptr<SmBrep> halfPos;
            if (params.keepBoth) {
                halfPos = sm::cloneBrep(target->brep.get());
            }
            if (!halfNeg) {
                err = "SmApiBrepCopy failed for SplitBody.";
                return false;
            }
            if (!splitBrepHalfWithPlane(halfNeg, pf.origin, pf.normal, tol, err)) {
                return false;
            }
            if (params.keepBoth) {
                if (!halfPos) {
                    err = "SmApiBrepCopy failed for SplitBody second half.";
                    return false;
                }
                std::string errB;
                if (!splitBrepHalfWithPlane(halfPos, pf.origin, -pf.normal, tol, errB)) {
                    err = "SplitBody second half failed: " + errB;
                    return false;
                }
            }
            const std::string baseName = target->name;
            const std::string baseRole = target->role;
            target->brep = std::move(halfNeg);
            target->markDirty();
            if (params.keepBoth && halfPos) {
                addBodyLocked(std::move(halfPos), baseName + "_SplitB", baseRole);
            }
            outcome.note = "Watertight SplitBody (SmBrepCutting + SmPlaneCutter)";
        } else {
            auto work = sm::cloneBrep(target->brep.get());
            if (!work) {
                err = "SmApiBrepCopy failed for SplitFaceByPlane.";
                return false;
            }
            std::unordered_set<uint32_t> targetFids;
            if (!params.faceIds.empty()) {
                for (uint32_t fid : params.faceIds) {
                    if (fid != 0) targetFids.insert(fid);
                }
            } else if (params.faceId != 0) {
                targetFids.insert(params.faceId);
            }

            SmTArray<SmFace*> subsetFaces;
            if (!targetFids.empty()) {
                for (SmFace* f : findFacesByGlobalIdsLocked(work.get(), target->firstFaceId, targetFids)) {
                    subsetFaces.Add(f);
                }
                if (subsetFaces.GetSize() == 0) {
                    err = "SplitFaceByPlane: requested faceId(s) not found on target body.";
                    return false;
                }
            }

            SmPlaneCutter cutter(sm::toSmPoint(pf.origin), sm::toSmVec(pf.normal));
            SmTemporaryChangeValue<SmBoolean> editGuard(work->m_bEditingEnabled, TRUE);
            SmBrepCutting cutting(work.get());
            const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
                return cutting.DoCut(&cutter, tol, FALSE, targetFids.empty() ? nullptr : &subsetFaces);
            });
            if (st != SM_SUCCESS) {
                err = "SmBrepCutting::DoCut SplitFaceByPlane failed (" + sm::statusToString(st) + ")";
                return false;
            }
            SmTArray<SmFace*> afterFaces;
            SmApiGetFaces(work.get(), afterFaces);
            if (afterFaces.GetSize() == 0) {
                err = "SplitFaceByPlane produced empty B-Rep.";
                return false;
            }
            target->brep = std::move(work);
            target->markDirty();
            outcome.note = targetFids.empty()
                ? "SplitFaceByPlane (SmBrepCutting + SmPlaneCutter)"
                : ("SplitFaceByPlane subset=" + std::to_string(subsetFaces.GetSize()));
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::ExtractFluidVolume) {
        handled = true;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid for Volume Extract.";
            return false;
        }
        const bool explicitInternal = (params.extractMode == "internal");
        const bool explicitExternal = (params.extractMode == "external");
        bool wantInternal = explicitInternal;
        if (!explicitInternal && !explicitExternal) {
            BodyEntry* target = resolveTargetBodyLocked(params);
            if (!target) {
                err = "No active SMLib B-Rep solid for Volume Extract.";
                return false;
            }
            const auto baseDiag = sm::computeBrepDiag(target->brep.get());
            wantInternal = (!params.capFaceIds.empty() || baseDiag.openEdgeCount > 0);
        }

        if (wantInternal) {
            BodyEntry* target = resolveTargetBodyLocked(params);
            if (!target) {
                err = "No active SMLib B-Rep solid for internal Volume Extract.";
                return false;
            }
            auto work = sm::cloneBrep(target->brep.get());
            if (!work) {
                err = "SmApiBrepCopy failed for internal ExtractFluidVolume.";
                return false;
            }
            const double tol = sm::computeModelTol(work.get());
            SmTemporaryChangeValue<SmBoolean> editGuard(work->m_bEditingEnabled, TRUE);

            ULONG capsAdded = 0;
            std::unordered_set<SmFace*> newCapFaces;
            if (!params.capFaceIds.empty()) {
                const std::unordered_set<uint32_t> capSet(params.capFaceIds.begin(), params.capFaceIds.end());
                for (SmFace* f : findFacesByGlobalIdsLocked(work.get(), target->firstFaceId, capSet)) {
                    SmTArray<ULONG> cnts;
                    SmTArray<SmEdge*> bEdges;
                    SmTArray<SmOrientType> orients;
                    if (SmApiFaceGetBoundaryLoops(f, cnts, bEdges, orients) == SM_SUCCESS && cnts.GetSize() > 0) {
                        if (cnts.GetSize() >= 2) {
                            ULONG offset = cnts[0];
                            for (ULONG li = 1; li < cnts.GetSize(); ++li) {
                                const ULONG nLoop = cnts[li];
                                std::vector<SmEdge*> loopEdges;
                                loopEdges.reserve(nLoop);
                                for (ULONG k = 0; k < nLoop && (offset + k) < bEdges.GetSize(); ++k) {
                                    if (bEdges[offset + k]) loopEdges.push_back(bEdges[offset + k]);
                                }
                                offset += nLoop;
                                if (capFaceLoopOnBrep(work.get(), loopEdges, tol, &newCapFaces)) {
                                    ++capsAdded;
                                }
                            }
                        } else {
                            std::vector<SmEdge*> lamEdges;
                            for (ULONG k = 0; k < bEdges.GetSize(); ++k) {
                                if (bEdges[k] && bEdges[k]->IsLamina() == TRUE) {
                                    lamEdges.push_back(bEdges[k]);
                                }
                            }
                            ULONG faceCaps = 0;
                            if (capCoplanarEdgesOnBrep(work.get(), lamEdges, tol, faceCaps, &newCapFaces)) {
                                capsAdded += faceCaps;
                            }
                        }
                    }
                }
            }
            if (capsAdded == 0) {
                std::vector<SmEdge*> allLam;
                SmTArray<SmEdge*> allEdges;
                SmApiGetEdges(work.get(), allEdges);
                for (ULONG i = 0; i < allEdges.GetSize(); ++i) {
                    if (allEdges[i] && allEdges[i]->IsLamina() == TRUE) {
                        allLam.push_back(allEdges[i]);
                    }
                }
                ULONG lamCaps = 0;
                if (capCoplanarEdgesOnBrep(work.get(), allLam, tol, lamCaps, &newCapFaces)) {
                    capsAdded += lamCaps;
                }
            }
            if (capsAdded > 0) {
                ULONG stitched = 0, lamina = 0;
                double maxV = 0.0, maxE = 0.0;
                const double stitchTol = std::max(sm::computeModelTol(work.get()), tol * 10.0);
                ff::seh::guardStatus([&] {
                    return SmApiStitchAdvanced(work.get(), stitchTol, TRUE, TRUE, FALSE, TRUE, stitched, lamina, maxV, maxE);
                });
            }

            std::vector<SmRegion*> fluidRegions;
            if (!extractFiniteVoidOrCappedRegions(work.get(), newCapFaces, fluidRegions) || fluidRegions.empty()) {
                err = "ExtractFluidVolume(internal): no enclosed fluid cavity/void region found.";
                return false;
            }

            std::vector<std::unique_ptr<SmBrep>> extracted;
            extracted.reserve(fluidRegions.size());
            for (SmRegion* reg : fluidRegions) {
                SmBrep* extractedRaw = nullptr;
                const bool got = ff::seh::guardBool([&] {
                    work->GetBrepFromRegion(reg, extractedRaw);
                    return extractedRaw != nullptr;
                });
                if (!got || !extractedRaw) continue;
                std::unique_ptr<SmBrep> regOwner(extractedRaw);
                sm::ensureWatertightSolid(regOwner);
                const auto d = sm::computeBrepDiag(regOwner.get());
                if (d.faceCount > 0 && d.volumeM3 > sm::kZeroEps) {
                    extracted.push_back(std::move(regOwner));
                }
            }
            if (extracted.empty()) {
                err = "ExtractFluidVolume(internal): extracted void regions were empty/degenerate.";
                return false;
            }
            if (extracted.size() > 1 && params.hasPoint && params.point) {
                const Eigen::Vector3d seedPt = sm::toEigen(*params.point);
                const SmPoint3d smSeed = sm::toSmPoint(seedPt);
                size_t bestIdx = 0;
                bool foundInside = false;
                double bestDist = 1e300;
                for (size_t i = 0; i < extracted.size(); ++i) {
                    Eigen::AlignedBox3d bb;
                    const bool inBb = sm::brepBoundingBox(extracted[i].get(), bb) && bb.contains(seedPt);
                    SmPoint3d closest(0, 0, 0);
                    double dist = 1e300;
                    const SmApiStatus cpSt = ff::seh::guardStatus([&] {
                        return SmApiBrepClosestPoint(extracted[i].get(), smSeed, closest, dist);
                    });
                    if (cpSt != SM_SUCCESS || !std::isfinite(dist)) continue;
                    bool isInside = false;
                    if (inBb) {
                        SmFace* nearFace = nullptr;
                        if (ff::seh::guardStatus([&] { return SmApiFindFaces(extracted[i].get(), closest, nearFace); }) == SM_SUCCESS && nearFace) {
                            SmPoint3d fp(0, 0, 0);
                            Eigen::Vector3d fNorm = Eigen::Vector3d::Zero();
                            std::string fk;
                            double fr = 0.0;
                            if (sm::evaluateFaceFrame(nearFace, &closest, fp, fNorm, fk, fr)) {
                                if ((seedPt - sm::toEigen(closest)).dot(fNorm) <= 1e-6) {
                                    isInside = true;
                                }
                            }
                        }
                    }
                    if (isInside && (!foundInside || dist < bestDist)) {
                        foundInside = true;
                        bestDist = dist;
                        bestIdx = i;
                    } else if (!foundInside && dist < bestDist) {
                        bestDist = dist;
                        bestIdx = i;
                    }
                }
                std::unique_ptr<SmBrep> chosen = std::move(extracted[bestIdx]);
                extracted.clear();
                extracted.push_back(std::move(chosen));
            }
            for (size_t i = 0; i < extracted.size(); ++i) {
                const std::string nm = (extracted.size() == 1)
                    ? "Extracted_Internal_Fluid"
                    : ("Extracted_Internal_Fluid_" + std::to_string(i + 1));
                addBodyLocked(std::move(extracted[i]), nm, "fluid");
            }
            outcome.note = "ExtractFluidVolume(internal) regions=" + std::to_string(extracted.size())
                + " caps=" + std::to_string(capsAdded)
                + " (SetRegionIsVoidFlagsForNestedSolids)";
            return true;
        }

        std::vector<size_t> solidIndices;
        if (!params.allBodies && params.targetBodyId != 0) {
            for (size_t i = 0; i < bodies_.size(); ++i) {
                if (bodies_[i].bodyId == params.targetBodyId && bodies_[i].brep) {
                    solidIndices.push_back(i);
                    break;
                }
            }
            if (solidIndices.empty()) {
                err = "ExtractFluidVolume(external): requested targetBodyId not found.";
                return false;
            }
        } else {
            for (size_t i = 0; i < bodies_.size(); ++i) {
                if (!bodies_[i].brep) continue;
                if (bodies_[i].role == "fluid" || bodies_[i].role == "enclosure") continue;
                const auto d = sm::computeBrepDiag(bodies_[i].brep.get());
                if (d.isSolid) {
                    solidIndices.push_back(i);
                }
            }
            if (solidIndices.empty()) {
                for (size_t i = 0; i < bodies_.size(); ++i) {
                    if (bodies_[i].brep) solidIndices.push_back(i);
                }
            }
        }
        if (solidIndices.empty()) {
            err = "ExtractFluidVolume(external): no solid bodies to subtract.";
            return false;
        }

        Eigen::AlignedBox3d allBox;
        for (size_t idx : solidIndices) {
            Eigen::AlignedBox3d bb;
            if (sm::brepBoundingBox(bodies_[idx].brep.get(), bb) && !bb.isEmpty()) {
                allBox.extend(bb);
            }
        }
        if (allBox.isEmpty()) {
            err = "Failed querying B-Rep bounding box";
            return false;
        }
        const double defaultEps = 1e-3 * std::max(0.1, allBox.sizes().maxCoeff());
        Eigen::Vector3d padNeg(defaultEps, defaultEps, defaultEps);
        Eigen::Vector3d padPos(defaultEps, defaultEps, defaultEps);
        if (!params.padding.empty()) {
            std::array<double, 6> padArr = {0.0, 0.0, 0.0, 0.0, 0.0, 0.0};
            for (size_t i = 0; i < std::min<size_t>(6, params.padding.size()); ++i) {
                padArr[i] = std::max(0.0, params.padding[i]);
            }
            padNeg = Eigen::Vector3d(padArr[0], padArr[2], padArr[4]);
            padPos = Eigen::Vector3d(padArr[1], padArr[3], padArr[5]);
        }
        const std::string envShape = params.shape.empty() ? "box" : params.shape;
        std::unique_ptr<SmBrep> env;
        if (!createPaddedBoundingBoxBrep(allBox, padNeg, padPos, envShape, env, err)) return false;

        for (size_t idx : solidIndices) {
            auto solidCopy = sm::cloneBrep(bodies_[idx].brep.get());
            if (!solidCopy) {
                err = "ExtractFluidVolume(external): SmApiBrepCopy failed for body '" + bodies_[idx].name + "'.";
                return false;
            }
            std::string bErr;
            if (!sm::applyBooleanOnBody(env, solidCopy, "subtract", bErr)) {
                err = "ExtractFluidVolume(external) subtract failed on body '" + bodies_[idx].name + "': " + bErr;
                return false;
            }
        }
        {
            ULONG stitched = 0, lamina = 0;
            bool improved = false;
            std::string hErr;
            sm::healBrepWithRegressionGate(env, true, sm::computeModelTol(env.get()), stitched, lamina, improved, hErr);
        }
        if (params.keepTargetBody) {
            addBodyLocked(std::move(env), "Extracted_Fluid", "fluid");
        } else {
            setSingleBodyLocked(std::move(env), "Extracted_Fluid", "fluid");
        }
        outcome.note = "Extracted external fluid volume subtracting "
            + std::to_string(solidIndices.size()) + " solid(s)";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::ShareTopology || opCode == ff::cad::CadOpCode::HealGeometry) {
        handled = true;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid to repair/share.";
            return false;
        }
        const double tol = (params.toleranceM > 0.0) ? std::clamp(params.toleranceM, 1e-7, 0.1) : 0.0;
        const bool intoSolid = params.intoSolid;

        if (opCode == ff::cad::CadOpCode::ShareTopology) {
            ULONG sharedClusters = 0;
            ULONG sharedBodies = 0;
            if (bodies_.size() >= 2) {
                const size_t nb = bodies_.size();
                std::vector<Eigen::AlignedBox3d> boxes(nb);
                std::vector<bool> hasBox(nb, false);
                std::vector<double> origVols(nb, 0.0);
                for (size_t i = 0; i < nb; ++i) {
                    hasBox[i] = sm::brepBoundingBox(bodies_[i].brep.get(), boxes[i]) && !boxes[i].isEmpty();
                    origVols[i] = sm::computeBrepDiag(bodies_[i].brep.get()).volumeM3;
                }
                const double effSharePad = (tol > 0.0 ? tol : 1e-4) * 10.0;
                const Eigen::Vector3d padVec(effSharePad, effSharePad, effSharePad);

                std::vector<bool> visited(nb, false);
                for (size_t seed = 0; seed < nb; ++seed) {
                    if (visited[seed] || !bodies_[seed].brep) continue;
                    std::vector<size_t> cluster;
                    std::queue<size_t> q;
                    visited[seed] = true;
                    q.push(seed);
                    while (!q.empty()) {
                        const size_t u = q.front();
                        q.pop();
                        cluster.push_back(u);
                        if (!hasBox[u]) continue;
                        const Eigen::AlignedBox3d expU(boxes[u].min() - padVec, boxes[u].max() + padVec);
                        for (size_t v = 0; v < nb; ++v) {
                            if (visited[v] || !bodies_[v].brep || !hasBox[v]) continue;
                            if (expU.intersects(boxes[v])) {
                                visited[v] = true;
                                q.push(v);
                            }
                        }
                    }
                    if (cluster.size() < 2) continue;

                    std::unordered_map<long, size_t> bodyIdToClusterIdx;
                    bodyIdToClusterIdx.reserve(cluster.size());
                    std::unique_ptr<SmBrep> acc;
                    bool mergeOk = true;
                    for (size_t k = 0; k < cluster.size(); ++k) {
                        const size_t bIdx = cluster[k];
                        const long bid = static_cast<long>(bodies_[bIdx].bodyId);
                        bodyIdToClusterIdx[bid] = k;
                        auto cloneK = sm::cloneBrep(bodies_[bIdx].brep.get());
                        if (!cloneK) {
                            mergeOk = false;
                            break;
                        }
                        tagFacesForShareTopology(cloneK.get(), bid);
                        if (!acc) {
                            acc = std::move(cloneK);
                            continue;
                        }
                        SmBrep* mergedRaw = nullptr;
                        const SmApiStatus pst = ff::seh::guardStatus([&] {
                            return SmApiPiecewiseMerge(acc.get(), cloneK.get(), FALSE, mergedRaw);
                        });
                        if (pst != SM_SUCCESS || !mergedRaw) {
                            mergeOk = false;
                            break;
                        }
                        if (mergedRaw != acc.get()) {
                            acc.reset(mergedRaw);
                        }
                    }
                    if (!mergeOk || !acc) {
                        err = "ShareTopology: SmApiPiecewiseMerge failed for touching body cluster.";
                        return false;
                    }

                    SmTArray<SmRegion*> regs;
                    acc->GetRegions(regs);
                    std::vector<ShareRegCandidate> cands;
                    for (ULONG ri = 0; ri < regs.GetSize(); ++ri) {
                        SmRegion* r = regs[ri];
                        if (!r || r->IsInfiniteRegion() == TRUE) continue;
                        SmBrep* regRaw = nullptr;
                        const bool got = ff::seh::guardBool([&] {
                            acc->GetBrepFromRegion(r, regRaw);
                            return regRaw != nullptr;
                        });
                        std::unique_ptr<SmBrep> regOwner(regRaw);
                        if (!got || !regOwner) continue;

                        SmTArray<SmFace*> rFaces;
                        SmApiGetFaces(regOwner.get(), rFaces);
                        if (rFaces.GetSize() == 0) continue;

                        const auto rDiag = sm::computeBrepDiag(regOwner.get());
                        if (rDiag.volumeM3 <= sm::kZeroEps) continue;

                        ShareRegCandidate c;
                        c.totalFaces = rFaces.GetSize();
                        c.volumeM3 = rDiag.volumeM3;
                        c.votes.assign(cluster.size(), 0);
                        c.exclusiveVotes.assign(cluster.size(), 0);
                        for (ULONG fi = 0; fi < rFaces.GetSize(); ++fi) {
                            SmFace* f = rFaces[fi];
                            if (!f) continue;
                            SmTArray<SmAttribute*> attrs;
                            f->GetAttributes(attrs);
                            std::vector<bool> hitCluster(cluster.size(), false);
                            size_t hits = 0;
                            size_t lastK = 0;
                            for (ULONG ai = 0; ai < attrs.GetSize(); ++ai) {
                                SmAttribute* attr = attrs[ai];
                                if (!attr || attr->GetAttributeID() != SM_AI_USER_3) continue;
                                long tagBid = 0;
                                if (attr->IsKindOf(SmTagAttribute_TYPE)) {
                                    tagBid = static_cast<const SmTagAttribute*>(attr)->m_lPrimaryID;
                                } else if (attr->GetNumLongElements() >= 1 && attr->GetLongElementsAddress()) {
                                    tagBid = attr->GetLongElementsAddress()[0];
                                }
                                auto it = bodyIdToClusterIdx.find(tagBid);
                                if (it != bodyIdToClusterIdx.end() && !hitCluster[it->second]) {
                                    hitCluster[it->second] = true;
                                    c.votes[it->second] += 1;
                                    lastK = it->second;
                                    ++hits;
                                }
                            }
                            if (hits == 1) {
                                c.exclusiveVotes[lastK] += 1;
                            }
                        }
                        c.brep = std::move(regOwner);
                        cands.push_back(std::move(c));
                    }

                    if (cands.size() < cluster.size()) {
                        err = "ShareTopology: extracted region count (" + std::to_string(cands.size())
                            + ") less than cluster body count (" + std::to_string(cluster.size()) + ").";
                        return false;
                    }

                    std::vector<int> assignedCand(cluster.size(), -1);
                    std::vector<bool> candUsed(cands.size(), false);
                    for (size_t step = 0; step < cluster.size(); ++step) {
                        size_t bestK = 0;
                        size_t bestC = 0;
                        bool found = false;
                        double bestScore = -1e30;
                        for (size_t k = 0; k < cluster.size(); ++k) {
                            if (assignedCand[k] >= 0) continue;
                            const double oVol = std::max(sm::kZeroEps, origVols[cluster[k]]);
                            for (size_t ci = 0; ci < cands.size(); ++ci) {
                                if (candUsed[ci]) continue;
                                const auto& c = cands[ci];
                                const double exclFrac = static_cast<double>(c.exclusiveVotes[k]) / static_cast<double>(c.totalFaces);
                                const double voteFrac = static_cast<double>(c.votes[k]) / static_cast<double>(c.totalFaces);
                                const double volRelErr = std::abs(c.volumeM3 - oVol) / oVol;
                                const double score = exclFrac * 100.0 + voteFrac * 10.0 - std::min(volRelErr, 5.0) * 5.0;
                                if (!found || score > bestScore) {
                                    found = true;
                                    bestScore = score;
                                    bestK = k;
                                    bestC = ci;
                                }
                            }
                        }
                        if (!found) break;
                        assignedCand[bestK] = static_cast<int>(bestC);
                        candUsed[bestC] = true;
                    }

                    bool allAssigned = true;
                    for (int ac : assignedCand) {
                        if (ac < 0) allAssigned = false;
                    }
                    if (!allAssigned) {
                        err = "ShareTopology: failed assigning merged regions back to cluster bodies.";
                        return false;
                    }

                    for (size_t k = 0; k < cluster.size(); ++k) {
                        auto& regBrep = cands[static_cast<size_t>(assignedCand[k])].brep;
                        removeShareProvAttrs(regBrep.get());
                        sm::ensureWatertightSolid(regBrep);
                        bodies_[cluster[k]].brep = std::move(regBrep);
                        bodies_[cluster[k]].markDirty();
                    }
                    ++sharedClusters;
                    sharedBodies += static_cast<ULONG>(cluster.size());
                }
            }
            ULONG totalLamina = 0;
            for (const auto& b : bodies_) {
                totalLamina += sm::computeBrepTopologyDiag(b.brep.get()).openEdgeCount;
            }
            outcome.openOverride = totalLamina;
            outcome.hasOpenOverride = true;
            outcome.note = "ShareTopology SmApiPiecewiseMerge clusters=" + std::to_string(sharedClusters)
                + " bodies=" + std::to_string(sharedBodies)
                + " open=" + std::to_string(totalLamina);
            return true;
        }

        ULONG totalStitched = 0, totalLamina = 0;
        ULONG healedBodies = 0;
        for (auto& b : bodies_) {
            const double bTol = (tol > 0.0) ? tol : sm::computeModelTol(b.brep.get());
            ULONG stitched = 0, lamina = 0;
            bool improved = false;
            std::string hErr;
            if (!sm::healBrepWithRegressionGate(b.brep, intoSolid, bTol, stitched, lamina, improved, hErr)) {
                err = hErr;
                return false;
            }
            if (improved) {
                ++healedBodies;
                b.markDirty();
            }
            totalStitched += stitched;
            totalLamina += lamina;
        }
        outcome.openOverride = totalLamina;
        outcome.hasOpenOverride = true;
        outcome.note = std::string(opCodeName(opCode))
            + " stitched=" + std::to_string(totalStitched)
            + " healed=" + std::to_string(healedBodies) + " open=" + std::to_string(totalLamina);
        return true;
    }

    return true;
}

}
