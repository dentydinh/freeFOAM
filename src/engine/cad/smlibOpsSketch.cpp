#include "smlibModelingHelpers.hpp"

namespace ff {

namespace {

bool ensureBsplineInPlane(const SmCurve* crv, SmBSplineCurve*& outBs) {
    outBs = nullptr;
    if (!crv) return false;
    SmBSplineCurve* exactBs = nullptr;
    const SmStatus exactSt = ff::seh::guardStatus<SmStatus>([&] {
        return crv->MakeExactBSplineIfPossible(exactBs);
    });
    if (exactSt == SM_SUCCESS && exactBs) {
        outBs = exactBs;
        return true;
    }
    outBs = nullptr;
    const SmContext* ctx = crv->GetContext();
    if (!ctx) ctx = SmApiGetOrCreateContext();
    if (crv->IsKindOf(SmBSplineCurve_TYPE)) {
        SmCurve* rawCopy = nullptr;
        const SmStatus cpSt = ff::seh::guardStatus<SmStatus>([&] {
            return crv->Copy(*ctx, rawCopy);
        });
        if (cpSt == SM_SUCCESS && rawCopy && rawCopy->IsKindOf(SmBSplineCurve_TYPE)) {
            outBs = static_cast<SmBSplineCurve*>(rawCopy);
            return true;
        }
        std::unique_ptr<SmCurve> cleanup(rawCopy);
    }
    const SmExtent1d ivl = crv->GetNaturalInterval();
    const double tMin = ivl.GetMin();
    const double tMax = ivl.GetMax();
    if (std::isfinite(tMin) && std::isfinite(tMax) && tMax > tMin + sm::kZeroEps) {
        SmTArray<double> breakParams;
        breakParams.Add(tMin);
        breakParams.Add(tMax);
        double maxGap = 0.0;
        SmBSplineCurve* approxBs = nullptr;
        const SmStatus appSt = ff::seh::guardStatus<SmStatus>([&] {
            return crv->ApproximateCurve(*ctx, breakParams, 1e-5, maxGap, approxBs, FALSE, FALSE, TRUE);
        });
        if (appSt == SM_SUCCESS && approxBs) {
            outBs = approxBs;
            return true;
        }
        std::unique_ptr<SmBSplineCurve> cleanup(approxBs);
    }
    return false;
}

struct MeetingCorner {
    size_t i = 0;
    size_t j = 0;
    bool iAtEnd = true;
    bool jAtEnd = false;
    Eigen::Vector3d pt = Eigen::Vector3d::Zero();
};

std::vector<MeetingCorner> findMeetingCorners(
    const std::vector<std::unique_ptr<SmCurve>>& curves,
    double meetTol
) {
    std::vector<MeetingCorner> corners;
    const size_t n = curves.size();
    for (size_t i = 0; i < n; ++i) {
        if (!curves[i]) continue;
        const SmExtent1d ivlA = curves[i]->GetNaturalInterval();
        SmPoint3d a0p(0, 0, 0), a1p(0, 0, 0);
        curves[i]->GetEnds(a0p, a1p);
        const Eigen::Vector3d a0 = sm::toEigen(a0p);
        const Eigen::Vector3d a1 = sm::toEigen(a1p);
        if ((a0 - a1).norm() <= meetTol || curves[i]->IsClosed(ivlA, meetTol) == TRUE) continue;

        for (size_t j = i + 1; j < n; ++j) {
            if (!curves[j]) continue;
            const SmExtent1d ivlB = curves[j]->GetNaturalInterval();
            SmPoint3d b0p(0, 0, 0), b1p(0, 0, 0);
            curves[j]->GetEnds(b0p, b1p);
            const Eigen::Vector3d b0 = sm::toEigen(b0p);
            const Eigen::Vector3d b1 = sm::toEigen(b1p);
            if ((b0 - b1).norm() <= meetTol || curves[j]->IsClosed(ivlB, meetTol) == TRUE) continue;

            double bestDist = meetTol + 1.0;
            bool bestIEnd = true;
            bool bestJEnd = false;
            Eigen::Vector3d bestPt = Eigen::Vector3d::Zero();

            const std::array<std::tuple<double, bool, bool, Eigen::Vector3d>, 4> cands = {{
                {(a0 - b0).norm(), false, false, 0.5 * (a0 + b0)},
                {(a0 - b1).norm(), false, true,  0.5 * (a0 + b1)},
                {(a1 - b0).norm(), true,  false, 0.5 * (a1 + b0)},
                {(a1 - b1).norm(), true,  true,  0.5 * (a1 + b1)},
            }};
            for (const auto& c : cands) {
                if (std::get<0>(c) < bestDist) {
                    bestDist = std::get<0>(c);
                    bestIEnd = std::get<1>(c);
                    bestJEnd = std::get<2>(c);
                    bestPt = std::get<3>(c);
                }
            }
            if (bestDist <= meetTol) {
                corners.push_back({i, j, bestIEnd, bestJEnd, bestPt});
            }
        }
    }
    return corners;
}

bool computeTrimmedEndpointParam(
    const SmCurve* crv,
    bool atEnd,
    double setback,
    double& outParam,
    SmPoint3d& outPt,
    SmExtent1d& outNewIvl
) {
    if (!crv || setback <= 1e-9) return false;
    const SmExtent1d ivl = crv->GetNaturalInterval();
    const double tMin = ivl.GetMin();
    const double tMax = ivl.GetMax();
    if (!std::isfinite(tMin) || !std::isfinite(tMax) || tMax <= tMin + 1e-9) return false;
    double len = 0.0;
    if (sm::curveLengthSafe(crv, ivl, len) != SM_SUCCESS || len <= setback + 1e-6) return false;
    SmBoolean pastEnd = FALSE;
    const double startParam = atEnd ? tMax : tMin;
    const double signedDist = atEnd ? -setback : setback;
    const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return crv->FindParameterAtArcLength(startParam, signedDist, outParam, &pastEnd);
    });
    if (st != SM_SUCCESS) return false;
    if (pastEnd == TRUE || !std::isfinite(outParam)) return false;
    const double pTol = std::max(1e-7, (tMax - tMin) * 1e-6);
    if (outParam <= tMin + pTol || outParam >= tMax - pTol) return false;
    if (crv->EvaluatePoint(outParam, outPt) != SM_SUCCESS) return false;
    outNewIvl = atEnd ? SmExtent1d(tMin, outParam) : SmExtent1d(outParam, tMax);
    return true;
}

}

