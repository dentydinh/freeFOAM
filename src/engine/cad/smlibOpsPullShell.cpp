#include "smlibModelingHelpers.hpp"

namespace ff {

using namespace ff::modeling;

bool SmlibSession::Impl::tryHandlePullShellOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    OpOutcome& outcome,
    std::string& err,
    bool& handled
) {
    handled = false;

    if (opCode == ff::cad::CadOpCode::PullModify) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid/surface to pull.";
            return false;
        }
        const uint32_t targetBodyId = target->bodyId;
        const std::string& mode = params.mode;
        const double dist = params.hasDistanceM ? params.distanceM : 0.01;
        const bool isSurfacePull = (target->role == "surface")
            || mode == "extrudeSurface" || mode == "revolveSurface" || mode == "draftSurface";

        if (isSurfacePull && mode != "fillet" && mode != "filletEdge" && mode != "chamfer" && mode != "chamferEdge") {
            const std::string extrudeType = params.extrudeType.empty() ? "auto" : params.extrudeType;
            const Eigen::Vector3d hintNormal = sm::optFbVec3(params.normal, params.hasNormal, Eigen::Vector3d::UnitZ());
            Eigen::Vector3d dir = sm::safeNormalized(hintNormal, Eigen::Vector3d::UnitZ());
            {
                SmTArray<SmFace*> sheetFaces;
                SmApiGetFaces(target->brep.get(), sheetFaces);
                if (sheetFaces.GetSize() > 0 && sheetFaces[0]) {
                    SmPoint3d fp(0, 0, 0);
                    Eigen::Vector3d fn = dir;
                    std::string fk;
                    double fr = 0.0;
                    if (sm::evaluateFaceFrame(sheetFaces[0], nullptr, fp, fn, fk, fr)) {
                        if (params.hasNormal && hintNormal.norm() > 1e-6 && fn.dot(hintNormal) < 0.0) {
                            fn = -fn;
                        }
                        dir = fn;
                    }
                }
            }
            std::unique_ptr<SmBrep> swept;

            if (mode == "revolveSurface") {
                SmTArray<SmEdge*> edges;
                SmApiGetEdges(target->brep.get(), edges);
                SmTArray<SmCurve*> crvs;
                for (ULONG i = 0; i < edges.GetSize(); ++i) {
                    if (edges[i] && edges[i]->GetCurve()) crvs.Add(edges[i]->GetCurve());
                }
                const Eigen::Vector3d axisOrig = sm::optFbVec3(params.axisOrigin, params.hasAxisOrigin, Eigen::Vector3d::Zero());
                const Eigen::Vector3d axisDir = sm::safeNormalized(
                    sm::optFbVec3(params.axisDir, params.hasAxisDir, Eigen::Vector3d::UnitY()),
                    Eigen::Vector3d::UnitY()
                );
                const double angleDeg = std::clamp(params.hasAngleDeg ? params.angleDeg : 360.0, 1.0, 360.0);
                SmBrep* rawRev = nullptr;
                const SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiCreateRotationalSweep(crvs, sm::toSmPoint(axisOrig), sm::toSmVec(axisDir), angleDeg, TRUE, rawRev);
                });
                if (st != SM_SUCCESS || !rawRev) {
                    err = "Pull Revolve on Surface failed (" + sm::statusToString(st) + ")";
                    return false;
                }
                swept.reset(rawRev);
                sm::ensureWatertightSolid(swept);
                outcome.note = "Pull Revolve Surface -> Solid (" + std::to_string(angleDeg) + " deg)";
            } else if (mode == "draftSurface") {
                SmTArray<SmEdge*> edges;
                SmApiGetEdges(target->brep.get(), edges);
                SmTArray<SmCurve*> crvs;
                for (ULONG i = 0; i < edges.GetSize(); ++i) {
                    if (edges[i] && edges[i]->GetCurve()) crvs.Add(edges[i]->GetCurve());
                }
                const double draftDeg = params.draftDeg;
                SmBrep* rawDraft = nullptr;
                const SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiCreateDraftSweep(crvs, std::max(1e-4, std::abs(dist)), draftDeg, FALSE, 3, rawDraft);
                });
                if (st != SM_SUCCESS || !rawDraft) {
                    err = "Pull Draft on Surface failed (" + sm::statusToString(st) + ")";
                    return false;
                }
                swept.reset(rawDraft);
                sm::ensureWatertightSolid(swept);
                outcome.note = "Pull Draft Surface -> Solid (" + std::to_string(draftDeg) + " deg)";
            } else {
                if (!sm::sweepSheetBrepToSolid(target->brep.get(), dir, dist, params.bothSides, swept, err)) {
                    return false;
                }
                outcome.note = "Pull Surface -> Watertight Solid (SmApiCreateCurveSweepFromFaces)";
            }

            if ((extrudeType == "add" || extrudeType == "cut") && bodies_.size() >= 2) {
                BodyEntry* hostSolid = nullptr;
                if (params.hostBodyId != 0 && params.hostBodyId != targetBodyId) {
                    hostSolid = findBodyLocked(params.hostBodyId);
                }
                if (!hostSolid) {
                    for (auto& b : bodies_) {
                        if (b.bodyId != targetBodyId && b.role != "surface") {
                            hostSolid = &b;
                            break;
                        }
                    }
                }
                if (hostSolid) {
                    const std::string boolMode = (extrudeType == "add") ? "union" : "subtract";
                    if (!sm::applyBooleanOnBody(hostSolid->brep, swept, boolMode, err)) {
                        return false;
                    }
                    hostSolid->markDirty();
                    bodies_.erase(
                        std::remove_if(bodies_.begin(), bodies_.end(),
                            [&](const BodyEntry& b) { return b.bodyId == targetBodyId; }),
                        bodies_.end()
                    );
                    outcome.note += " -> Boolean " + boolMode;
                    return true;
                }
            }
            if (BodyEntry* tNow = findBodyLocked(targetBodyId)) {
                tNow->brep = std::move(swept);
                tNow->markDirty();
                tNow->role = "solid";
                if (tNow->name.rfind("Surface_", 0) == 0) {
                    tNow->name = "Solid_" + std::to_string(tNow->bodyId);
                }
            }
            return true;
        }

        SmApiStatus st = SM_SUCCESS;
        const bool allowClamp = params.clampLimit;
        std::string filletDiagMsg;
        if (mode == "chamfer" || mode == "chamferEdge" || mode == "fillet" || mode == "filletEdge") {
            const bool isChamfer = (mode == "chamfer" || mode == "chamferEdge");
            const std::unordered_set<uint32_t> wantEdgeIds(params.edgeIds.begin(), params.edgeIds.end());
            const bool hasPickedEdges = !wantEdgeIds.empty() || !params.edgeMidpoints.empty();
            const double brepTol = std::max(1e-7, static_cast<double>(target->brep->GetTolerance()));

            auto collectTargetEdges = [&](SmBrep* workBrep, SmTArray<SmEdge*>& outAll, SmTArray<SmEdge*>& outSel) {
                SmApiGetEdges(workBrep, outAll);
                if (outAll.GetSize() == 0) return;
                if (!wantEdgeIds.empty()) {
                    for (ULONG i = 0; i < outAll.GetSize(); ++i) {
                        SmEdge* e = outAll[i];
                        if (e && wantEdgeIds.count(readEdgeIdAttr(e))) {
                            outSel.Add(e);
                        }
                    }
                }
                if (outSel.GetSize() == 0 && !params.edgeMidpoints.empty()) {
                    for (const auto& pmFb : params.edgeMidpoints) {
                        const SmPoint3d qPt = sm::toSmPoint(sm::toEigen(pmFb));
                        SmEdge* bestEdge = nullptr;
                        double bestDist = 1e9;
                        for (ULONG i = 0; i < outAll.GetSize(); ++i) {
                            SmEdge* e = outAll[i];
                            if (!e) continue;
                            SmPoint3d cp(0, 0, 0);
                            double param = 0.0;
                            double d = 0.0;
                            const SmApiStatus cpSt = ff::seh::guardStatus([&] {
                                return SmApiEdgeClosestPoint(e, qPt, cp, param, d);
                            });
                            if (cpSt != SM_SUCCESS || !std::isfinite(d)) continue;
                            double eLen = 0.0;
                            ff::seh::guardStatus([&] {
                                return SmApiEdgeComputeLength(e, sm::computeModelTol(workBrep), eLen);
                            });
                            const double maxTol = std::min(1e-3, std::max(1e-5, 0.2 * eLen));
                            if (d <= maxTol && d < bestDist) {
                                bestDist = d;
                                bestEdge = e;
                            }
                        }
                        if (bestEdge) {
                            bool dup = false;
                            for (ULONG j = 0; j < outSel.GetSize(); ++j) {
                                if (outSel[j] == bestEdge) {
                                    dup = true;
                                    break;
                                }
                            }
                            if (!dup) outSel.Add(bestEdge);
                        }
                    }
                }
                if (outSel.GetSize() == 0 && !hasPickedEdges) outSel = outAll;
            };

            auto edgeDihedral = [](SmEdge* e) -> double {
                constexpr double kPi = 3.14159265358979323846;
                constexpr double kDefault = 0.5 * kPi;
                if (!e) return kDefault;
                SmCurve* c = e->GetCurve();
                if (!c) return kDefault;
                const SmExtent1d ivl = c->GetNaturalInterval();
                double outerAng = 0.0;
                const SmStatus stAng = ff::seh::guardStatus<SmStatus>([&] {
                    return e->CalcOuterAngle(0.5 * (ivl.GetMin() + ivl.GetMax()), outerAng);
                });
                if (stAng == SM_SUCCESS && outerAng > 1e-4) {
                    const double interior = std::abs(2.0 * kPi - outerAng);
                    if (interior > 0.05 && interior < 3.09) {
                        return interior;
                    }
                }
                return kDefault;
            };

            auto runUnifiedExec = [&](SmBrep* b, double reqVal, SmBoolean globalMerge, ULONG& outSelCount, std::string& diagOut) -> SmApiStatus {
                SmTemporaryChangeValue<SmBoolean> editGuard(b->m_bEditingEnabled, TRUE);
                SmTArray<SmEdge*> bAll, bSel;
                collectTargetEdges(b, bAll, bSel);
                if (bSel.GetSize() == 0) {
                    diagOut = "no matching edgeIds/edgeMidpoints";
                    return SM_ERR_INVALID_INPUT;
                }
                outSelCount = bSel.GetSize();

                SmTArray<SmFilletSurfaceGeneratorType> xsectTypes;
                SmTArray<SmFilletSolverType> solverTypes;
                SmTArray<double> radVals;
                for (ULONG i = 0; i < bSel.GetSize(); ++i) {
                    if (isChamfer) {
                        const double dih = edgeDihedral(bSel[i]);
                        xsectTypes.Add(SM_FSG_LINEAR);
                        solverTypes.Add(SM_FS_CONST_DIST);
                        radVals.Add(2.0 * reqVal * std::sin(0.5 * dih));
                    } else {
                        xsectTypes.Add(SM_FSG_CIRCULAR);
                        solverTypes.Add(SM_FS_CONST_RADIUS);
                        radVals.Add(reqVal);
                    }
                }

                const SmContext* ctx = b->GetContext();
                if (!ctx) ctx = SmApiGetOrCreateContext();
                SmFilletExecutive exec(*ctx, b);
                const SmStatus pst = ff::seh::guardStatus<SmStatus>([&] {
                    return exec.SetFilletParameters(
                        b, bSel, xsectTypes, solverTypes, radVals,
                        nullptr, -1.0, -1.0, -1.0, -1.0, 1, 1.0
                    );
                });
                if (pst != SM_SUCCESS) {
                    diagOut = "setParam=" + sm::statusToString(pst);
                    return static_cast<SmApiStatus>(pst);
                }
                if (globalMerge == TRUE) {
                    exec.SetDoPiecewiseMerge(FALSE);
                    exec.SetDoGlobalMerge(TRUE);
                    exec.SetDoClassification(TRUE);
                }
                SmMakeCurveBlendSIH sih(0.5);
                if (!isChamfer) {
                    exec.SetSelfIntersectionHandler(&sih);
                }
                const SmStatus dst = ff::seh::guardStatus<SmStatus>([&] {
                    return exec.DoFillet();
                });
                if (!isChamfer) {
                    exec.SetSelfIntersectionHandler(nullptr);
                }
                if (dst != SM_SUCCESS) {
                    std::string info = "dst=" + sm::statusToString(dst);
                    if (SmFilletErrorInfo* ei = exec.GetFilletErrorInfo()) {
                        info += ",filletErrCode=" + std::to_string(static_cast<int>(ei->GetErrorCode()));
                    }
                    diagOut = info;
                }
                return static_cast<SmApiStatus>(dst);
            };

            auto tryApplyFillet = [&](std::unique_ptr<SmBrep>& workBrep, double reqVal, ULONG& outSelCount, std::string& outDiag) -> SmApiStatus {
                if (!workBrep) return SM_ERR;
                if (SmFilletExecutive::IsRadiusSupported(reqVal, brepTol) != TRUE) {
                    outDiag = "radius below 8x Brep tolerance";
                    return SM_ERR_INVALID_INPUT;
                }
                SmApiStatus dst = runUnifiedExec(workBrep.get(), reqVal, FALSE, outSelCount, outDiag);
                if (dst != SM_SUCCESS) {
                    if (auto gmWork = sm::cloneBrep(target->brep.get())) {
                        std::string gmDiag;
                        ULONG gmSel = outSelCount;
                        const SmApiStatus gmSt = runUnifiedExec(gmWork.get(), reqVal, TRUE, gmSel, gmDiag);
                        if (gmSt == SM_SUCCESS) {
                            workBrep = std::move(gmWork);
                            outSelCount = gmSel;
                            return SM_SUCCESS;
                        }
                        if (!gmDiag.empty()) outDiag += "|" + gmDiag;
                    }
                }
                return dst;
            };

            const double reqR = std::abs(dist);
            SmBoolean baseWasSolid = FALSE;
            ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(target->brep.get(), baseWasSolid); });
            auto isValidResult = [&](SmBrep* b) -> bool {
                SmTArray<SmFace*> pf;
                SmApiGetFaces(b, pf);
                if (pf.GetSize() == 0) return false;
                if (baseWasSolid == TRUE) {
                    SmBoolean sol = FALSE;
                    ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(b, sol); });
                    if (sol != TRUE) return false;
                }
                return true;
            };
            ULONG selCount = 0;
            auto directWork = sm::cloneBrep(target->brep.get());
            if (!directWork) {
                err = "SmApiBrepCopy failed for PullModify fillet/chamfer.";
                return false;
            }
            st = tryApplyFillet(directWork, reqR, selCount, filletDiagMsg);
            if (st == SM_SUCCESS && isValidResult(directWork.get())) {
                sm::simplifyBrepSafe(directWork.get());
                target->brep = std::move(directWork);
                target->markDirty();
                outcome.note = std::string(isChamfer ? "SmFilletExecutive Chamfer (" : "SmFilletExecutive Fillet (")
                    + std::to_string(selCount) + " edges)";
            } else if (allowClamp && reqR > 2e-4) {
                st = SM_ERR;
                double bestR = 0.0;
                std::unique_ptr<SmBrep> bestBrep;
                ULONG bestSel = selCount;
                const double lo = std::max(1e-4, 8.5 * brepTol);
                if (sm::bisectMaxValid(
                        lo, reqR, 8,
                        [&](double midR, std::unique_ptr<SmBrep>& outCand) -> bool {
                            auto probe = sm::cloneBrep(target->brep.get());
                            if (!probe) return false;
                            ULONG probeSel = 0;
                            std::string probeDiag;
                            if (tryApplyFillet(probe, midR, probeSel, probeDiag) == SM_SUCCESS && isValidResult(probe.get())) {
                                bestSel = probeSel;
                                outCand = std::move(probe);
                                return true;
                            }
                            return false;
                        },
                        bestR, bestBrep
                    ) && bestR >= 1e-4)
                {
                    sm::simplifyBrepSafe(bestBrep.get());
                    target->brep = std::move(bestBrep);
                    target->markDirty();
                    st = SM_SUCCESS;
                    outcome.clampedLimit = true;
                    outcome.hasClampedValue = true;
                    outcome.clampedValue = bestR;
                    outcome.note = std::string(isChamfer ? "SmFilletExecutive Chamfer clamped (" : "SmFilletExecutive Fillet clamped (")
                        + std::to_string(bestSel) + " edges, max=" + std::to_string(bestR) + ")";
                }
            } else {
                st = (st == SM_SUCCESS) ? SM_ERR : st;
            }
        } else {
            const uint32_t pickedFaceId = (params.faceId != 0)
                ? params.faceId
                : (!params.faceIds.empty() ? params.faceIds[0] : 0);
            const std::string extrudeType = params.extrudeType.empty() ? "auto" : params.extrudeType;
            if (mode == "draft") {
                if (pickedFaceId == 0) {
                    err = "PullModify(draft) requires faceId or faceIds[0].";
                    return false;
                }
                const double draftDeg = params.draftDeg;
                if (std::abs(draftDeg) < 1e-5 || std::abs(draftDeg) >= 85.0) {
                    err = "PullModify(draft) requires non-zero draftDeg in (-85, 85).";
                    return false;
                }
                auto work = sm::cloneBrep(target->brep.get());
                if (!work) {
                    err = "SmApiBrepCopy failed during PullModify(draft).";
                    return false;
                }
                const auto matched = findFacesByGlobalIdsLocked(work.get(), target->firstFaceId, {pickedFaceId});
                SmFace* pf = matched.empty() ? nullptr : matched.front();
                if (!pf || !pf->GetSurface()) {
                    err = "PullModify(draft): picked face #" + std::to_string(pickedFaceId) + " not found.";
                    return false;
                }
                SmPoint3d origPt(0, 0, 0);
                Eigen::Vector3d origN = Eigen::Vector3d::UnitZ();
                std::string sKind;
                double sRad = 0.0;
                if (!sm::evaluateFaceFrame(pf, nullptr, origPt, origN, sKind, sRad) || sKind != "plane") {
                    err = "PullModify(draft) currently requires a planar face (got '" + sKind + "').";
                    return false;
                }
                const Eigen::Vector3d pullDir = sm::safeNormalized(
                    sm::optFbVec3(params.axisDir, params.hasAxisDir, Eigen::Vector3d::UnitZ()),
                    Eigen::Vector3d::UnitZ()
                );
                Eigen::Vector3d hingeDir = pullDir.cross(origN);
                if (hingeDir.norm() < 1e-6) {
                    Eigen::Vector3d bx, by, bz;
                    sm::orthonormalBasis(origN, bx, by, bz);
                    hingeDir = bx;
                } else {
                    hingeDir.normalize();
                }
                Eigen::AlignedBox3d bb;
                sm::brepBoundingBox(work.get(), bb);
                const Eigen::Vector3d neutralPt = params.hasOrigin
                    ? sm::toEigen(*params.origin)
                    : (bb.isEmpty() ? sm::toEigen(origPt) : bb.min());
                const Eigen::Vector3d inPlanePerp = origN.cross(hingeDir).normalized();
                Eigen::Vector3d pivot = sm::toEigen(origPt);
                const double denom = inPlanePerp.dot(pullDir);
                if (std::abs(denom) > 1e-8) {
                    const double t = (neutralPt - pivot).dot(pullDir) / denom;
                    pivot = pivot + t * inPlanePerp;
                }
                const double rad = draftDeg * 3.14159265358979323846 / 180.0;
                const Eigen::Vector3d draftedOutN = (Eigen::AngleAxisd(rad, hingeDir) * origN).normalized();
                const double outSign = sm::faceOutwardSign(pf);
                const Eigen::Vector3d surfNorm = draftedOutN * outSign;
                const SmContext* ctx = work->GetContext();
                if (!ctx) ctx = SmApiGetOrCreateContext();
                std::unique_ptr<SmPlane> draftPlane(new (*ctx) SmPlane(sm::toSmPoint(pivot), sm::toSmVec(surfNorm), ctx));
                SmTArray<SmFace*> fArr;
                SmTArray<SmSurface*> sArr;
                fArr.Add(pf);
                sArr.Add(draftPlane.get());
                SmTemporaryChangeValue<SmBoolean> editGuard(work->m_bEditingEnabled, TRUE);
                const SmStatus lst = ff::seh::guardStatus<SmStatus>([&] {
                    return work->LocalOperation(fArr, sArr);
                });
                if (lst != SM_SUCCESS) {
                    err = "PullModify(draft) SmBrep::LocalOperation failed (" + sm::statusToString(lst) + ")";
                    return false;
                }
                draftPlane.release();
                SmBoolean sol = FALSE;
                ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(work.get(), sol); });
                const auto afterDiag = sm::computeBrepDiag(work.get());
                if (sol != TRUE || afterDiag.openEdgeCount > 0 || afterDiag.faceCount == 0 || afterDiag.volumeM3 <= 0.0) {
                    err = "PullModify(draft) produced invalid/non-manifold solid.";
                    return false;
                }
                sm::simplifyBrepSafe(work.get());
                target->brep = std::move(work);
                target->markDirty();
                outcome.note = "SmBrep::LocalOperation Face Draft (" + std::to_string(draftDeg) + " deg)";
                return true;
            }
            if (pickedFaceId > 0 && mode != "offsetAll") {
                const bool isNewBody = (extrudeType == "newBody" || extrudeType == "new");
                const bool isCut = (extrudeType == "cut") || (extrudeType == "auto" && dist < 0.0);
                auto findSingle = [&](SmBrep* brep) -> SmFace* {
                    const auto matched = findFacesByGlobalIdsLocked(brep, target->firstFaceId, {pickedFaceId});
                    return matched.empty() ? nullptr : matched.front();
                };

                if (!isNewBody && extrudeType == "auto" && std::abs(dist) > 1e-5) {
                    auto tryLocalPull = [&](double tryDist, std::unique_ptr<SmBrep>& outBrep) -> bool {
                        auto work = sm::cloneBrep(target->brep.get());
                        if (!work) return false;
                        SmFace* pf = findSingle(work.get());
                        if (!pf || !pf->GetSurface()) return false;
                        SmPoint3d origPt(0, 0, 0);
                        Eigen::Vector3d origN = Eigen::Vector3d::UnitZ();
                        std::string sKind;
                        double sRad = 0.0;
                        sm::evaluateFaceFrame(pf, nullptr, origPt, origN, sKind, sRad);
                        const double outSign = sm::faceOutwardSign(pf);
                        const SmContext* ctx = work->GetContext();
                        if (!ctx) ctx = SmApiGetOrCreateContext();
                        SmSurface* offSurfRaw = nullptr;
                        const double signedSurfDist = tryDist * outSign;
                        const double offTol = sm::computeModelTol(work.get());
                        const SmStatus ost = ff::seh::guardStatus<SmStatus>([&] {
                            return pf->GetSurface()->CreateOffsetSurface(*ctx, signedSurfDist, offTol, offSurfRaw);
                        });
                        std::unique_ptr<SmSurface> offSurf(offSurfRaw);
                        if (ost != SM_SUCCESS || !offSurf) return false;
                        SmTArray<SmFace*> fArr;
                        SmTArray<SmSurface*> sArr;
                        fArr.Add(pf);
                        sArr.Add(offSurf.get());
                        SmTemporaryChangeValue<SmBoolean> editGuard(work->m_bEditingEnabled, TRUE);
                        const SmStatus lst = ff::seh::guardStatus<SmStatus>([&] {
                            return work->LocalOperation(fArr, sArr);
                        });
                        if (lst != SM_SUCCESS) return false;
                        offSurf.release();
                        SmBoolean sol = FALSE;
                        ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(work.get(), sol); });
                        if (sol != TRUE) return false;
                        SmTArray<SmFace*> afterFaces;
                        SmApiGetFaces(work.get(), afterFaces);
                        if (afterFaces.GetSize() == 0) return false;
                        if (sKind == "plane") {
                            for (ULONG k = 0; k < afterFaces.GetSize(); ++k) {
                                if (afterFaces[k] == pf) {
                                    SmPoint3d newPt(0, 0, 0);
                                    Eigen::Vector3d newN = Eigen::Vector3d::UnitZ();
                                    std::string nk;
                                    double nr = 0.0;
                                    if (sm::evaluateFaceFrame(pf, nullptr, newPt, newN, nk, nr) && origN.dot(newN) < 0.0) {
                                        return false;
                                    }
                                }
                            }
                        }
                        outBrep = std::move(work);
                        return true;
                    };
                    std::unique_ptr<SmBrep> localRes;
                    if (tryLocalPull(dist, localRes)) {
                        sm::simplifyBrepSafe(localRes.get());
                        target->brep = std::move(localRes);
                        target->markDirty();
                        outcome.note = "SmBrep::LocalOperation Face Pull";
                        return true;
                    }
                    if (allowClamp && std::abs(dist) > 2e-4) {
                        SmFace* baseFace = findSingle(target->brep.get());
                        SmPoint3d bp(0, 0, 0);
                        Eigen::Vector3d bn = Eigen::Vector3d::UnitZ();
                        std::string bKind;
                        double bRad = 0.0;
                        if (baseFace && sm::evaluateFaceFrame(baseFace, nullptr, bp, bn, bKind, bRad) && bKind != "plane") {
                            const double sign = dist < 0.0 ? -1.0 : 1.0;
                            double bestAbs = 0.0;
                            std::unique_ptr<SmBrep> bestLocal;
                            if (sm::bisectMaxValid(
                                    1e-4, std::abs(dist), 8,
                                    [&](double midAbs, std::unique_ptr<SmBrep>& outCand) -> bool {
                                        return tryLocalPull(sign * midAbs, outCand);
                                    },
                                    bestAbs, bestLocal
                                ) && bestAbs >= 1e-4)
                            {
                                sm::simplifyBrepSafe(bestLocal.get());
                                target->brep = std::move(bestLocal);
                                target->markDirty();
                                const double clampedDist = sign * bestAbs;
                                outcome.clampedLimit = true;
                                outcome.hasClampedValue = true;
                                outcome.clampedValue = clampedDist;
                                outcome.note = "SmBrep::LocalOperation Radial Pull clamped (max=" + std::to_string(clampedDist) + ")";
                                return true;
                            }
                        }
                    }
                }

                const Eigen::Vector3d hintDir = sm::safeNormalized(
                    sm::optFbVec3(params.normal, params.hasNormal, Eigen::Vector3d::UnitZ()),
                    Eigen::Vector3d::UnitZ()
                );
                auto tryPullFaceOn = [&](std::unique_ptr<SmBrep>& workOwner, double tryDist, std::unique_ptr<SmBrep>& outNewSolid, std::string& tryErr) -> bool {
                    SmBrep* workBrep = workOwner.get();
                    SmFace* pickedFace = findSingle(workBrep);
                    if (!pickedFace) {
                        tryErr = "Picked face not found on target B-Rep.";
                        return false;
                    }
                    SmPoint3d fp(0, 0, 0);
                    Eigen::Vector3d faceDir = hintDir;
                    std::string fk;
                    double fr = 0.0;
                    if (sm::evaluateFaceFrame(pickedFace, nullptr, fp, faceDir, fk, fr)) {
                        if (params.hasNormal && faceDir.dot(hintDir) < 0.0 && hintDir.norm() > 0.5) {
                            faceDir = -faceDir;
                        }
                    }
                    if (isCut && tryDist > 0.0) {
                        tryDist = -tryDist;
                    }
                    if (isNewBody) {
                        if (params.bothSides && std::abs(tryDist) >= 1e-5) {
                            std::unique_ptr<SmBrep> posSolid;
                            std::unique_ptr<SmBrep> negSolid;
                            if (!sm::sweepSingleFaceToSolid(pickedFace, faceDir, tryDist, posSolid, tryErr)) {
                                return false;
                            }
                            if (!sm::sweepSingleFaceToSolid(pickedFace, faceDir, -tryDist, negSolid, tryErr)) {
                                return false;
                            }
                            if (!sm::applyBooleanOnBody(posSolid, negSolid, "union", tryErr)) {
                                return false;
                            }
                            outNewSolid = std::move(posSolid);
                            return true;
                        }
                        return sm::sweepSingleFaceToSolid(pickedFace, faceDir, tryDist, outNewSolid, tryErr);
                    }
                    Eigen::Vector3d sweepVec = faceDir;
                    double sweepDist = tryDist;
                    if (sweepDist < 0.0) {
                        sweepVec = -sweepVec;
                        sweepDist = -sweepDist;
                    }
                    if (sweepDist < 1e-5) {
                        tryErr = "Pull distance below threshold.";
                        return false;
                    }
                    if (!isCut && !params.bothSides) {
                        auto sweepWork = sm::cloneBrep(workBrep);
                        SmFace* sweepFace = sweepWork ? findSingle(sweepWork.get()) : nullptr;
                        if (sweepWork && sweepFace) {
                            SmTArray<SmFace*> sweepFaces;
                            sweepFaces.Add(sweepFace);
                            SmTemporaryChangeValue<SmBoolean> editGuard(sweepWork->m_bEditingEnabled, TRUE);
                            const SmApiStatus nst = ff::seh::guardStatus([&] {
                                return SmApiNonManifoldSweep(
                                    sweepWork.get(), sweepWork.get(), sm::toSmVec(sweepVec), sweepDist,
                                    TRUE, TRUE, &sweepFaces, nullptr, nullptr
                                );
                            });
                            if (nst == SM_SUCCESS) {
                                ff::seh::guardStatus<SmStatus>([&] { return sweepWork->MakeManifold(nullptr, FALSE); });
                                sm::ensureWatertightSolid(sweepWork);
                                SmTArray<SmFace*> resFaces;
                                SmApiGetFaces(sweepWork.get(), resFaces);
                                SmBoolean sol = FALSE;
                                ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(sweepWork.get(), sol); });
                                if (resFaces.GetSize() > 0 && sol == TRUE) {
                                    workOwner = std::move(sweepWork);
                                    return true;
                                }
                            }
                        }
                    }
                    std::unique_ptr<SmBrep> prism;
                    if (!sm::sweepSingleFaceToSolid(pickedFace, faceDir, tryDist, prism, tryErr)) {
                        return false;
                    }
                    std::unique_ptr<SmBrep> oppPrism;
                    std::string oppErr;
                    const bool hasOppPrism = !isCut && params.bothSides &&
                        sm::sweepSingleFaceToSolid(pickedFace, faceDir, -tryDist, oppPrism, oppErr);
                    const std::string boolMode = isCut ? "subtract" : "union";
                    if (!sm::applyBooleanOnBody(workOwner, prism, boolMode, tryErr)) {
                        return false;
                    }
                    if (hasOppPrism && oppPrism) {
                        sm::applyBooleanOnBody(workOwner, oppPrism, "union", oppErr);
                    }
                    workBrep = workOwner.get();
                    SmTArray<SmFace*> resFaces;
                    SmApiGetFaces(workBrep, resFaces);
                    if (resFaces.GetSize() == 0) {
                        tryErr = "Boolean cut removed entire solid.";
                        return false;
                    }
                    SmBoolean sol = FALSE;
                    ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(workBrep, sol); });
                    if (sol != TRUE) {
                        tryErr = "Pull result is not a manifold solid.";
                        return false;
                    }
                    return true;
                };
                auto directWork = sm::cloneBrep(target->brep.get());
                std::unique_ptr<SmBrep> createdNew;
                std::string pullErr;
                if (directWork && tryPullFaceOn(directWork, dist, createdNew, pullErr)) {
                    if (isNewBody && createdNew) {
                        addBodyLocked(std::move(createdNew), target->name + "_Pull", "solid");
                        outcome.note = "Pull Face -> New Solid";
                    } else {
                        sm::simplifyBrepSafe(directWork.get());
                        target->brep = std::move(directWork);
                        target->markDirty();
                        outcome.note = isCut ? "Pull Solid Face -> Cut" : "Pull Solid Face -> SmApiNonManifoldSweep";
                    }
                    return true;
                }
                if (allowClamp && !isNewBody && std::abs(dist) > 2e-4) {
                    const double sign = dist < 0.0 ? -1.0 : 1.0;
                    Eigen::AlignedBox3d cutBb;
                    const double maxSpan = sm::brepBoundingBox(target->brep.get(), cutBb)
                        ? std::max(0.05, cutBb.sizes().maxCoeff())
                        : std::abs(dist);
                    double bestAbs = 0.0;
                    std::unique_ptr<SmBrep> bestBrep;
                    if (sm::bisectMaxValid(
                            1e-4, std::min(std::abs(dist), maxSpan), 8,
                            [&](double midAbs, std::unique_ptr<SmBrep>& outCand) -> bool {
                                auto probe = sm::cloneBrep(target->brep.get());
                                std::unique_ptr<SmBrep> unusedNew;
                                std::string probeErr;
                                if (probe && tryPullFaceOn(probe, sign * midAbs, unusedNew, probeErr)) {
                                    outCand = std::move(probe);
                                    return true;
                                }
                                return false;
                            },
                            bestAbs, bestBrep
                        ) && bestAbs >= 1e-4)
                    {
                        sm::simplifyBrepSafe(bestBrep.get());
                        target->brep = std::move(bestBrep);
                        target->markDirty();
                        const double clampedDist = sign * bestAbs;
                        outcome.clampedLimit = true;
                        outcome.hasClampedValue = true;
                        outcome.clampedValue = clampedDist;
                        outcome.note = "Pull Solid Face clamped (max=" + std::to_string(clampedDist) + ")";
                        return true;
                    }
                }
                if (!pullErr.empty()) {
                    err = pullErr;
                    return false;
                }
            }
            const SmBoolean extOff = params.extendedOffset ? TRUE : FALSE;
            const SmBoolean selfInt = params.checkSelfInt ? TRUE : FALSE;
            auto tryOffset = [&](double tryDist, std::unique_ptr<SmBrep>& outOwner) -> SmApiStatus {
                auto offWork = sm::cloneBrep(target->brep.get());
                if (!offWork) return SM_ERR;
                SmBrep* res = nullptr;
                const SmApiStatus ost = ff::seh::guardStatus([&] {
                    return SmApiOffsetBrepFull(offWork.get(), tryDist, extOff, selfInt, res);
                });
                if (ost != SM_SUCCESS || !res) return ost == SM_SUCCESS ? SM_ERR : ost;
                std::unique_ptr<SmBrep> resOwner;
                if (res == offWork.get()) {
                    resOwner = std::move(offWork);
                } else {
                    resOwner.reset(res);
                }
                if (sm::computeBrepDiag(resOwner.get()).faceCount == 0) return SM_ERR;
                outOwner = std::move(resOwner);
                return SM_SUCCESS;
            };
            std::unique_ptr<SmBrep> offRes;
            st = tryOffset(dist, offRes);
            if (st == SM_SUCCESS && offRes) {
                target->brep = std::move(offRes);
                target->markDirty();
                outcome.note = "SmApiOffsetBrepFull";
            } else if (allowClamp && std::abs(dist) > 2e-4) {
                const double sign = dist < 0.0 ? -1.0 : 1.0;
                Eigen::AlignedBox3d offBb;
                const double maxOff = sm::brepBoundingBox(target->brep.get(), offBb)
                    ? std::max(1e-3, 0.45 * offBb.sizes().minCoeff())
                    : std::abs(dist);
                double bestAbs = 0.0;
                std::unique_ptr<SmBrep> bestBrep;
                if (sm::bisectMaxValid(
                        1e-4, std::min(std::abs(dist), maxOff), 7,
                        [&](double midAbs, std::unique_ptr<SmBrep>& outCand) -> bool {
                            return tryOffset(sign * midAbs, outCand) == SM_SUCCESS;
                        },
                        bestAbs, bestBrep
                    ) && bestAbs >= 1e-4)
                {
                    target->brep = std::move(bestBrep);
                    target->markDirty();
                    st = SM_SUCCESS;
                    const double clampedDist = sign * bestAbs;
                    outcome.clampedLimit = true;
                    outcome.hasClampedValue = true;
                    outcome.clampedValue = clampedDist;
                    outcome.note = "Offset clamped (max=" + std::to_string(clampedDist) + ")";
                }
            }
        }
        if (st != SM_SUCCESS) {
            err = "SMLib PullModify ('" + mode + "') failed (" + sm::statusToString(st) + ")";
            if (!filletDiagMsg.empty()) err += " [" + filletDiagMsg + "]";
            return false;
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::FillRemove) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid for Fill.";
            return false;
        }
        const auto beforeDiag = sm::computeBrepDiag(target->brep.get());
        if (params.mode == "healCaps" || (params.mode == "auto" && beforeDiag.openEdgeCount > 0)) {
            auto work = sm::cloneBrep(target->brep.get());
            if (!work) {
                err = "SmApiBrepCopy failed during FillRemove(healCaps).";
                return false;
            }
            const double tol = (params.toleranceM > 0.0) ? std::clamp(params.toleranceM, 1e-6, 1e-2) : sm::computeModelTol(work.get());
            std::vector<SmEdge*> lamEdges;
            SmTArray<SmEdge*> allEdges;
            SmApiGetEdges(work.get(), allEdges);
            for (ULONG i = 0; i < allEdges.GetSize(); ++i) {
                if (allEdges[i] && allEdges[i]->IsLamina() == TRUE) {
                    lamEdges.push_back(allEdges[i]);
                }
            }
            ULONG capsAdded = 0;
            if (!lamEdges.empty()) {
                capCoplanarEdgesOnBrep(work.get(), lamEdges, tol, capsAdded);
            }
            ff::seh::guardStatus([&] { return SmApiHealBrep(work.get()); });
            ULONG stitched = 0;
            ULONG lamina = 0;
            double maxV = 0.0, maxE = 0.0;
            const double stitchTol = std::max(sm::computeModelTol(work.get()), tol * 10.0);
            ff::seh::guardStatus([&] {
                return SmApiStitchAdvanced(work.get(), stitchTol, TRUE, TRUE, FALSE, TRUE, stitched, lamina, maxV, maxE);
            });
            SmBoolean isSol = FALSE;
            ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(work.get(), isSol); });
            if (isSol != TRUE) {
                ff::seh::guardStatus([&] { return SmApiStitchIntoSolid(work.get(), isSol, stitched, maxV, maxE); });
                sm::ensureWatertightSolid(work);
                ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(work.get(), isSol); });
            }
            const auto afterDiag = sm::computeBrepDiag(work.get());
            if (beforeDiag.openEdgeCount > 0 && afterDiag.openEdgeCount >= beforeDiag.openEdgeCount && isSol != TRUE) {
                err = "FillRemove(healCaps) did not close open lamina loops (oe="
                    + std::to_string(afterDiag.openEdgeCount) + ").";
                return false;
            }
            target->brep = std::move(work);
            target->markDirty();
            outcome.note = (isSol == TRUE)
                ? ("Fill Caps -> Watertight Solid (caps=" + std::to_string(capsAdded) + ")")
                : ("Fill Caps -> Healed (caps=" + std::to_string(capsAdded) + ", oe=" + std::to_string(afterDiag.openEdgeCount) + ")");
        } else {
            target->ensureUniqueBrep();
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiRemoveFillet(target->brep.get());
            });
            if (st == SM_SUCCESS) target->markDirty();
            if (st != SM_SUCCESS) {
                err = "SmApiRemoveFillet failed (" + sm::statusToString(st) + ")";
                return false;
            }
            outcome.note = "Fill Auto -> SmApiRemoveFillet";
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::RemoveFacesHeal) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid for RemoveFacesHeal.";
            return false;
        }
        const std::unordered_set<uint32_t> delSet(params.faceIds.begin(), params.faceIds.end());
        const auto matchedBase = findFacesByGlobalIdsLocked(target->brep.get(), target->firstFaceId, delSet);
        if (matchedBase.empty()) {
            err = "No matching B-Rep faceIds found to remove.";
            return false;
        }
        if (matchedBase.size() == 1) {
            auto filletWork = sm::cloneBrep(target->brep.get());
            if (filletWork) {
                const auto fMatched = findFacesByGlobalIdsLocked(filletWork.get(), target->firstFaceId, delSet);
                SmFace* fTarget = fMatched.empty() ? nullptr : fMatched.front();
                if (fTarget) {
                    SmTemporaryChangeValue<SmBoolean> editGuard(filletWork->m_bEditingEnabled, TRUE);
                    const SmApiStatus dffSt = ff::seh::guardStatus([&] {
                        return filletWork->DeleteFilletFace(fTarget);
                    });
                    if (dffSt == SM_SUCCESS) {
                        SmBoolean isSol = FALSE;
                        ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(filletWork.get(), isSol); });
                        if (isSol == TRUE) {
                            sm::simplifyBrepSafe(filletWork.get());
                            target->brep = std::move(filletWork);
                            target->markDirty();
                            outcome.note = "SmBrep::DeleteFilletFace (1 face)";
                            return true;
                        }
                    }
                }
            }
        }
        const SmContext* ctx = target->brep->GetContext();
        if (!ctx) ctx = SmApiGetOrCreateContext();
        for (SmRebuildBrepType rbType : {SM_RB_EXTEND_SURFACE, SM_RB_PLANAR_CAP}) {
            auto work = sm::cloneBrep(target->brep.get());
            if (!work) break;
            const auto wMatched = findFacesByGlobalIdsLocked(work.get(), target->firstFaceId, delSet);
            SmTArray<SmFace*> wDel;
            for (SmFace* f : wMatched) wDel.Add(f);
            SmBrep* rawPtr = work.get();
            SmBrep* featBrep = nullptr;
            const SmStatus dst = (wDel.GetSize() > 0)
                ? ff::seh::guardStatus<SmStatus>([&] {
                    return SmFeatureExecutive::DefeatureAndRebuild(*ctx, rawPtr, wDel, featBrep, rbType, SM_RB_NONE);
                })
                : SM_ERR;
            std::unique_ptr<SmBrep> featGuard(featBrep);
            if (dst == SM_SUCCESS && rawPtr) {
                std::unique_ptr<SmBrep> candidate;
                if (rawPtr != work.get()) {
                    candidate.reset(rawPtr);
                } else {
                    candidate = std::move(work);
                }
                ff::seh::guardStatus([&] { return SmApiHealBrep(candidate.get()); });
                const auto afterDiag = sm::computeBrepDiag(candidate.get());
                if (afterDiag.faceCount > 0) {
                    sm::simplifyBrepSafe(candidate.get());
                    target->brep = std::move(candidate);
                    target->markDirty();
                    outcome.note = "SmFeatureExecutive::DefeatureAndRebuild (removed=" + std::to_string(wDel.GetSize()) + ")";
                    return true;
                }
            }
        }
        err = "SmFeatureExecutive::DefeatureAndRebuild failed for selected face(s).";
        return false;
    }

    if (opCode == ff::cad::CadOpCode::UnifyNormals) {
        handled = true;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid for UnifyNormals.";
            return false;
        }
        ULONG totalFlipped = 0;
        for (auto& b : bodies_) {
            b.ensureUniqueBrep();
            ULONG flipped = 0;
            const SmApiStatus ust = sm::unifyAllShellNormals(b.brep.get(), flipped);
            if (ust == SM_SUCCESS && flipped > 0) b.markDirty();
            if (ust != SM_SUCCESS) {
                err = "SmApiUnifyNormals failed for body '" + b.name + "' (" + sm::statusToString(ust) + ")";
                return false;
            }
            totalFlipped += flipped;
        }
        outcome.note = "SmApiUnifyNormals (flipped=" + std::to_string(totalFlipped) + ")";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::ShellBody) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid to shell.";
            return false;
        }
        const double thick = params.thicknessM;
        const std::unordered_set<uint32_t> openSet(params.openFaceIds.begin(), params.openFaceIds.end());
        auto isValidShell = [](SmBrep* b) -> bool {
            if (!b) return false;
            const auto d = sm::computeBrepDiag(b);
            return d.faceCount > 0 && d.isSolid && d.openEdgeCount == 0;
        };
        auto tryShell = [&](double tryThick, std::unique_ptr<SmBrep>& outOwner, ULONG& outOpenCount) -> SmApiStatus {
            outOpenCount = 0;
            auto shellWork = sm::cloneBrep(target->brep.get());
            if (!shellWork) return SM_ERR;
            SmTArray<const SmFace*> shellFaces;
            if (!openSet.empty()) {
                for (SmFace* f : findFacesByGlobalIdsLocked(shellWork.get(), target->firstFaceId, openSet)) {
                    shellFaces.Add(f);
                }
            }
            outOpenCount = shellFaces.GetSize();
            SmBrep* res = nullptr;
            const SmApiStatus ost = ff::seh::guardStatus([&] {
                return SmApiShellBrepFull(shellWork.get(), tryThick, TRUE, TRUE, TRUE, shellFaces, res);
            });
            if (ost != SM_SUCCESS || !res) return ost == SM_SUCCESS ? SM_ERR : ost;
            std::unique_ptr<SmBrep> resOwner;
            if (res == shellWork.get()) {
                resOwner = std::move(shellWork);
            } else {
                resOwner.reset(res);
            }
            if (!isValidShell(resOwner.get())) return SM_ERR;
            outOwner = std::move(resOwner);
            return SM_SUCCESS;
        };
        const bool allowClamp = params.clampLimit;
        std::unique_ptr<SmBrep> shellRes;
        ULONG openCnt = 0;
        SmApiStatus st = tryShell(thick, shellRes, openCnt);
        if (st == SM_SUCCESS && shellRes) {
            target->brep = std::move(shellRes);
            target->markDirty();
            outcome.note = "SmApiShellBrepFull (open=" + std::to_string(openCnt) + ")";
            return true;
        }
        if (allowClamp && std::abs(thick) > 2e-4) {
            const double sign = thick < 0.0 ? -1.0 : 1.0;
            Eigen::AlignedBox3d shBb;
            const double maxSh = sm::brepBoundingBox(target->brep.get(), shBb)
                ? std::max(1e-3, 0.45 * shBb.sizes().minCoeff())
                : std::abs(thick);
            double bestAbs = 0.0;
            std::unique_ptr<SmBrep> bestBrep;
            if (sm::bisectMaxValid(
                    1e-4, std::min(std::abs(thick), maxSh), 7,
                    [&](double midAbs, std::unique_ptr<SmBrep>& outCand) -> bool {
                        ULONG unusedOpen = 0;
                        return tryShell(sign * midAbs, outCand, unusedOpen) == SM_SUCCESS;
                    },
                    bestAbs, bestBrep
                ) && bestAbs >= 1e-4)
            {
                target->brep = std::move(bestBrep);
                target->markDirty();
                const double clampedThick = sign * bestAbs;
                outcome.clampedLimit = true;
                outcome.hasClampedValue = true;
                outcome.clampedValue = clampedThick;
                outcome.note = "Shell clamped (max=" + std::to_string(clampedThick) + ")";
                return true;
            }
        }
        err = "SmApiShellBrepFull failed (" + sm::statusToString(st) + ")";
        return false;
    }

    return true;
}

}
