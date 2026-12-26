#include "smlibModelingHelpers.hpp"

namespace ff {

bool SmlibSession::Impl::tryHandleModelingOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    const std::string& nextKey,
    ff::cad::CadRpcResponseT& resp,
    OpOutcome& outcome,
    std::string& err,
    bool& handled
) {
    handled = false;
    if (!tryHandlePrimitivesOpLocked(opCode, params, nextKey, resp, outcome, err, handled)) return false;
    if (handled) return true;
    if (!tryHandlePullShellOpLocked(opCode, params, outcome, err, handled)) return false;
    if (handled) return true;
    if (!tryHandleBooleanFluidOpLocked(opCode, params, outcome, err, handled)) return false;
    return true;
}

bool SmlibSession::Impl::tryHandlePrimitivesOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    const std::string& nextKey,
    ff::cad::CadRpcResponseT& resp,
    OpOutcome& outcome,
    std::string& err,
    bool& handled
) {
    handled = false;

    if (opCode == ff::cad::CadOpCode::DeleteBody) {
        handled = true;
        if (params.allBodies) {
            bodies_.clear();
            curves_.clear();
            polyStlShells_.clear();
            activeStlPath_.clear();
            nextBodyId_ = 1;
            nextCurveId_ = 1;
            lastMesh_ = CadmMeshData{};
            currentCadm_.clear();
            resp.cadmBytes.clear();
            chainHash_ = nextKey;
            resp.chainHash = chainHash_;
            outcome.skipRebuildCadm = true;
            outcome.note = "Cleared scene (allBodies)";
            return true;
        }
        const uint32_t bid = params.bodyId;
        const auto it = std::find_if(bodies_.begin(), bodies_.end(), [&](const BodyEntry& b) { return b.bodyId == bid; });
        if (it == bodies_.end()) {
            err = "Body #" + std::to_string(bid) + " not found.";
            return false;
        }
        outcome.note = "Deleted body '" + it->name + "'";
        bodies_.erase(it);
        if (bodies_.empty()) {
            lastMesh_ = CadmMeshData{};
            currentCadm_.clear();
            resp.cadmBytes.clear();
            chainHash_ = nextKey;
            resp.chainHash = chainHash_;
            outcome.skipRebuildCadm = true;
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::RenameBody) {
        handled = true;
        const uint32_t bid = params.bodyId;
        BodyEntry* b = findBodyLocked(bid);
        if (!b) {
            err = "Body #" + std::to_string(bid) + " not found.";
            return false;
        }
        if (!params.name.empty()) b->name = params.name;
        if (!params.role.empty()) b->role = params.role;
        outcome.skipRebuildCadm = true;
        outcome.note = "Updated body '" + b->name + "'";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::CreatePrimitive) {
        handled = true;
        const std::string kind = params.kind.empty() ? "box" : params.kind;
        const std::string role = params.role.empty() ? "solid" : params.role;
        const Eigen::Vector3d origin = sm::optFbVec3(params.origin, params.hasOrigin, Eigen::Vector3d::Zero());
        Eigen::Vector3d dims = sm::optFbVec3(params.dims, params.hasDims, Eigen::Vector3d(1.0, 1.0, 1.0));
        if (!params.hasDims && params.heightM > 0.0 && kind != "box") {
            dims.z() = params.heightM;
        }
        const double r1 = params.hasRadius ? params.radius : (params.hasRadiusM ? params.radiusM : dims.x() * 0.5);
        const double r2 = params.radius2;

        std::unique_ptr<SmBrep> prim;
        if (!sm::createPrimitiveBrep(kind, origin, dims, r1, r2, prim, err)) return false;

        if (params.hasNormal || params.hasXAxis) {
            const PlaneFrame pf = parseAxisPlane(params, origin, Eigen::Vector3d::UnitZ());
            ff::seh::guardStatus([&] { return SmApiTranslate(prim.get(), sm::toSmVec(-origin)); });
            ff::seh::guardStatus([&] { return SmApiTransform(prim.get(), pf.toPlacement()); });
        }

        const std::string bName = params.name.empty() ? (kind + "_" + std::to_string(nextBodyId_)) : params.name;
        if (params.addAsNewBody || bodies_.empty()) {
            addBodyLocked(std::move(prim), bName, role);
        } else {
            setSingleBodyLocked(std::move(prim), bName, role);
        }
        if (sourceName_.empty()) sourceName_ = bName + ".smb";
        outcome.note = "CreatePrimitive(" + kind + ") -> " + bName;
        return true;
    }

    if (opCode == ff::cad::CadOpCode::CreateEnclosure) {
        handled = true;
        const std::string& shape = params.shape;
        const bool subtractModel = params.subtractModel;
        const bool keepSolid = params.keepTargetBody;
        std::array<double, 6> pad = {0.5, 1.5, 0.5, 0.5, 0.5, 0.5};
        for (size_t i = 0; i < std::min<size_t>(6, params.padding.size()); ++i) {
            pad[i] = std::max(0.0, params.padding[i]);
        }

        Eigen::AlignedBox3d baseBox(Eigen::Vector3d(-1.0, -0.6, -0.5), Eigen::Vector3d(1.0, 0.6, 0.5));
        Eigen::Vector3d padNeg(0.0, 0.0, 0.0);
        Eigen::Vector3d padPos(0.0, 0.0, 0.0);
        if (!bodies_.empty()) {
            Eigen::AlignedBox3d allBox;
            for (const auto& b : bodies_) {
                Eigen::AlignedBox3d bb;
                if (sm::brepBoundingBox(b.brep.get(), bb)) allBox.extend(bb);
            }
            if (!allBox.isEmpty()) {
                baseBox = allBox;
                padNeg = Eigen::Vector3d(pad[0], pad[2], pad[4]);
                padPos = Eigen::Vector3d(pad[1], pad[3], pad[5]);
            }
        }
        std::unique_ptr<SmBrep> env;
        if (!createPaddedBoundingBoxBrep(baseBox, padNeg, padPos, shape, env, err)) return false;

        if (!bodies_.empty() && subtractModel) {
            for (auto& b : bodies_) {
                auto cutter = sm::cloneBrep(b.brep.get());
                if (!cutter) {
                    err = "CreateEnclosure: SmApiBrepCopy failed for body '" + b.name + "'.";
                    return false;
                }
                std::string bErr;
                if (!sm::applyBooleanOnBody(env, cutter, "subtract", bErr)) {
                    err = "CreateEnclosure subtract failed on body '" + b.name + "': " + bErr;
                    return false;
                }
            }
            if (keepSolid) {
                addBodyLocked(std::move(env), "Fluid_Enclosure", "fluid");
            } else {
                setSingleBodyLocked(std::move(env), "Fluid_Enclosure", "fluid");
            }
            outcome.note = "Enclosure subtracted active CAD";
        } else {
            if (bodies_.empty()) {
                setSingleBodyLocked(std::move(env), "Fluid_Enclosure", "fluid");
            } else {
                addBodyLocked(std::move(env), "Fluid_Enclosure", "fluid");
            }
            if (sourceName_.empty()) sourceName_ = "enclosure.smb";
            outcome.note = "Enclosure solid created";
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::ProjectImprint) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid for ProjectImprint.";
            return false;
        }
        const PlaneFrame pf = parseAxisPlane(params, Eigen::Vector3d::Zero(), -Eigen::Vector3d::UnitZ());
        sm::SmCurvePool pool;
        if (params.fromSessionCurves && params.entities.empty()) {
            if (curves_.empty()) {
                err = "ProjectImprint(fromSessionCurves) requires active session sketch curves.";
                return false;
            }
            for (const auto& ce : curves_) {
                if (!ce.curve) continue;
                if (isConstructionCurveLabel(ce.label)) continue;
                auto cc = cloneCurve(ce.curve.get());
                if (!cc) continue;
                if (cc->IsKindOf(SmBSplineCurve_TYPE)) {
                    pool.addBspline(static_cast<SmBSplineCurve*>(cc.release()));
                } else {
                    pool.addCurve(cc.release());
                }
            }
        } else {
            if (!sm::buildSketchCurvesFromEntities(params.entities, params.offsetM, pf.toPlacement(), pool, err)) return false;
        }
        if (pool.curves.GetSize() == 0) {
            err = "ProjectImprint requires at least one sketch curve.";
            return false;
        }
        auto work = sm::cloneBrep(target->brep.get());
        if (!work) {
            err = "SmApiBrepCopy failed during ProjectImprint.";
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

        Eigen::AlignedBox3d targetFacesBox;
        Eigen::Vector3d targetFaceNormSum = Eigen::Vector3d::Zero();
        ULONG matchedTargetFaces = 0;
        if (!targetFids.empty()) {
            for (SmFace* f : findFacesByGlobalIdsLocked(work.get(), target->firstFaceId, targetFids)) {
                SmExtent3d fext;
                if (f->CalculateBoundingBox(fext, FALSE) == SM_SUCCESS) {
                    targetFacesBox.extend(sm::toEigen(fext.GetMin()));
                    targetFacesBox.extend(sm::toEigen(fext.GetMax()));
                }
                SmPoint3d fpt(0, 0, 0);
                Eigen::Vector3d fnorm = Eigen::Vector3d::Zero();
                std::string fkind;
                double frad = 0.0;
                if (sm::evaluateFaceFrame(f, nullptr, fpt, fnorm, fkind, frad)) {
                    targetFaceNormSum += fnorm;
                }
                ++matchedTargetFaces;
            }
            if (matchedTargetFaces == 0) {
                err = "ProjectImprint: requested target faceId(s) not found on body.";
                return false;
            }
        }

        Eigen::Vector3d curveCtr = Eigen::Vector3d::Zero();
        ULONG curveSamples = 0;
        for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
            if (!pool.curves[i]) continue;
            const SmExtent1d ivl = pool.curves[i]->GetNaturalInterval();
            SmPoint3d mp(0, 0, 0);
            if (pool.curves[i]->EvaluatePoint(0.5 * (ivl.GetMin() + ivl.GetMax()), mp) == SM_SUCCESS) {
                curveCtr += sm::toEigen(mp);
                ++curveSamples;
            }
        }
        if (curveSamples > 0) {
            curveCtr /= static_cast<double>(curveSamples);
        } else {
            curveCtr = pf.origin;
        }

        Eigen::Vector3d sweepDir = pf.normal;
        if (matchedTargetFaces > 0 && !params.hasNormal && targetFaceNormSum.norm() > sm::kZeroEps) {
            sweepDir = targetFaceNormSum.normalized();
        }
        if (matchedTargetFaces > 0 && !targetFacesBox.isEmpty()) {
            const Eigen::Vector3d toFace = targetFacesBox.center() - curveCtr;
            if (toFace.norm() > 1e-6 && sweepDir.dot(toFace) < 0.0) {
                sweepDir = -sweepDir;
            }
        }

        const auto beforeDiag = sm::computeBrepDiag(work.get());
        if (beforeDiag.isSolid) {
            Eigen::AlignedBox3d bb = beforeDiag.bbox;
            double tStart = 0.0;
            double sweepLen = 0.0;
            if (matchedTargetFaces > 0 && !targetFacesBox.isEmpty()) {
                auto projectBox = [&](const Eigen::AlignedBox3d& box, double& tMin, double& tMax) {
                    tMin = 1e30;
                    tMax = -1e30;
                    const Eigen::Vector3d bmin = box.min();
                    const Eigen::Vector3d bmax = box.max();
                    for (int cx = 0; cx < 2; ++cx) {
                        for (int cy = 0; cy < 2; ++cy) {
                            for (int cz = 0; cz < 2; ++cz) {
                                const Eigen::Vector3d corner(
                                    cx ? bmax.x() : bmin.x(),
                                    cy ? bmax.y() : bmin.y(),
                                    cz ? bmax.z() : bmin.z()
                                );
                                const double p = (corner - curveCtr).dot(sweepDir);
                                tMin = std::min(tMin, p);
                                tMax = std::max(tMax, p);
                            }
                        }
                    }
                };
                double fMin = 0.0, fMax = 0.0;
                double bMin = 0.0, bMax = 0.0;
                projectBox(targetFacesBox, fMin, fMax);
                projectBox(bb, bMin, bMax);
                const double bodyDiag = std::max(1e-3, bb.diagonal().norm());
                const double margin = std::clamp(0.02 * bodyDiag, 1e-3, 0.01);
                const double pastSpan = std::max(0.0, bMax - fMax);
                const double overshoot = (pastSpan > 1e-4) ? std::min(margin, 0.25 * pastSpan) : margin;
                tStart = std::min(0.0, fMin) - margin;
                const double tEnd = std::max(0.0, fMax) + overshoot;
                sweepLen = std::max(1e-3, tEnd - tStart);
            } else {
                const double halfSpan = std::max(1.0, bb.diagonal().norm() * 2.0 + (curveCtr - bb.center()).norm() * 1.5);
                tStart = -halfSpan;
                sweepLen = 2.0 * halfSpan;
            }

            const SmVector3d shiftBack = sm::toSmVec(sweepDir * tStart);
            for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
                if (pool.curves[i]) {
                    ff::seh::guardStatus([&] { return SmApiTranslate(pool.curves[i], shiftBack); });
                }
            }
            SmBrep* rawSheet = nullptr;
            const SmApiStatus swSt = ff::seh::guardStatus([&] {
                return SmApiCreateLinearSweep(pool.curves, sm::toSmVec(sweepDir), sweepLen, FALSE, rawSheet);
            });
            std::unique_ptr<SmBrep> toolSheet(rawSheet);
            if (swSt != SM_SUCCESS || !toolSheet) {
                err = "ProjectImprint sweep sheet failed (" + sm::statusToString(swSt) + ")";
                return false;
            }
            SmBrep* impRes = nullptr;
            const SmApiStatus impSt = ff::seh::guardStatus([&] {
                return SmApiBooleanWithOptions(
                    work.get(), toolSheet.get(), SM_BO_IMPRINT,
                    FALSE, TRUE, FALSE, FALSE, TRUE, impRes
                );
            });
            if (impSt != SM_SUCCESS || !impRes) {
                err = "ProjectImprint SMLib imprint failed (" + sm::statusToString(impSt) + ")";
                return false;
            }
            std::unique_ptr<SmBrep> resultOwner;
            if (impRes == work.get()) {
                resultOwner = std::move(work);
            } else {
                resultOwner.reset(impRes);
            }
            const auto afterDiag = sm::computeBrepDiag(resultOwner.get());
            const double volTol = std::max(1e-5, 0.02 * beforeDiag.volumeM3);
            const bool topologyChanged = (afterDiag.faceCount > beforeDiag.faceCount)
                || (afterDiag.edgeCount > beforeDiag.edgeCount);
            if (!afterDiag.isSolid || afterDiag.openEdgeCount > 0 || !topologyChanged || std::abs(afterDiag.volumeM3 - beforeDiag.volumeM3) > volTol) {
                err = "ProjectImprint did not imprint cleanly onto closed solid (faces="
                    + std::to_string(afterDiag.faceCount) + ", edges=" + std::to_string(afterDiag.edgeCount)
                    + ", oe=" + std::to_string(afterDiag.openEdgeCount) + ")";
                return false;
            }
            target->brep = std::move(resultOwner);
            target->markDirty();
            outcome.note = "ProjectImprint Solid (f:" + std::to_string(beforeDiag.faceCount)
                + "->" + std::to_string(afterDiag.faceCount)
                + " e:" + std::to_string(beforeDiag.edgeCount)
                + "->" + std::to_string(afterDiag.edgeCount) + ")";
            return true;
        }

        ULONG applied = 0;
        for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
            SmCurve* c = pool.curves[i];
            if (!c) continue;
            SmBSplineCurve* bspPtr = nullptr;
            std::unique_ptr<SmBSplineCurve> ownedBsp;
            if (c->IsKindOf(SmBSplineCurve_TYPE)) {
                bspPtr = static_cast<SmBSplineCurve*>(c);
            } else {
                SmBSplineCurve* convRaw = nullptr;
                const SmStatus exSt = ff::seh::guardStatus<SmStatus>([&] {
                    return c->MakeExactBSplineIfPossible(convRaw);
                });
                if (exSt == SM_SUCCESS && convRaw) {
                    ownedBsp.reset(convRaw);
                    bspPtr = convRaw;
                } else {
                    const SmContext* cctx = c->GetContext();
                    if (!cctx) cctx = SmApiGetOrCreateContext();
                    const SmExtent1d ivl = c->GetNaturalInterval();
                    SmTArray<double> breaks;
                    breaks.Add(ivl.GetMin());
                    breaks.Add(ivl.GetMax());
                    double maxGap = 0.0;
                    SmBSplineCurve* appRaw = nullptr;
                    const SmStatus appSt = ff::seh::guardStatus<SmStatus>([&] {
                        return c->ApproximateCurve(*cctx, breaks, 1e-5, maxGap, appRaw, FALSE, FALSE, TRUE);
                    });
                    if (appSt == SM_SUCCESS && appRaw) {
                        ownedBsp.reset(appRaw);
                        bspPtr = appRaw;
                    }
                }
            }
            if (bspPtr) {
                const SmApiStatus ptSt = ff::seh::guardStatus([&] {
                    return SmApiProjectAndTrim(work.get(), bspPtr, sm::toSmVec(sweepDir), sm::toSmPoint(curveCtr));
                });
                if (ptSt == SM_SUCCESS) ++applied;
            }
        }
        const auto afterSheet = sm::computeBrepDiag(work.get());
        if (applied == 0 || afterSheet.faceCount == 0) {
            err = "SmApiProjectAndTrim did not intersect target sheet B-Rep.";
            return false;
        }
        target->brep = std::move(work);
        target->markDirty();
        outcome.note = "SmApiProjectAndTrim (" + std::to_string(applied) + " curves)";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::MirrorBody) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid to mirror.";
            return false;
        }
        const PlaneFrame pf = parseAxisPlane(params, Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitX());
        const SmAxis2Placement mirrorPl = pf.toPlacement();
        if (params.keepOriginal) {
            auto mirrored = sm::cloneBrep(target->brep.get());
            if (!mirrored) {
                err = "SmApiBrepCopy failed during MirrorBody";
                return false;
            }
            const SmStatus mSt = ff::seh::guardStatus<SmStatus>([&] {
                return mirrored->Mirror(mirrorPl);
            });
            if (mSt != SM_SUCCESS) {
                err = "SmBrep::Mirror failed";
                return false;
            }
            addBodyLocked(std::move(mirrored), target->name + "_Mirror", target->role);
        } else {
            target->ensureUniqueBrep();
            const SmStatus mSt = ff::seh::guardStatus<SmStatus>([&] {
                return target->brep->Mirror(mirrorPl);
            });
            if (mSt != SM_SUCCESS) {
                err = "SmBrep::Mirror failed";
                return false;
            }
            target->markDirty();
        }
        outcome.note = "SmBrep::Mirror";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::PatternBody) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep solid to pattern.";
            return false;
        }
        const int count = std::clamp<int>(static_cast<int>(params.count), 2, 64);
        const std::string baseName = target->name;
        const std::string baseRole = target->role;
        SmBrep* srcPtr = target->brep.get();

        if (params.kind == "circular") {
            const Eigen::Vector3d axisOrig = sm::optFbVec3(params.axisOrigin, params.hasAxisOrigin, Eigen::Vector3d::Zero());
            const Eigen::Vector3d axisDir = sm::safeNormalized(
                sm::optFbVec3(params.axisDir, params.hasAxisDir, Eigen::Vector3d::UnitZ()),
                Eigen::Vector3d::UnitZ()
            );
            const double totalDeg = params.totalAngleDeg;
            const double stepDeg = (std::abs(totalDeg - 360.0) < 1e-3)
                ? (360.0 / static_cast<double>(count))
                : (totalDeg / static_cast<double>(count - 1));
            for (int i = 1; i < count; ++i) {
                auto copy = sm::cloneBrep(srcPtr);
                if (!copy) {
                    err = "SmApiBrepCopy failed in circular PatternBody";
                    return false;
                }
                SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiRotate(copy.get(), sm::toSmVec(axisOrig), sm::toSmVec(axisDir), stepDeg * i);
                });
                if (st != SM_SUCCESS) {
                    err = "SmApiRotate failed in circular PatternBody (" + sm::statusToString(st) + ")";
                    return false;
                }
                addBodyLocked(std::move(copy), baseName + "_P" + std::to_string(i + 1), baseRole);
            }
            outcome.note = "Circular Pattern (" + std::to_string(count) + "x)";
        } else {
            const Eigen::Vector3d dir = sm::safeNormalized(
                sm::optFbVec3(params.direction, params.hasDirection, Eigen::Vector3d::UnitX()),
                Eigen::Vector3d::UnitX()
            );
            const double pitch = (std::abs(params.pitchM) > 1e-9) ? params.pitchM : 0.25;
            for (int i = 1; i < count; ++i) {
                auto copy = sm::cloneBrep(srcPtr);
                if (!copy) {
                    err = "SmApiBrepCopy failed in linear PatternBody";
                    return false;
                }
                const Eigen::Vector3d delta = dir * (pitch * static_cast<double>(i));
                SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiTranslate(copy.get(), sm::toSmVec(delta));
                });
                if (st != SM_SUCCESS) {
                    err = "SmApiTranslate failed in linear PatternBody (" + sm::statusToString(st) + ")";
                    return false;
                }
                addBodyLocked(std::move(copy), baseName + "_P" + std::to_string(i + 1), baseRole);
            }
            outcome.note = "Linear Pattern (" + std::to_string(count) + "x)";
        }
        return true;
    }

    if (opCode == ff::cad::CadOpCode::LoftProfiles) {
        handled = true;
        const ULONG deg = static_cast<ULONG>(std::clamp<uint32_t>(params.degree, 1, 3));
        if (params.faceIds.size() >= 2) {
            if (bodies_.empty()) {
                err = "LoftProfiles: no active bodies for requested faceIds.";
                return false;
            }
            SmTArray<SmFace*> loftFaces;
            for (uint32_t wantFid : params.faceIds) {
                const std::unordered_set<uint32_t> want = {wantFid};
                for (auto& b : bodies_) {
                    const auto matched = findFacesByGlobalIdsLocked(b.brep.get(), b.firstFaceId, want);
                    if (!matched.empty()) {
                        loftFaces.Add(matched.front());
                        break;
                    }
                }
            }
            if (loftFaces.GetSize() < 2) {
                err = "LoftProfiles requires at least 2 valid faceIds in the session.";
                return false;
            }
            auto buildSkinFromFaceCurves = [&](std::unique_ptr<SmBrep>& outBrep, std::string& fbErr) -> bool {
                std::vector<std::unique_ptr<SmCurve>> ownedCrvs;
                SmTArray<ULONG> counts;
                SmTArray<const SmCurve*> crvs;
                for (ULONG fi = 0; fi < loftFaces.GetSize(); ++fi) {
                    SmFace* f = loftFaces[fi];
                    if (!f) continue;
                    SmTArray<ULONG> loopCnts;
                    SmTArray<SmEdge*> bEdges;
                    SmTArray<SmOrientType> orients;
                    if (SmApiFaceGetBoundaryLoops(f, loopCnts, bEdges, orients) != SM_SUCCESS || loopCnts.GetSize() == 0) {
                        fbErr = "SmApiFaceGetBoundaryLoops failed for loft face.";
                        return false;
                    }
                    const ULONG nOuter = loopCnts[0];
                    ULONG added = 0;
                    const SmContext* fctx = f->GetContext();
                    if (!fctx) fctx = SmApiGetOrCreateContext();
                    for (ULONG k = 0; k < nOuter && k < bEdges.GetSize(); ++k) {
                        SmCurve* orig = bEdges[k] ? bEdges[k]->GetCurve() : nullptr;
                        if (!orig) continue;
                        SmCurve* cp = nullptr;
                        if (orig->Copy(*fctx, cp) == SM_SUCCESS && cp) {
                            ownedCrvs.emplace_back(cp);
                            crvs.Add(cp);
                            ++added;
                        }
                    }
                    if (added == 0) {
                        fbErr = "Loft face has no outer loop curves.";
                        return false;
                    }
                    counts.Add(added);
                }
                if (counts.GetSize() < 2) {
                    fbErr = "LoftProfiles requires at least 2 valid face loops.";
                    return false;
                }
                SmBrep* rawPrim = nullptr;
                const SmApiStatus pst = ff::seh::guardStatus([&] {
                    return SmApiCreateSkinPrimitive(counts, crvs, deg, TRUE, rawPrim, nullptr, nullptr, nullptr);
                });
                if (pst != SM_SUCCESS || !rawPrim) {
                    fbErr = "SmApiCreateSkinPrimitive failed (" + sm::statusToString(pst) + ")";
                    return false;
                }
                outBrep.reset(rawPrim);
                return true;
            };

            std::unique_ptr<SmBrep> skinOwner;
            SmTArray<SmFace*> newFaces;
            SmBrep* rawSkin = nullptr;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateSkinFromFaces(loftFaces, deg, newFaces, rawSkin);
            });
            if (st == SM_SUCCESS && rawSkin) {
                skinOwner.reset(rawSkin);
                const double tol = sm::computeModelTol(skinOwner.get());
                SmTArray<SmEdge*> skinEdges;
                SmApiGetEdges(skinOwner.get(), skinEdges);
                std::vector<SmEdge*> lamEdges;
                for (ULONG ei = 0; ei < skinEdges.GetSize(); ++ei) {
                    if (skinEdges[ei] && skinEdges[ei]->IsLamina() == TRUE) {
                        lamEdges.push_back(skinEdges[ei]);
                    }
                }
                if (!lamEdges.empty()) {
                    ULONG capsAdded = 0;
                    ff::modeling::capCoplanarEdgesOnBrep(skinOwner.get(), lamEdges, tol, capsAdded);
                    if (capsAdded > 0) {
                        ULONG stitched = 0, lamina = 0;
                        double maxV = 0.0, maxE = 0.0;
                        const double sTol = std::max(tol, 1e-5);
                        ff::seh::guardStatus([&] {
                            return SmApiStitchAdvanced(skinOwner.get(), sTol, TRUE, TRUE, TRUE, TRUE, stitched, lamina, maxV, maxE);
                        });
                    }
                }
                sm::ensureWatertightSolid(skinOwner);
            }
            std::string usedMethod = "SmApiCreateSkinFromFaces";
            auto d = skinOwner ? sm::computeBrepDiag(skinOwner.get()) : sm::BrepDiag{};
            if (!skinOwner || d.faceCount == 0 || d.volumeM3 <= sm::kZeroEps) {
                std::unique_ptr<SmBrep> primSkin;
                std::string primErr;
                if (!buildSkinFromFaceCurves(primSkin, primErr)) {
                    err = (st != SM_SUCCESS)
                        ? ("SmApiCreateSkinFromFaces failed (" + sm::statusToString(st) + "); " + primErr)
                        : ("SmApiCreateSkinFromFaces produced degenerate/empty B-Rep; " + primErr);
                    return false;
                }
                sm::ensureWatertightSolid(primSkin);
                d = sm::computeBrepDiag(primSkin.get());
                if (d.faceCount == 0 || d.volumeM3 <= sm::kZeroEps) {
                    err = "LoftProfiles produced degenerate/empty B-Rep from selected faces.";
                    return false;
                }
                skinOwner = std::move(primSkin);
                usedMethod = "SmApiCreateSkinPrimitive";
            }
            addBodyLocked(std::move(skinOwner), "Loft_" + std::to_string(nextBodyId_), "solid");
            outcome.note = usedMethod + " (" + std::to_string(loftFaces.GetSize()) + " faces)";
            return true;
        }
        if (!params.profileA.empty() && !params.profileB.empty()) {
            const PlaneFrame pf = parseAxisPlane(params);
            const double loftH = params.heightM;
            if (!std::isfinite(loftH) || loftH <= 1e-6) {
                err = "LoftProfiles from profileA/profileB requires positive heightM.";
                return false;
            }
            const SmAxis2Placement plA = pf.toPlacement();
            PlaneFrame pfB = pf;
            pfB.origin = pf.origin + pf.normal * loftH;
            const SmAxis2Placement plB = pfB.toPlacement();
            sm::SmCurvePool poolA, poolB;
            if (!sm::buildSketchCurvesFromEntities(params.profileA, 0.0, plA, poolA, err)) return false;
            if (!sm::buildSketchCurvesFromEntities(params.profileB, 0.0, plB, poolB, err)) return false;
            SmTArray<ULONG> counts;
            counts.Add(poolA.curves.GetSize());
            counts.Add(poolB.curves.GetSize());
            SmTArray<const SmCurve*> crvs;
            for (ULONG i = 0; i < poolA.curves.GetSize(); ++i) crvs.Add(poolA.curves[i]);
            for (ULONG i = 0; i < poolB.curves.GetSize(); ++i) crvs.Add(poolB.curves[i]);
            SmBrep* rawSkin = nullptr;
            const SmApiStatus stSkin = ff::seh::guardStatus([&] {
                return SmApiCreateSkinPrimitive(counts, crvs, deg, TRUE, rawSkin, nullptr, nullptr, nullptr);
            });
            if (stSkin != SM_SUCCESS || !rawSkin) {
                err = "SmApiCreateSkinPrimitive failed (" + sm::statusToString(stSkin) + ")";
                return false;
            }
            std::unique_ptr<SmBrep> skinOwner(rawSkin);
            sm::ensureWatertightSolid(skinOwner);
            const auto d = sm::computeBrepDiag(skinOwner.get());
            if (d.faceCount == 0 || d.volumeM3 <= sm::kZeroEps) {
                err = "SmApiCreateSkinPrimitive produced degenerate/empty B-Rep.";
                return false;
            }
            addBodyLocked(std::move(skinOwner), "Loft_" + std::to_string(nextBodyId_), "solid");
            outcome.note = "SmApiCreateSkinPrimitive (2 profiles)";
            return true;
        }
        err = "LoftProfiles requires at least 2 valid faceIds or profileA+profileB sketch curves.";
        return false;
    }

    if (opCode == ff::cad::CadOpCode::MoveTransform) {
        handled = true;
        const std::string& mode = params.mode;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid to move/rotate.";
            return false;
        }
        std::vector<uint32_t> targetIds;
        if (params.allBodies) {
            for (const auto& b : bodies_) targetIds.push_back(b.bodyId);
        } else if (BodyEntry* t = resolveTargetBodyLocked(params)) {
            targetIds.push_back(t->bodyId);
        }
        if (targetIds.empty()) {
            err = "No target B-Rep solid found for MoveTransform.";
            return false;
        }

        auto applyOne = [&](SmBrep* brep) -> SmApiStatus {
            if (mode == "rotate") {
                const Eigen::Vector3d o = sm::optFbVec3(params.origin, params.hasOrigin, Eigen::Vector3d::Zero());
                const Eigen::Vector3d a = sm::safeNormalized(
                    sm::optFbVec3(params.axisVec, params.hasAxisVec,
                        sm::optFbVec3(params.axisDir, params.hasAxisDir, Eigen::Vector3d::UnitZ())),
                    Eigen::Vector3d::UnitZ()
                );
                const double deg = params.hasAngleDeg ? params.angleDeg : 0.0;
                return ff::seh::guardStatus([&] {
                    return SmApiRotate(brep, sm::toSmVec(o), sm::toSmVec(a), deg);
                });
            }
            if (mode == "scale") {
                const Eigen::Vector3d sc = sm::optFbVec3(
                    params.scaleVec, params.hasScaleVec,
                    Eigen::Vector3d(params.scale, params.scale, params.scale)
                );
                if (!sc.allFinite() || sc.x() <= 0.0 || sc.y() <= 0.0 || sc.z() <= 0.0) {
                    err = "MoveTransform(scale) requires strictly positive finite scale factors.";
                    return SM_ERR_INVALID_INPUT;
                }
                const Eigen::Vector3d pivot = sm::optFbVec3(params.origin, params.hasOrigin, Eigen::Vector3d::Zero());
                const SmApiStatus sst = ff::seh::guardStatus([&] {
                    return SmApiScaleByPt(brep, sm::toSmVec(pivot), sm::toSmVec(sc));
                });
                if (sst != SM_SUCCESS) return sst;
                Eigen::AlignedBox3d sbb;
                if (sm::brepBoundingBox(brep, sbb) && !sbb.isEmpty()) {
                    const double diag = sbb.diagonal().norm();
                    if (std::isfinite(diag) && diag > sm::kZeroEps) {
                        SmTol::SetModelSizeEstimate(*brep, diag);
                    }
                }
                return SM_SUCCESS;
            }
            const Eigen::Vector3d tr = sm::optFbVec3(params.translate, params.hasTranslate, Eigen::Vector3d::Zero());
            return ff::seh::guardStatus([&] {
                return SmApiTranslate(brep, sm::toSmVec(tr));
            });
        };

        SmApiStatus st = SM_SUCCESS;
        for (uint32_t bid : targetIds) {
            BodyEntry* t = findBodyLocked(bid);
            if (!t) continue;
            if (params.copy) {
                auto clone = sm::cloneBrep(t->brep.get());
                if (!clone) {
                    err = "SmApiBrepCopy failed for MoveTransform(copy=true)";
                    return false;
                }
                st = applyOne(clone.get());
                if (st != SM_SUCCESS) break;
                const std::string cName = t->name + "_Copy";
                const std::string cRole = t->role;
                addBodyLocked(std::move(clone), cName, cRole);
            } else {
                t->ensureUniqueBrep();
                st = applyOne(t->brep.get());
                if (st != SM_SUCCESS) break;
                const bool isRigid = (mode == "translate" || mode == "rotate");
                if (isRigid && t->cachedTess && t->cachedTess->valid) {
                    const uint64_t newRev = ++t->revision;
                    auto newTess = std::make_shared<CachedBodyTess>(*t->cachedTess);
                    newTess->revision = newRev;
                    const bool isRot = (mode == "rotate");
                    const Eigen::Vector3d tr = isRot
                        ? Eigen::Vector3d::Zero()
                        : sm::optFbVec3(params.translate, params.hasTranslate, Eigen::Vector3d::Zero());
                    const Eigen::Vector3d o = isRot
                        ? sm::optFbVec3(params.origin, params.hasOrigin, Eigen::Vector3d::Zero())
                        : Eigen::Vector3d::Zero();
                    const Eigen::Vector3d a = isRot
                        ? sm::safeNormalized(
                            sm::optFbVec3(params.axisVec, params.hasAxisVec,
                                sm::optFbVec3(params.axisDir, params.hasAxisDir, Eigen::Vector3d::UnitZ())),
                            Eigen::Vector3d::UnitZ())
                        : Eigen::Vector3d::UnitZ();
                    const double rad = (isRot && params.hasAngleDeg)
                        ? (params.angleDeg * 3.14159265358979323846 / 180.0)
                        : 0.0;
                    const Eigen::Matrix3d rotM = isRot
                        ? Eigen::AngleAxisd(rad, a).toRotationMatrix()
                        : Eigen::Matrix3d::Identity();
                    const size_t nv = newTess->positions.size() / 3;
                    for (size_t vi = 0; vi < nv; ++vi) {
                        Eigen::Vector3d pt(
                            newTess->positions[vi * 3],
                            newTess->positions[vi * 3 + 1],
                            newTess->positions[vi * 3 + 2]
                        );
                        if (isRot) {
                            pt = o + rotM * (pt - o);
                            Eigen::Vector3d nm(
                                newTess->normals[vi * 3],
                                newTess->normals[vi * 3 + 1],
                                newTess->normals[vi * 3 + 2]
                            );
                            nm = rotM * nm;
                            newTess->normals[vi * 3] = static_cast<float>(nm.x());
                            newTess->normals[vi * 3 + 1] = static_cast<float>(nm.y());
                            newTess->normals[vi * 3 + 2] = static_cast<float>(nm.z());
                        } else {
                            pt += tr;
                        }
                        newTess->positions[vi * 3] = static_cast<float>(pt.x());
                        newTess->positions[vi * 3 + 1] = static_cast<float>(pt.y());
                        newTess->positions[vi * 3 + 2] = static_cast<float>(pt.z());
                    }
                    t->cachedTess = std::move(newTess);
                    if (t->cachedDiag && t->cachedDiag->valid) {
                        auto newDiag = std::make_shared<CachedBodyDiag>(*t->cachedDiag);
                        newDiag->revision = newRev;
                        if (isRot) {
                            sm::brepBoundingBox(t->brep.get(), newDiag->diag.bbox, false);
                            newDiag->diag.centroid = o + rotM * (newDiag->diag.centroid - o);
                        } else {
                            newDiag->diag.bbox = Eigen::AlignedBox3d(
                                newDiag->diag.bbox.min() + tr,
                                newDiag->diag.bbox.max() + tr
                            );
                            newDiag->diag.centroid += tr;
                        }
                        t->cachedDiag = std::move(newDiag);
                    }
                } else {
                    t->markDirty();
                }
            }
        }
        if (st != SM_SUCCESS) {
            if (err.empty()) {
                err = "SMLib MoveTransform failed (" + sm::statusToString(st) + ")";
            }
            return false;
        }
        outcome.note = (mode == "rotate" ? "SmApiRotate" : (mode == "scale" ? "SmApiScale" : "SmApiTranslate"))
            + std::string(params.copy ? " (Copy)" : "");
        return true;
    }

    return true;
}

}