bool SmlibSession::Impl::tryHandleSketchOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    OpOutcome& outcome,
    std::string& err,
    bool& handled
) {
    handled = false;

    if (opCode == ff::cad::CadOpCode::SketchOffset2D) {
        handled = true;
        const PlaneFrame pf = parseAxisPlane(params);
        const SmAxis2Placement localXy = sm::makePlanePlacement(Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitZ());
        if (!std::isfinite(params.offsetM) || std::abs(params.offsetM) <= 1e-12) {
            err = "SketchOffset2D requires a non-zero finite offsetM.";
            return false;
        }
        const double dist = params.offsetM;
        const bool buildFace = params.buildFace;
        const bool roundCorners = params.roundCorners;

        sm::SmCurvePool pool;
        if (!sm::buildSketchCurvesFromEntities(params.entities, 0.0, localXy, pool, err)) return false;

        std::vector<std::vector<std::array<double, 2>>> polys2d;
        SmBrep* offProfBrep = nullptr;
        const ULONG sideType = (dist >= 0.0) ? 2 : 1;
        const SmApiStatus opSt = (std::abs(dist) > 1e-6)
            ? ff::seh::guardStatus([&] {
                return SmApiCreateOffsetProfile(
                    pool.curves, std::abs(dist), sideType, roundCorners ? TRUE : FALSE, FALSE, offProfBrep
                );
            })
            : SM_ERR;
        if (opSt == SM_SUCCESS && offProfBrep) {
            std::unique_ptr<SmBrep> offProfOwner(offProfBrep);
            SmTArray<SmEdge*> oEdges;
            SmApiGetEdges(offProfOwner.get(), oEdges);
            uint32_t count = 0;
            if (buildFace) {
                for (ULONG i = 0; i < oEdges.GetSize(); ++i) {
                    SmCurve* c = oEdges[i] ? oEdges[i]->GetCurve() : nullptr;
                    if (!c) continue;
                    auto poly = sm::sampleCurveToPlane2d(
                        c, Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitX(), Eigen::Vector3d::UnitY(), 32
                    );
                    if (poly.size() >= 2) polys2d.push_back(std::move(poly));
                }
                outcome.offsetCurveCount = static_cast<uint32_t>(polys2d.size());
                outcome.polylines2d = std::move(polys2d);
                ff::seh::guardStatus([&] { return SmApiTransform(offProfOwner.get(), pf.toPlacement()); });
                addBodyLocked(std::move(offProfOwner), "SketchOffset_" + std::to_string(nextBodyId_), "surface");
                outcome.note = "SmApiCreateOffsetProfile -> PlanarFace (" + std::to_string(outcome.offsetCurveCount) + " curves)";
                return true;
            }
            std::vector<std::unique_ptr<SmCurve>> newCurves;
            for (ULONG i = 0; i < oEdges.GetSize(); ++i) {
                SmCurve* c = oEdges[i] ? oEdges[i]->GetCurve() : nullptr;
                if (!c) continue;
                if (auto cloned = cloneCurve(c)) {
                    ff::seh::guardStatus([&] { return SmApiTransform(cloned.get(), pf.toPlacement()); });
                    newCurves.push_back(std::move(cloned));
                    ++count;
                }
            }
            replaceActiveGroupCurvesLocked(params.groupId, params.label.empty() ? "OffsetCurve" : params.label, std::move(newCurves));
            lastSketchPlane_ = pf;
            exportSessionCurves2dLocked(pf, outcome.polylines2d);
            outcome.offsetCurveCount = count;
            outcome.note = "SmApiCreateOffsetProfile (" + std::to_string(outcome.offsetCurveCount) + " curves)";
            outcome.skipRebuildCadm = false;
            return true;
        }

        sm::SmCurvePool outPool;
        for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
            SmBSplineCurve* bsOwnedRaw = nullptr;
            SmBSplineCurve* bsInput = nullptr;
            if (pool.curves[i] && pool.curves[i]->IsKindOf(SmBSplineCurve_TYPE)) {
                bsInput = static_cast<SmBSplineCurve*>(pool.curves[i]);
            } else if (ensureBsplineInPlane(pool.curves[i], bsOwnedRaw)) {
                bsInput = bsOwnedRaw;
            }
            std::unique_ptr<SmBSplineCurve> bsOwned(bsOwnedRaw);
            if (!bsInput) continue;
            SmBSplineCurve* offCrv = nullptr;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiOffsetCurve(bsInput, dist, offCrv);
            });
            if (st == SM_SUCCESS && offCrv) {
                polys2d.push_back(sm::sampleCurveToPlane2d(
                    offCrv, Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitX(), Eigen::Vector3d::UnitY(), 40
                ));
                ff::seh::guardStatus([&] { return SmApiTransform(offCrv, pf.toPlacement()); });
                outPool.addBspline(offCrv);
            }
        }
        if (outPool.curves.GetSize() == 0) {
            err = "SmApiOffsetCurve produced no valid offset curves (distance=" + std::to_string(dist) + ")";
            return false;
        }
        outcome.offsetCurveCount = static_cast<uint32_t>(polys2d.size());
        outcome.polylines2d = std::move(polys2d);
        if (buildFace) {
            SmBrep* rawFace = nullptr;
            const SmApiStatus pfSt = ff::seh::guardStatus([&] {
                return SmApiCreatePlanarFaces(outPool.curves, rawFace);
            });
            if (pfSt == SM_SUCCESS && rawFace) {
                outPool.releaseAll();
                addBodyLocked(std::unique_ptr<SmBrep>(rawFace), "SketchOffset_" + std::to_string(nextBodyId_), "surface");
                outcome.note = "SmApiOffsetCurve -> PlanarFace (" + std::to_string(outcome.offsetCurveCount) + " curves)";
                return true;
            }
        }
        std::vector<std::unique_ptr<SmCurve>> offsetCurves3d;
        offsetCurves3d.reserve(outPool.owned.size());
        for (auto& ownedCrv : outPool.owned) {
            if (ownedCrv) offsetCurves3d.push_back(std::move(ownedCrv));
        }
        outPool.releaseAll();
        replaceActiveGroupCurvesLocked(params.groupId, params.label.empty() ? "OffsetCurve" : params.label, std::move(offsetCurves3d));
        lastSketchPlane_ = pf;
        exportSessionCurves2dLocked(pf, outcome.polylines2d);
        outcome.note = "SmApiOffsetCurve (" + std::to_string(outcome.offsetCurveCount) + " curves)";
        outcome.skipRebuildCadm = false;
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchFillet2D) {
        handled = true;
        const PlaneFrame pf = parseAxisPlane(params);
        const SmAxis2Placement localXy = sm::makePlanePlacement(Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitZ());
        const double radius = std::max(1e-4, std::abs(params.hasRadiusM ? params.radiusM : 0.01));
        const bool buildFace = params.buildFace;
        const bool isChamfer = (params.mode == "chamfer");

        sm::SmCurvePool pool;
        if (!sm::buildSketchCurvesFromEntities(params.entities, 0.0, localXy, pool, err)) return false;
        if (pool.curves.GetSize() < 2) {
            err = "SketchFillet2D requires at least 2 curves.";
            return false;
        }

        std::vector<std::unique_ptr<SmCurve>> workCurves;
        workCurves.reserve(pool.curves.GetSize());
        for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
            if (auto cp = cloneCurve(pool.curves[i])) {
                workCurves.push_back(std::move(cp));
            }
        }

        const double meetTol = 1e-4;
        const std::vector<MeetingCorner> corners = findMeetingCorners(workCurves, meetTol);
        if (corners.empty()) {
            err = "SketchFillet2D: no meeting curve endpoints found within tolerance.";
            return false;
        }

        sm::SmCurvePool bevelPool;
        ULONG modifiedCorners = 0;
        if (isChamfer) {
            for (const auto& mc : corners) {
                auto c1Clone = cloneCurve(workCurves[mc.i].get());
                auto c2Clone = cloneCurve(workCurves[mc.j].get());
                if (!c1Clone || !c2Clone) continue;
                double t1New = 0.0;
                double t2New = 0.0;
                SmPoint3d p1Trim(0, 0, 0);
                SmPoint3d p2Trim(0, 0, 0);
                SmExtent1d ivl1New;
                SmExtent1d ivl2New;
                if (!computeTrimmedEndpointParam(c1Clone.get(), mc.iAtEnd, radius, t1New, p1Trim, ivl1New)) continue;
                if (!computeTrimmedEndpointParam(c2Clone.get(), mc.jAtEnd, radius, t2New, p2Trim, ivl2New)) continue;
                if ((sm::toEigen(p1Trim) - sm::toEigen(p2Trim)).norm() <= 1e-6) continue;
                if (ff::seh::guardStatus<SmStatus>([&] { return c1Clone->Trim(ivl1New, FALSE, TRUE); }) != SM_SUCCESS) continue;
                if (ff::seh::guardStatus<SmStatus>([&] { return c2Clone->Trim(ivl2New, FALSE, TRUE); }) != SM_SUCCESS) continue;
                SmLine* bevelRaw = nullptr;
                const SmApiStatus lsSt = ff::seh::guardStatus([&] {
                    return SmApiCreateLineSegment(p1Trim, p2Trim, bevelRaw);
                });
                if (lsSt != SM_SUCCESS || !bevelRaw) continue;
                workCurves[mc.i] = std::move(c1Clone);
                workCurves[mc.j] = std::move(c2Clone);
                bevelPool.addBspline(bevelRaw);
                ++modifiedCorners;
            }
            if (modifiedCorners == 0) {
                err = "SketchFillet2D (chamfer) could not chamfer any corner at distance=" + std::to_string(radius);
                return false;
            }
        } else {
            for (const auto& mc : corners) {
                SmCurve* c1 = workCurves[mc.i].get();
                SmCurve* c2 = workCurves[mc.j].get();
                if (!c1 || !c2 || c1 == c2) continue;
                SmCurveFilletExecutive fexec(c1, c2, radius, TRUE, FALSE);
                SmBSplineCurve* filletArc = nullptr;
                const SmStatus fst = ff::seh::guardStatus<SmStatus>([&] {
                    return fexec.DoFillet(filletArc);
                });
                if (fst == SM_SUCCESS && filletArc) {
                    bevelPool.addBspline(filletArc);
                    ++modifiedCorners;
                }
            }
            if (modifiedCorners == 0) {
                err = "SmCurveFilletExecutive could not fillet any corner at radius=" + std::to_string(radius);
                return false;
            }
        }

        std::vector<std::vector<std::array<double, 2>>> polys2d;
        sm::SmCurvePool finalPool;
        for (const auto& up : workCurves) {
            SmCurve* c = up.get();
            if (!c) continue;
            auto poly = sm::sampleCurveToPlane2d(
                c, Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitX(), Eigen::Vector3d::UnitY(), 24
            );
            if (poly.size() >= 2) polys2d.push_back(std::move(poly));
            if (auto cp = cloneCurve(c)) {
                ff::seh::guardStatus([&] { return SmApiTransform(cp.get(), pf.toPlacement()); });
                finalPool.addCurve(cp.release());
            }
        }
        for (ULONG i = 0; i < bevelPool.curves.GetSize(); ++i) {
            SmCurve* c = bevelPool.curves[i];
            if (!c) continue;
            auto poly = sm::sampleCurveToPlane2d(
                c, Eigen::Vector3d::Zero(), Eigen::Vector3d::UnitX(), Eigen::Vector3d::UnitY(), 24
            );
            if (poly.size() >= 2) polys2d.push_back(std::move(poly));
            if (auto cp = cloneCurve(c)) {
                ff::seh::guardStatus([&] { return SmApiTransform(cp.get(), pf.toPlacement()); });
                finalPool.addCurve(cp.release());
            }
        }
        outcome.filletCurveCount = static_cast<uint32_t>(polys2d.size());
        outcome.filletedCorners = static_cast<uint32_t>(modifiedCorners);
        outcome.polylines2d = std::move(polys2d);
        const std::string opTag = isChamfer ? "SmApiCreateLineSegment Chamfer2D" : "SmCurveFilletExecutive";
        if (buildFace) {
            SmBrep* rawFace = nullptr;
            const SmApiStatus pfSt = ff::seh::guardStatus([&] {
                return SmApiCreatePlanarFaces(finalPool.curves, rawFace);
            });
            if (pfSt == SM_SUCCESS && rawFace) {
                finalPool.releaseAll();
                addBodyLocked(std::unique_ptr<SmBrep>(rawFace), (isChamfer ? "SketchChamfer_" : "SketchFillet_") + std::to_string(nextBodyId_), "surface");
                outcome.note = opTag + " -> PlanarFace (" + std::to_string(modifiedCorners) + " corners)";
                return true;
            }
        }
        std::vector<std::unique_ptr<SmCurve>> filletCurves3d;
        filletCurves3d.reserve(finalPool.owned.size());
        for (auto& ownedCrv : finalPool.owned) {
            if (ownedCrv) filletCurves3d.push_back(std::move(ownedCrv));
        }
        finalPool.releaseAll();
        replaceActiveGroupCurvesLocked(params.groupId, params.label.empty() ? (isChamfer ? "ChamferCurve" : "FilletCurve") : params.label, std::move(filletCurves3d));
        lastSketchPlane_ = pf;
        exportSessionCurves2dLocked(pf, outcome.polylines2d);
        outcome.note = opTag + " (" + std::to_string(modifiedCorners) + " corners)";
        outcome.skipRebuildCadm = false;
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchTrim2D) {
        handled = true;
        const PlaneFrame pf = parseAxisPlane(params);
        const SmAxis2Placement pl = pf.toPlacement();
        const bool fromSession = params.fromSessionCurves || params.entities.empty();
        sm::SmCurvePool pool;
        if (fromSession) {
            if (curves_.empty()) {
                err = "SketchTrim2D: no active SMLib sketch curves in session.";
                return false;
            }
            for (const auto& ce : curves_) {
                if (isConstructionCurveLabel(ce.label)) continue;
                if (auto cloned = cloneCurve(ce.curve.get())) {
                    pool.addCurve(cloned.release());
                }
            }
        } else {
            if (!sm::buildSketchCurvesFromEntities(params.entities, 0.0, pl, pool, err)) return false;
        }
        if (pool.curves.GetSize() < 2) {
            err = "SketchTrim2D requires at least 2 sketch curves.";
            return false;
        }

        const ULONG nCrv = pool.curves.GetSize();
        std::vector<std::array<double, 2>> interPts2d;
        std::vector<std::vector<double>> splitParams(nCrv);
        for (ULONG i = 0; i < nCrv; ++i) {
            for (ULONG j = i + 1; j < nCrv; ++j) {
                SmTArray<SmPoint3d> pts;
                SmTArray<double> t1, t2;
                const SmApiStatus ist = ff::seh::guardStatus([&] {
                    return SmApiIntersectCurves(pool.curves[i], pool.curves[j], &pts, &t1, &t2);
                });
                if (ist == SM_SUCCESS) {
                    for (ULONG k = 0; k < pts.GetSize(); ++k) {
                        const Eigen::Vector3d rel = sm::toEigen(pts[k]) - pf.origin;
                        interPts2d.push_back({sm::cleanZero(rel.dot(pf.xAxis)), sm::cleanZero(rel.dot(pf.yAxis))});
                    }
                    for (ULONG k = 0; k < t1.GetSize(); ++k) splitParams[i].push_back(t1[k]);
                    for (ULONG k = 0; k < t2.GetSize(); ++k) splitParams[j].push_back(t2[k]);
                }
            }
        }

        const bool keepLongestOnly = params.keepLongest;
        std::vector<std::unique_ptr<SmCurve>> trimmedOwned;

        for (ULONG i = 0; i < nCrv; ++i) {
            SmCurve* src = pool.curves[i];
            if (!src) continue;
            const SmContext* ctx = src->GetContext();
            if (!ctx) ctx = SmApiGetOrCreateContext();
            const SmExtent1d fullIvl = src->GetNaturalInterval();
            const double tMin = fullIvl.GetMin();
            const double tMax = fullIvl.GetMax();
            const double span = tMax - tMin;
            const double pTol = std::max(1e-6, span * 1e-6);

            auto& rawTs = splitParams[i];
            std::sort(rawTs.begin(), rawTs.end());
            std::vector<double> interiorTs;
            for (double t : rawTs) {
                if (t <= tMin + pTol || t >= tMax - pTol) continue;
                if (interiorTs.empty() || std::abs(t - interiorTs.back()) > pTol) {
                    interiorTs.push_back(t);
                }
            }

            std::vector<std::unique_ptr<SmCurve>> pieces;
            if (interiorTs.empty()) {
                if (auto cp = cloneCurve(src)) pieces.push_back(std::move(cp));
            } else {
                std::unique_ptr<SmCurve> head = cloneCurve(src);
                bool splitAllOk = (head != nullptr);
                if (splitAllOk) {
                    for (size_t idx = interiorTs.size(); idx > 0; --idx) {
                        const double tSplit = interiorTs[idx - 1];
                        const SmExtent1d curIvl = head->GetNaturalInterval();
                        const double curTol = std::max(1e-7, (curIvl.GetMax() - curIvl.GetMin()) * 1e-6);
                        if (tSplit <= curIvl.GetMin() + curTol || tSplit >= curIvl.GetMax() - curTol) continue;
                        SmCurve* tailRaw = nullptr;
                        const SmStatus sst = ff::seh::guardStatus<SmStatus>([&] {
                            return head->CreateBySplitCurve(*ctx, tSplit, tailRaw);
                        });
                        if (sst == SM_SUCCESS && tailRaw) {
                            pieces.emplace_back(tailRaw);
                        } else {
                            std::unique_ptr<SmCurve> tailCleanup(tailRaw);
                            splitAllOk = false;
                            break;
                        }
                    }
                    if (splitAllOk && head) {
                        pieces.push_back(std::move(head));
                        std::reverse(pieces.begin(), pieces.end());
                    } else {
                        pieces.clear();
                    }
                }
                if (pieces.empty()) {
                    std::vector<double> bounds;
                    bounds.push_back(tMin);
                    for (double t : interiorTs) bounds.push_back(t);
                    bounds.push_back(tMax);
                    for (size_t s = 0; s + 1 < bounds.size(); ++s) {
                        auto segClone = cloneCurve(src);
                        if (!segClone) continue;
                        SmExtent1d segIvl(bounds[s], bounds[s + 1]);
                        if (ff::seh::guardStatus<SmStatus>([&] { return segClone->Trim(segIvl, FALSE, TRUE); }) == SM_SUCCESS) {
                            pieces.push_back(std::move(segClone));
                        }
                    }
                }
            }

            if (pieces.empty()) continue;
            size_t keepIdx = 0;
            if (keepLongestOnly && pieces.size() > 1) {
                double bestLen = -1.0;
                for (size_t s = 0; s < pieces.size(); ++s) {
                    double len = 0.0;
                    if (sm::curveLengthSafe(pieces[s].get(), pieces[s]->GetNaturalInterval(), len) == SM_SUCCESS && len > bestLen) {
                        bestLen = len;
                        keepIdx = s;
                    }
                }
            }
            for (size_t s = 0; s < pieces.size(); ++s) {
                if (keepLongestOnly && pieces.size() > 1 && s != keepIdx) continue;
                trimmedOwned.push_back(std::move(pieces[s]));
            }
        }

        if (trimmedOwned.empty()) {
            err = "SketchTrim2D produced no valid trimmed curves.";
            return false;
        }

        const uint32_t groupId = std::max<uint32_t>(1, params.groupId);
        const std::string lbl = params.label.empty() ? "TrimmedCurve" : params.label;
        if (params.groupId > 0 && params.mode == "byGroup") {
            curves_.erase(
                std::remove_if(curves_.begin(), curves_.end(), [&](const CurveEntry& ce) {
                    return ce.groupId == params.groupId;
                }),
                curves_.end()
            );
        } else {
            curves_.clear();
            nextCurveId_ = 1;
        }
        for (auto& owned : trimmedOwned) {
            if (!owned) continue;
            CurveEntry ce;
            ce.curveId = nextCurveId_++;
            ce.groupId = groupId;
            ce.label = lbl;
            ce.curve = std::move(owned);
            curves_.push_back(std::move(ce));
        }

        lastSketchPlane_ = pf;
        outcome.note = "SmApiIntersectCurves Trim2D (intersections=" + std::to_string(interPts2d.size()) + ", curves=" + std::to_string(curves_.size()) + ")";
        outcome.intersectionPoints2d = std::move(interPts2d);
        exportSessionCurves2dLocked(pf, outcome.polylines2d);
        outcome.skipRebuildCadm = false;
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchSectionFromBrep) {
        handled = true;
        BodyEntry* target = resolveTargetBodyLocked(params);
        if (!target) {
            err = "No active SMLib B-Rep for SketchSectionFromBrep.";
            return false;
        }
        const PlaneFrame pf = parseAxisPlane(params);
        SmTArray<SmCurve*> crvs;
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiIntersectBrepWithPlane(target->brep.get(), sm::toSmVec(pf.origin), sm::toSmVec(pf.normal), crvs);
        });
        if (st != SM_SUCCESS) {
            sm::destroySmArray(crvs);
            err = "SmApiIntersectBrepWithPlane failed (" + sm::statusToString(st) + ")";
            return false;
        }
        const uint32_t groupId = std::max<uint32_t>(1, params.groupId);
        const std::string lbl = params.label.empty() ? "SectionCurve" : params.label;
        uint32_t addedCount = 0;
        for (ULONG i = 0; i < crvs.GetSize(); ++i) {
            std::unique_ptr<SmCurve> owned(crvs[i]);
            if (!owned) continue;
            CurveEntry ce;
            ce.curveId = nextCurveId_++;
            ce.groupId = groupId;
            ce.label = lbl;
            ce.curve = std::move(owned);
            curves_.push_back(std::move(ce));
            ++addedCount;
        }
        crvs.RemoveAll();
        outcome.sectionCurveCount = addedCount;
        lastSketchPlane_ = pf;
        exportSessionCurves2dLocked(pf, outcome.polylines2d);
        outcome.note = "SmApiIntersectBrepWithPlane -> 2D Sketch (" + std::to_string(addedCount) + " curves)";
        outcome.skipRebuildCadm = (addedCount == 0);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchBoolean2D) {
        handled = true;
        const PlaneFrame pf = parseAxisPlane(params);
        const SmAxis2Placement pl = pf.toPlacement();
        const std::string mode = params.mode.empty() ? "union" : params.mode;

        sm::SmCurvePool poolA, poolB;
        if (!sm::buildSketchCurvesFromEntities(params.profileA, 0.0, pl, poolA, err)) return false;
        if (!sm::buildSketchCurvesFromEntities(params.profileB, 0.0, pl, poolB, err)) return false;

        SmBrep* rawA = nullptr;
        SmBrep* rawB = nullptr;
        const SmApiStatus pfA = ff::seh::guardStatus([&] { return SmApiCreatePlanarFaces(poolA.curves, rawA); });
        if (pfA != SM_SUCCESS || !rawA) {
            err = "SketchBoolean2D: SmApiCreatePlanarFaces failed for profileA";
            return false;
        }
        poolA.releaseAll();
        std::unique_ptr<SmBrep> brepA(rawA);
        const SmApiStatus pfB = ff::seh::guardStatus([&] { return SmApiCreatePlanarFaces(poolB.curves, rawB); });
        if (pfB != SM_SUCCESS || !rawB) {
            err = "SketchBoolean2D: SmApiCreatePlanarFaces failed for profileB";
            return false;
        }
        poolB.releaseAll();
        std::unique_ptr<SmBrep> brepB(rawB);

        Sm2DBooleanOperationType op2d = SM_2D_UNION;
        if (mode == "diff" || mode == "difference" || mode == "subtract") {
            op2d = SM_2D_DIFFERENCE;
        } else if (mode == "intersect" || mode == "intersection" || mode == "isect") {
            op2d = SM_2D_INTERSECTION;
        } else if (mode == "union") {
            op2d = SM_2D_UNION;
        } else {
            err = "SketchBoolean2D: unknown mode '" + mode + "'";
            return false;
        }
        SmBrep* res2d = nullptr;
        const SmApiStatus bst = ff::seh::guardStatus([&] {
            return SmApiBoolean2d(brepA.get(), brepB.get(), op2d, res2d);
        });
        if (bst != SM_SUCCESS || !res2d) {
            err = "SmApiBoolean2d failed (" + sm::statusToString(bst) + ")";
            return false;
        }
        brepB.release();
        std::unique_ptr<SmBrep> res2dOwner;
        if (res2d == brepA.get()) {
            res2dOwner = std::move(brepA);
        } else {
            res2dOwner.reset(res2d);
        }

        SmTArray<SmEdge*> resEdges;
        SmApiGetEdges(res2dOwner.get(), resEdges);
        std::vector<std::vector<std::array<double, 2>>> polys2d;
        for (ULONG i = 0; i < resEdges.GetSize(); ++i) {
            SmCurve* c = resEdges[i] ? resEdges[i]->GetCurve() : nullptr;
            if (!c) continue;
            auto poly = sm::sampleCurveToPlane2d(c, pf.origin, pf.xAxis, pf.yAxis, 32);
            if (poly.size() >= 2) polys2d.push_back(std::move(poly));
        }
        SmTArray<SmFace*> resFaces;
        SmApiGetFaces(res2dOwner.get(), resFaces);
        outcome.boolean2dFaces = static_cast<uint32_t>(resFaces.GetSize());
        outcome.polylines2d = std::move(polys2d);
        if (params.buildFace) {
            addBodyLocked(std::move(res2dOwner), "SketchBool2D_" + std::to_string(nextBodyId_), "surface");
            outcome.note = "SmApiBoolean2d (" + mode + ") -> Surface";
            return true;
        }
        std::vector<std::unique_ptr<SmCurve>> boolCurves3d;
        for (ULONG i = 0; i < resEdges.GetSize(); ++i) {
            SmCurve* c = resEdges[i] ? resEdges[i]->GetCurve() : nullptr;
            if (!c) continue;
            if (auto cloned = cloneCurve(c)) {
                boolCurves3d.push_back(std::move(cloned));
            }
        }
        replaceActiveGroupCurvesLocked(params.groupId, params.label.empty() ? "Bool2DCurve" : params.label, std::move(boolCurves3d));
        lastSketchPlane_ = pf;
        exportSessionCurves2dLocked(pf, outcome.polylines2d);
        outcome.note = "SmApiBoolean2d (" + mode + ", loops=" + std::to_string(outcome.polylines2d.size()) + ")";
        outcome.skipRebuildCadm = false;
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchAddCurve) {
        handled = true;
        const PlaneFrame pf = parseAxisPlane(params);
        const SmAxis2Placement pl = pf.toPlacement();
        sm::SmCurvePool pool;
        if (!sm::buildSketchCurvesFromEntities(params.entities, params.offsetM, pl, pool, err)) return false;
        const uint32_t groupId = std::max<uint32_t>(1, params.groupId);
        const std::string lbl = params.label.empty() ? "SketchCurve" : params.label;
        const size_t added = pool.owned.size();
        for (auto& ownedCrv : pool.owned) {
            if (!ownedCrv) continue;
            CurveEntry ce;
            ce.curveId = nextCurveId_++;
            ce.groupId = groupId;
            ce.label = lbl;
            ce.curve = std::move(ownedCrv);
            curves_.push_back(std::move(ce));
        }
        pool.releaseAll();
        lastSketchPlane_ = pf;
        bool hasSpline = false;
        for (const auto& ent : params.entities) {
            if (ent && ent->kind == "spline") {
                hasSpline = true;
                break;
            }
        }
        if (hasSpline) {
            exportSessionCurves2dLocked(pf, outcome.polylines2d);
        }
        if (sourceName_.empty()) {
            sourceName_ = "Sketch_" + std::to_string(groupId) + ".smb";
        }
        outcome.note = "SketchAddCurve (" + std::to_string(added) + " curve, total=" + std::to_string(curves_.size()) + ")";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchClearCurves) {
        handled = true;
        if (params.groupId > 0 && params.mode == "byGroup") {
            curves_.erase(
                std::remove_if(curves_.begin(), curves_.end(), [&](const CurveEntry& ce) {
                    return ce.groupId == params.groupId;
                }),
                curves_.end()
            );
        } else {
            curves_.clear();
            nextCurveId_ = 1;
        }
        if (bodies_.empty() && curves_.empty()) {
            currentCadm_.clear();
            lastMesh_ = CadmMeshData{};
            outcome.skipRebuildCadm = true;
            outcome.note = "SketchClearCurves (scene empty)";
            return true;
        }
        outcome.note = "SketchClearCurves (remaining=" + std::to_string(curves_.size()) + ")";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchSolidify) {
        handled = true;
        const bool fromSession = params.fromSessionCurves || params.entities.empty();
        sm::SmCurvePool pool;
        if (fromSession) {
            if (curves_.empty()) {
                err = "SketchSolidify: no active SMLib sketch curves in session";
                return false;
            }
            for (const auto& ce : curves_) {
                if (isConstructionCurveLabel(ce.label)) continue;
                if (auto cloned = cloneCurve(ce.curve.get())) {
                    pool.addCurve(cloned.release());
                }
            }
        } else {
            const PlaneFrame pf = parseAxisPlane(params);
            const SmAxis2Placement pl = pf.toPlacement();
            if (!sm::buildSketchCurvesFromEntities(params.entities, params.offsetM, pl, pool, err)) return false;
        }

        SmBrep* rawFace = nullptr;
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiCreatePlanarFaces(pool.curves, rawFace);
        });
        if (st != SM_SUCCESS || !rawFace) {
            err = "SketchSolidify: SmApiCreatePlanarFaces failed (" + sm::statusToString(st) + ")";
            return false;
        }
        pool.releaseAll();
        if (fromSession) {
            curves_.clear();
        }
        std::unique_ptr<SmBrep> sheet(rawFace);
        const std::string bName = params.name.empty()
            ? ("Surface_" + std::to_string(nextBodyId_))
            : params.name;
        const uint32_t newBodyId = nextBodyId_;
        addBodyLocked(std::move(sheet), bName, "surface");
        if (sourceName_.empty()) sourceName_ = bName + ".smb";
        outcome.createdSurfaceBodyId = newBodyId;
        outcome.note = "SolidifySketch -> Planar Surface (SmApiCreatePlanarFaces)";
        return true;
    }

    if (opCode == ff::cad::CadOpCode::SketchRevolve
        || opCode == ff::cad::CadOpCode::SketchPipeSweep)
    {
        handled = true;
        const std::string opName = opCodeName(opCode);
        const PlaneFrame pf = parseAxisPlane(params);
        const SmAxis2Placement pl = pf.toPlacement();
        const bool fromSession = params.fromSessionCurves && !curves_.empty();
        sm::SmCurvePool pool;
        if (fromSession) {
            for (const auto& ce : curves_) {
                if (isConstructionCurveLabel(ce.label)) continue;
                if (auto cloned = cloneCurve(ce.curve.get())) {
                    pool.addCurve(cloned.release());
                }
            }
            if (pool.curves.GetSize() == 0) {
                err = opName + ": no active SMLib sketch curves in session";
                return false;
            }
        } else {
            if (!sm::buildSketchCurvesFromEntities(params.entities, params.offsetM, pl, pool, err)) return false;
        }

        const std::string mode = params.mode.empty() ? "newBody" : params.mode;
        const std::string bName = params.name.empty()
            ? (opName + "_" + std::to_string(nextBodyId_))
            : params.name;
        std::unique_ptr<SmBrep> created;
        std::string createdRole = "solid";

        if (opCode == ff::cad::CadOpCode::SketchRevolve) {
            const Eigen::Vector3d basePt = sm::optFbVec3(params.axisOrigin, params.hasAxisOrigin, pf.origin);
            const Eigen::Vector3d axisDir = sm::safeNormalized(
                sm::optFbVec3(params.axisDir, params.hasAxisDir, pf.yAxis),
                Eigen::Vector3d::UnitY()
            );
            const double angleDeg = std::clamp(params.hasAngleDeg ? params.angleDeg : 360.0, 1.0, 360.0);
            SmBrep* rawRev = nullptr;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateRotationalSweep(
                    pool.curves, sm::toSmPoint(basePt), sm::toSmVec(axisDir), angleDeg, TRUE, rawRev
                );
            });
            if (st != SM_SUCCESS || !rawRev) {
                err = "SmApiCreateRotationalSweep failed (" + sm::statusToString(st) + ")";
                return false;
            }
            created.reset(rawRev);
            sm::ensureWatertightSolid(created);
            outcome.note = "SmApiCreateRotationalSweep (" + std::to_string(angleDeg) + " deg)";
        } else {
            const double pipeR = std::max(1e-4, (params.pipeRadiusM > 1e-6) ? params.pipeRadiusM : 0.05);
            std::vector<std::unique_ptr<SmBSplineCurve>> segCurves;
            segCurves.reserve(pool.curves.GetSize());
            for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
                SmBSplineCurve* tmp = nullptr;
                if (ensureBsplineInPlane(pool.curves[i], tmp) && tmp) {
                    segCurves.emplace_back(tmp);
                }
            }
            if (segCurves.empty()) {
                err = "SketchPipeSweep requires a valid path curve.";
                return false;
            }
            if (segCurves.size() == 1) {
                SmBrep* rawPipe = nullptr;
                const SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiCreatePipeSweep(pipeR, segCurves[0].get(), TRUE, rawPipe);
                });
                if (st != SM_SUCCESS || !rawPipe) {
                    err = "SmApiCreatePipeSweep failed (" + sm::statusToString(st) + ")";
                    return false;
                }
                created.reset(rawPipe);
                sm::ensureWatertightSolid(created);
                outcome.note = "SmApiCreatePipeSweep (R=" + std::to_string(pipeR) + " m, segs=1)";
            } else {
                const double sweepScale = (pipeR < 0.5) ? (1.0 / pipeR) : 1.0;
                const bool useScale = std::abs(sweepScale - 1.0) > 1e-6;
                SmTArray<SmBSplineCurve*> bspArr;
                for (auto& seg : segCurves) {
                    if (useScale) {
                        ff::seh::guardStatus([&] {
                            return SmApiScale(seg.get(), SmVector3d(sweepScale, sweepScale, sweepScale));
                        });
                    }
                    bspArr.Add(seg.get());
                }
                ff::seh::guardStatus([&] { return SmApiOrderCurves(bspArr); });
                SmTArray<SmCurve*> pathCurves;
                for (ULONG i = 0; i < bspArr.GetSize(); ++i) {
                    if (bspArr[i]) pathCurves.Add(bspArr[i]);
                }
                SmBSplineCurve* profRaw = nullptr;
                const SmApiStatus circSt = ff::seh::guardStatus([&] {
                    return SmApiCreateCircle(SmPoint3d(0.0, 0.0, 0.0), pipeR * sweepScale, profRaw);
                });
                std::unique_ptr<SmBSplineCurve> profOwner(profRaw);
                if (circSt != SM_SUCCESS || !profOwner) {
                    err = "SketchPipeSweep SmApiCreateCircle failed (" + sm::statusToString(circSt) + ")";
                    return false;
                }
                SmTArray<SmCurve*> profileCurves;
                profileCurves.Add(profOwner.get());
                SmBrep* rawPipe = nullptr;
                const SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiCreateSweepAlongPlanarPath(profileCurves, pathCurves, TRUE, 3, rawPipe);
                });
                if (st != SM_SUCCESS || !rawPipe) {
                    err = "SmApiCreateSweepAlongPlanarPath failed (" + sm::statusToString(st) + ")";
                    return false;
                }
                created.reset(rawPipe);
                if (useScale) {
                    const double invScale = 1.0 / sweepScale;
                    ff::seh::guardStatus([&] {
                        return SmApiScale(created.get(), SmVector3d(invScale, invScale, invScale));
                    });
                    Eigen::AlignedBox3d pbb;
                    if (sm::brepBoundingBox(created.get(), pbb) && !pbb.isEmpty()) {
                        const double diag = pbb.diagonal().norm();
                        if (std::isfinite(diag) && diag > sm::kZeroEps) {
                            SmTol::SetModelSizeEstimate(*created, diag);
                        }
                    }
                }
                sm::ensureWatertightSolid(created);
                outcome.note = "SmApiCreateSweepAlongPlanarPath (R=" + std::to_string(pipeR) + " m, segs=" + std::to_string(pathCurves.GetSize()) + ")";
            }
        }

        if (fromSession) {
            curves_.clear();
        }
        if ((mode == "add" || mode == "cut") && !bodies_.empty()) {
            BodyEntry* target = resolveTargetBodyLocked(params);
            if (!target || !target->brep) {
                err = "No active target SMLib B-Rep solid for Sketch Boolean.";
                return false;
            }
            const std::string boolMode = (mode == "add") ? "union" : "subtract";
            if (!sm::applyBooleanOnBody(target->brep, created, boolMode, err)) {
                return false;
            }
            target->markDirty();
            outcome.note += " -> Boolean " + boolMode;
        } else {
            addBodyLocked(std::move(created), bName, createdRole);
            if (sourceName_.empty()) sourceName_ = bName + ".smb";
        }
        return true;
    }

    return true;
}

}
