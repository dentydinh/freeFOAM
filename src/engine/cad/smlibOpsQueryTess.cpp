#include "smlibModelingHelpers.hpp"

namespace ff {

bool SmlibSession::Impl::tryHandleReadOnlyOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    ff::cad::CadRpcResponseT& resp,
    std::string& err,
    bool& handled
) {
    handled = false;

    if (opCode == ff::cad::CadOpCode::CheckGeometry) {
        handled = true;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid to check.";
            return false;
        }
        bool allValid = true;
        ULONG totalPtrAsserts = 0;
        ULONG totalGeomAsserts = 0;
        ULONG totalOpen = 0;
        bool anyInverted = false;
        std::ostringstream note;
        note << "SMLib CheckGeometry (bodies=" << bodies_.size() << ")";
        for (const auto& b : bodies_) {
            const sm::BrepValidityReport vr = sm::validateBrep(b.brep.get(), SM_LEVEL_2);
            allValid = allValid && vr.valid;
            totalPtrAsserts += vr.ptrAssertCount;
            totalGeomAsserts += vr.geomAssertCount;
            totalOpen += vr.openEdgeCount;
            anyInverted = anyInverted || vr.invertedShell;
            note << " [" << b.name << ": " << vr.summary << "]";
        }
        note << " summary(valid=" << (allValid ? "true" : "false")
             << " ptrAsserts=" << totalPtrAsserts
             << " geomAsserts=" << totalGeomAsserts
             << " open=" << totalOpen
             << " inverted=" << (anyInverted ? "true" : "false") << ")";
        resp.cadmBytes.clear();
        resp.chainHash = chainHash_;
        populateResponseMetaLocked(resp, note.str(), false, 0, true);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::QueryHandleFrame) {
        handled = true;
        resp.cadmBytes.clear();
        resp.chainHash = chainHash_;
        if (bodies_.empty()) {
            populateResponseMetaLocked(resp, "QueryHandleFrame (empty)");
            return true;
        }
        const bool hasEdgeIds = !params.edgeIds.empty();
        const bool hasEdgeMid = params.hasEdgeMidpoint && params.edgeMidpoint;
        const bool expandChain = params.expandTangentChain;

        if (hasEdgeIds || hasEdgeMid) {
            SmEdge* bestEdge = nullptr;
            double bestParam = 0.0;
            SmPoint3d bestMidPt(0, 0, 0);

            if (hasEdgeIds) {
                const uint32_t wantEid = params.edgeIds[0];
                for (const auto& b : bodies_) {
                    SmTArray<SmEdge*> edges;
                    SmApiGetEdges(b.brep.get(), edges);
                    for (ULONG i = 0; i < edges.GetSize(); ++i) {
                        SmEdge* e = edges[i];
                        if (!e || readEdgeIdAttr(e) != wantEid) continue;
                        SmCurve* c = e->GetCurve();
                        if (!c) continue;
                        const SmExtent1d ivl = c->GetNaturalInterval();
                        bestParam = 0.5 * (ivl.GetMin() + ivl.GetMax());
                        if (c->EvaluatePoint(bestParam, bestMidPt) == SM_SUCCESS) {
                            bestEdge = e;
                            break;
                        }
                    }
                    if (bestEdge) break;
                }
            }

            if (!bestEdge && hasEdgeMid) {
                const Eigen::Vector3d qPt = sm::toEigen(*params.edgeMidpoint);
                double bestDist = 1e9;
                for (const auto& b : bodies_) {
                    double bodyDiag = 0.0;
                    Eigen::AlignedBox3d bb;
                    if (sm::brepBoundingBox(b.brep.get(), bb) && !bb.isEmpty()) {
                        bodyDiag = bb.diagonal().norm();
                    }
                    const double maxTol = std::max(1e-4, bodyDiag * 2e-3);
                    SmTArray<SmEdge*> edges;
                    SmApiGetEdges(b.brep.get(), edges);
                    for (ULONG i = 0; i < edges.GetSize(); ++i) {
                        SmEdge* e = edges[i];
                        SmCurve* c = e ? e->GetCurve() : nullptr;
                        if (!c) continue;
                        const SmExtent1d ivl = c->GetNaturalInterval();
                        const double midT = 0.5 * (ivl.GetMin() + ivl.GetMax());
                        SmPoint3d mp(0, 0, 0);
                        if (c->EvaluatePoint(midT, mp) != SM_SUCCESS) continue;
                        const double d = (sm::toEigen(mp) - qPt).norm();
                        if (d <= maxTol && d < bestDist) {
                            bestDist = d;
                            bestEdge = e;
                            bestParam = midT;
                            bestMidPt = mp;
                        }
                    }
                }
            }

            if (!bestEdge) {
                err = "QueryHandleFrame: no matching B-Rep edge found.";
                return false;
            }

            SmTArray<SmFace*> adjFaces;
            bestEdge->GetFaces(adjFaces);
            Eigen::Vector3d nSum = Eigen::Vector3d::Zero();
            for (ULONG i = 0; i < adjFaces.GetSize(); ++i) {
                SmPoint3d fp(0, 0, 0);
                Eigen::Vector3d fn = Eigen::Vector3d::Zero();
                std::string fk;
                double fr = 0.0;
                if (sm::evaluateFaceFrame(adjFaces[i], &bestMidPt, fp, fn, fk, fr)) {
                    nSum += fn;
                }
            }
            SmVector3d tanRaw(0, 0, 1);
            Eigen::Vector3d tangent = Eigen::Vector3d::Zero();
            if (SmApiEdgeTangent(bestEdge, bestParam, tanRaw) == SM_SUCCESS) {
                tangent = sm::safeNormalized(sm::toEigen(tanRaw), Eigen::Vector3d::UnitZ());
            }
            if (tangent.norm() > 0.5) {
                nSum -= tangent * nSum.dot(tangent);
            }
            Eigen::Vector3d bisector = sm::safeNormalized(nSum, Eigen::Vector3d::UnitZ());
            double outerAng = 1.5 * 3.14159265358979323846;
            bool isConcave = false;
            if (bestEdge->CalcOuterAngle(bestParam, outerAng) == SM_SUCCESS) {
                isConcave = (outerAng < 3.14159265358979323846);
            }
            const Eigen::Vector3d pullDir = isConcave ? bisector : -bisector;

            auto hf = std::make_unique<ff::cad::HandleFrameMetaT>();
            hf->isEdge = true;
            hf->anchor = sm::toFbVec3(sm::toEigen(bestMidPt));
            hf->normal = sm::toFbVec3(pullDir);
            hf->bisector = sm::toFbVec3(bisector);
            hf->isConcave = isConcave;
            hf->outerAngleDeg = sm::cleanZero(outerAng * (180.0 / 3.14159265358979323846));
            hf->surfaceKind = "edge";
            hf->radiusM = 0.0;

            if (expandChain) {
                SmTArray<SmEdge*> chainEdges;
                SmTArray<SmOrientType> chainOrients;
                if (bestEdge->FindTangentEdgeString(5.0, chainEdges, chainOrients) == SM_SUCCESS && chainEdges.GetSize() > 0) {
                    for (ULONG i = 0; i < chainEdges.GetSize(); ++i) {
                        SmEdge* ce = chainEdges[i];
                        if (!ce) continue;
                        const uint32_t eid = readEdgeIdAttr(ce);
                        if (eid != 0) hf->tangentChainEdgeIds.push_back(eid);
                        SmCurve* c = ce->GetCurve();
                        if (!c) continue;
                        const SmExtent1d ivl = c->GetNaturalInterval();
                        SmPoint3d mp(0, 0, 0);
                        if (c->EvaluatePoint(0.5 * (ivl.GetMin() + ivl.GetMax()), mp) == SM_SUCCESS) {
                            hf->tangentChainMidpoints.emplace_back(
                                sm::cleanZero(mp.x), sm::cleanZero(mp.y), sm::cleanZero(mp.z)
                            );
                        }
                    }
                }
            }
            resp.handleFrame = std::move(hf);
            populateResponseMetaLocked(resp, "QueryHandleFrame (edge)");
            return true;
        }

        const uint32_t pickedFaceId = params.faceId;
        SmFace* foundFace = nullptr;
        if (pickedFaceId == 0) {
            for (const auto& b : bodies_) {
                SmTArray<SmFace*> faces;
                SmApiGetFaces(b.brep.get(), faces);
                if (faces.GetSize() > 0 && faces[0]) {
                    foundFace = faces[0];
                    break;
                }
            }
        } else {
            const std::unordered_set<uint32_t> want = {pickedFaceId};
            for (const auto& b : bodies_) {
                const auto matched = findFacesByGlobalIdsLocked(b.brep.get(), b.firstFaceId, want);
                if (!matched.empty()) {
                    foundFace = matched.front();
                    break;
                }
            }
        }
        if (!foundFace) {
            err = "QueryHandleFrame: faceId not found.";
            return false;
        }
        SmPoint3d hintPt(0, 0, 0);
        const bool hasHint = params.hasPickPoint && params.pickPoint;
        if (hasHint) {
            hintPt = sm::toSmPoint(sm::toEigen(*params.pickPoint));
        }
        SmPoint3d anchorPt(0, 0, 0);
        Eigen::Vector3d faceNorm = Eigen::Vector3d::UnitZ();
        std::string sKind;
        double sRad = 0.0;
        if (!sm::evaluateFaceFrame(foundFace, hasHint ? &hintPt : nullptr, anchorPt, faceNorm, sKind, sRad)) {
            err = "QueryHandleFrame: evaluateFaceFrame failed.";
            return false;
        }
        auto hf = std::make_unique<ff::cad::HandleFrameMetaT>();
        hf->isEdge = false;
        hf->anchor = sm::toFbVec3(sm::toEigen(anchorPt));
        hf->normal = sm::toFbVec3(faceNorm);
        hf->bisector = sm::toFbVec3(faceNorm);
        hf->isConcave = false;
        hf->outerAngleDeg = 0.0;
        hf->surfaceKind = sKind;
        hf->radiusM = sm::cleanZero(sRad);
        resp.handleFrame = std::move(hf);
        populateResponseMetaLocked(resp, "QueryHandleFrame (face)");
        return true;
    }

    if (opCode == ff::cad::CadOpCode::InterferenceCheck) {
        handled = true;
        resp.cadmBytes.clear();
        resp.chainHash = chainHash_;
        resp.interfering = false;
        resp.overlapVolumeM3 = 0.0;
        resp.interferencePairs.clear();
        if (bodies_.size() < 2) {
            populateResponseMetaLocked(resp, "Need >= 2 bodies for InterferenceCheck");
            return true;
        }
        std::vector<Eigen::AlignedBox3d> boxes(bodies_.size());
        std::vector<bool> hasBox(bodies_.size(), false);
        for (size_t i = 0; i < bodies_.size(); ++i) {
            hasBox[i] = sm::brepBoundingBox(bodies_[i].brep.get(), boxes[i]) && !boxes[i].isEmpty();
        }
        bool anyInterf = false;
        double totalOverlap = 0.0;
        for (size_t i = 0; i < bodies_.size(); ++i) {
            for (size_t j = i + 1; j < bodies_.size(); ++j) {
                if (hasBox[i] && hasBox[j]) {
                    const double tolI = sm::computeModelTol(bodies_[i].brep.get());
                    const double tolJ = sm::computeModelTol(bodies_[j].brep.get());
                    const double pad = std::max(tolI, tolJ) * 10.0;
                    const Eigen::Vector3d padVec(pad, pad, pad);
                    const Eigen::AlignedBox3d expandedI(boxes[i].min() - padVec, boxes[i].max() + padVec);
                    if (!expandedI.intersects(boxes[j])) {
                        continue;
                    }
                }
                int rel = 0;
                double dist = 0.0;
                const SmApiStatus relSt = ff::seh::guardStatus([&] {
                    return SmApiBrepRelationship(bodies_[i].brep.get(), bodies_[j].brep.get(), rel, dist);
                });
                if (relSt != SM_SUCCESS) {
                    continue;
                }
                double overlapVol = 0.0;
                if (rel == 2 || rel == 3 || rel == 4) {
                    auto cA = sm::cloneBrep(bodies_[i].brep.get());
                    auto cB = sm::cloneBrep(bodies_[j].brep.get());
                    if (cA && cB) {
                        SmBrep* isect = nullptr;
                        const SmApiStatus iSt = ff::seh::guardStatus([&] {
                            return SmApiBooleanIntersection(cA.get(), cB.get(), isect);
                        });
                        if (iSt == SM_SUCCESS && isect) {
                            cB.release();
                            std::unique_ptr<SmBrep> isectOwner;
                            if (isect == cA.get()) {
                                isectOwner = std::move(cA);
                            } else {
                                isectOwner.reset(isect);
                            }
                            const auto d = sm::computeBrepDiag(isectOwner.get(), true, 0);
                            overlapVol = d.volumeM3;
                        }
                    }
                    anyInterf = true;
                    if (overlapVol > sm::kZeroEps) {
                        totalOverlap += overlapVol;
                    }
                }
                auto pair = std::make_unique<ff::cad::InterferencePairMetaT>();
                pair->bodyA = bodies_[i].bodyId;
                pair->bodyB = bodies_[j].bodyId;
                pair->relationship = rel;
                pair->distanceM = sm::cleanZero(dist);
                pair->overlapVolumeM3 = sm::cleanZero(overlapVol);
                resp.interferencePairs.push_back(std::move(pair));
            }
        }
        resp.interfering = anyInterf;
        resp.overlapVolumeM3 = sm::cleanZero(totalOverlap);
        populateResponseMetaLocked(resp, "SMLib InterferenceCheck", false, 0, true);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::ExactMeasure) {
        handled = true;
        if (bodies_.empty()) {
            err = "No active SMLib B-Rep solid to measure.";
            return false;
        }
        double distM = 0.0;
        std::string desc = "ExactMeasure";
        const uint32_t idA = params.bodyA;
        const uint32_t idB = params.bodyB;
        if (bodies_.size() >= 2 && (idB != 0 || idA != 0 || !params.hasPoint)) {
            BodyEntry* bA = findBodyLocked(idA);
            BodyEntry* bB = (idB != 0) ? findBodyLocked(idB) : (bodies_.size() >= 2 ? &bodies_[1] : nullptr);
            if (!bA) bA = &bodies_[0];
            if (!bB || bB == bA) bB = (bodies_.size() >= 2 && &bodies_[0] == bA) ? &bodies_[1] : &bodies_[0];
            SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiBrepDistance(bA->brep.get(), bB->brep.get(), distM);
            });
            if (st != SM_SUCCESS) {
                err = "SmApiBrepDistance failed (" + sm::statusToString(st) + ")";
                return false;
            }
            desc = "SmApiBrepDistance(" + bA->name + "," + bB->name + ")";
        } else {
            const Eigen::Vector3d pt = sm::optFbVec3(params.point, params.hasPoint, Eigen::Vector3d::Zero());
            SmPoint3d closest(0, 0, 0);
            BodyEntry* target = resolveTargetBodyLocked(params);
            if (!target || !target->brep) {
                err = "ExactMeasure: requested bodyId not found.";
                return false;
            }
            SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiBrepClosestPoint(target->brep.get(), sm::toSmPoint(pt), closest, distM);
            });
            if (st != SM_SUCCESS) {
                err = "SmApiBrepClosestPoint failed (" + sm::statusToString(st) + ")";
                return false;
            }
            desc = "SmApiBrepClosestPoint";
        }
        resp.hasExactDistance = true;
        resp.exactDistanceM = sm::cleanZero(distM);
        resp.cadmBytes.clear();
        resp.chainHash = chainHash_;
        populateResponseMetaLocked(resp, desc);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::ExportCad) {
        handled = true;
        if (params.path.empty()) {
            err = "ExportCad requires 'path'.";
            return false;
        }
        const std::string ext = ff::lowerExt(params.path);
        const bool hasPolyFallback = (ext == "stl") && (!polyStlShells_.empty() || lastMesh_.indices.size() >= 3 || !activeStlPath_.empty());
        if (bodies_.empty() && !hasPolyFallback) {
            err = "No active SMLib B-Rep solid to export.";
            return false;
        }
        if (ext == "stl") {
            namespace fs = std::filesystem;
            const fs::path stlFs = ff::pathFromUtf8(params.path);
            const fs::path parentFs = stlFs.parent_path();
            const std::string p1 = ff::lowerStr(ff::pathToUtf8(parentFs.filename()));
            const std::string p2 = ff::lowerStr(ff::pathToUtf8(parentFs.parent_path().filename()));
            const bool isCaseTriSurface = (p1 == "trisurface" && p2 == "constant");
            const fs::path sigFs = parentFs.parent_path().parent_path() / "freeFOAM" / "cache" / "meshingStlSig.txt";
            if (isCaseTriSurface && !params.stlSigHex.empty()) {
                std::error_code ec;
                if (fs::is_regular_file(stlFs, ec) && fs::file_size(stlFs, ec) > 0 && fs::is_regular_file(sigFs, ec)) {
                    std::ifstream sifs(sigFs);
                    std::string sigTxt((std::istreambuf_iterator<char>(sifs)), std::istreambuf_iterator<char>());
                    if (sigTxt.find(params.stlSigHex) != std::string::npos) {
                        resp.cadmBytes.clear();
                        resp.chainHash = chainHash_;
                        populateResponseMetaLocked(resp, "STL unchanged (sig=" + params.stlSigHex + ") -> " + ff::filenameOnly(params.path));
                        return true;
                    }
                }
            }
            std::error_code dirEc;
            if (stlFs.has_parent_path()) fs::create_directories(stlFs.parent_path(), dirEc);
            size_t triCount = 0;
            const double angleDeg = params.hasAngleDeg && params.angleDeg > 0.0 ? params.angleDeg : 3.0;
            if (bodies_.empty()) {
                if (lastMesh_.indices.size() < 3 && polyStlShells_.empty() && (!activeStlPaths_.empty() || !activeStlPath_.empty())) {
                    const std::vector<std::string> srcPaths = !activeStlPaths_.empty()
                        ? activeStlPaths_
                        : std::vector<std::string>{activeStlPath_};
                    std::vector<std::string> dummyPatches;
                    StlDiagnostics dummyDiag;
                    if (!loadStlFilesToCadm(
                            srcPaths, activeStlScale_, activeStlFeatureAngleDeg_,
                            activeStlKeepSolids_, activeStlOriginMode_,
                            lastMesh_, dummyPatches, dummyDiag, err)) {
                        return false;
                    }
                }
                std::ofstream ofs(stlFs, std::ios::binary | std::ios::trunc);
                if (!ofs.is_open()) {
                    err = "Failed to open STL output path: " + params.path;
                    return false;
                }
                auto writeTri = [&](const Eigen::Vector3d& p0, const Eigen::Vector3d& p1, const Eigen::Vector3d& p2) {
                    const Eigen::Vector3d cross = (p1 - p0).cross(p2 - p0);
                    const double cl = cross.norm();
                    const Eigen::Vector3d n = (std::isfinite(cl) && cl > sm::kZeroEps)
                        ? Eigen::Vector3d(cross / cl)
                        : Eigen::Vector3d(Eigen::Vector3d::UnitZ());
                    ofs << "  facet normal " << ff::formatCleanDouble(n.x()) << ' '
                        << ff::formatCleanDouble(n.y()) << ' ' << ff::formatCleanDouble(n.z()) << "\n"
                        << "    outer loop\n"
                        << "      vertex " << ff::formatCleanDouble(p0.x()) << ' '
                        << ff::formatCleanDouble(p0.y()) << ' ' << ff::formatCleanDouble(p0.z()) << "\n"
                        << "      vertex " << ff::formatCleanDouble(p1.x()) << ' '
                        << ff::formatCleanDouble(p1.y()) << ' ' << ff::formatCleanDouble(p1.z()) << "\n"
                        << "      vertex " << ff::formatCleanDouble(p2.x()) << ' '
                        << ff::formatCleanDouble(p2.y()) << ' ' << ff::formatCleanDouble(p2.z()) << "\n"
                        << "    endloop\n"
                        << "  endfacet\n";
                    ++triCount;
                };
                auto writeMeshTriByIdx = [&](size_t t) {
                    const uint32_t i0 = lastMesh_.indices[t * 3];
                    const uint32_t i1 = lastMesh_.indices[t * 3 + 1];
                    const uint32_t i2 = lastMesh_.indices[t * 3 + 2];
                    if (static_cast<size_t>(std::max({i0, i1, i2})) * 3 + 2 >= lastMesh_.positions.size()) return;
                    const Eigen::Vector3d p0(lastMesh_.positions[i0 * 3], lastMesh_.positions[i0 * 3 + 1], lastMesh_.positions[i0 * 3 + 2]);
                    const Eigen::Vector3d p1(lastMesh_.positions[i1 * 3], lastMesh_.positions[i1 * 3 + 1], lastMesh_.positions[i1 * 3 + 2]);
                    const Eigen::Vector3d p2(lastMesh_.positions[i2 * 3], lastMesh_.positions[i2 * 3 + 1], lastMesh_.positions[i2 * 3 + 2]);
                    writeTri(p0, p1, p2);
                };
                const auto patchGroups = ff::modeling::parsePatchSpec(params.label);
                const size_t nMeshTris = lastMesh_.indices.size() / 3;
                if (!patchGroups.empty() && nMeshTris > 0 && lastMesh_.triFaceIds.size() == nMeshTris) {
                    std::unordered_map<uint32_t, std::vector<size_t>> faceTris;
                    faceTris.reserve(lastMesh_.numFaces);
                    for (size_t t = 0; t < nMeshTris; ++t) {
                        faceTris[lastMesh_.triFaceIds[t]].push_back(t);
                    }
                    std::unordered_set<uint32_t> assigned;
                    for (const auto& g : patchGroups) {
                        ofs << "solid " << g.name << "\n";
                        for (uint32_t fid : g.faceIds) {
                            assigned.insert(fid);
                            auto it = faceTris.find(fid);
                            if (it == faceTris.end()) continue;
                            for (size_t t : it->second) {
                                writeMeshTriByIdx(t);
                            }
                        }
                        ofs << "endsolid " << g.name << "\n";
                    }
                    bool wroteWallHeader = false;
                    for (size_t t = 0; t < nMeshTris; ++t) {
                        if (assigned.count(lastMesh_.triFaceIds[t])) continue;
                        if (!wroteWallHeader) {
                            ofs << "solid wall\n";
                            wroteWallHeader = true;
                        }
                        writeMeshTriByIdx(t);
                    }
                    if (wroteWallHeader) {
                        ofs << "endsolid wall\n";
                    }
                } else {
                    const std::string solidName = ff::modeling::sanitizeSolidName(params.label);
                    ofs << "solid " << solidName << "\n";
                    if (!polyStlShells_.empty()) {
                        std::vector<ff::modeling::TessTriOut> tris;
                        for (const auto& sh : polyStlShells_) {
                            if (!sh) continue;
                            SmTArray<SmPolyFace*> pfaces;
                            sh->GetPolyFaces(pfaces);
                            for (ULONG i = 0; i < pfaces.GetSize(); ++i) {
                                SmPolyFace* pf = pfaces[i];
                                if (!pf) continue;
                                tris.clear();
                                ff::modeling::triangulatePolyFaceToTris(pf, pf->GetOriginalFace(), tris);
                                for (const auto& tOut : tris) {
                                    writeTri(tOut.p[0], tOut.p[1], tOut.p[2]);
                                }
                            }
                        }
                    } else {
                        for (size_t t = 0; t < nMeshTris; ++t) {
                            writeMeshTriByIdx(t);
                        }
                    }
                    ofs << "endsolid " << solidName << "\n";
                }
                ofs.flush();
                if (!ofs.good() || triCount == 0) {
                    err = triCount == 0 ? "STL mesh produced 0 triangles" : ("Failed writing STL: " + params.path);
                    return false;
                }
            } else {
                if (!exportNamedStlLocked(params.path, angleDeg, params.label, params.faceIds, triCount, err)) {
                    return false;
                }
            }
            if (isCaseTriSurface && !params.stlSigHex.empty()) {
                std::error_code ec;
                fs::create_directories(sigFs.parent_path(), ec);
                std::ofstream sofs(sigFs, std::ios::binary | std::ios::trunc);
                if (sofs) sofs << "stlSig = \"" << params.stlSigHex << "\"\n";
            }
            resp.cadmBytes.clear();
            resp.chainHash = chainHash_;
            populateResponseMetaLocked(
                resp,
                bodies_.empty()
                    ? ("Exported poly STL (" + std::to_string(triCount) + " tris) -> " + ff::filenameOnly(params.path))
                    : ("Exported SMLib STL (" + ff::formatCleanDouble(angleDeg) + " deg, "
                        + std::to_string(triCount) + " tris) -> " + ff::filenameOnly(params.path))
            );
            return true;
        }
        if (ext == "usd" || ext == "usda" || ext == "usdc") {
            std::vector<SmBrep*> ptrs;
            std::vector<std::unique_ptr<SmBrep>> clones;
            for (const auto& b : bodies_) {
                if (auto c = sm::cloneBrep(b.brep.get())) {
                    ptrs.push_back(c.get());
                    clones.push_back(std::move(c));
                }
            }
            const SmStatus expSt = ff::seh::guardStatus<SmStatus>([&] {
                return SmApiUsdExportBreps(params.path.c_str(), ptrs, TRUE, FALSE);
            });
            if (expSt != SM_SUCCESS) {
                err = "SmApiUsdExportBreps failed for " + params.path;
                return false;
            }
        } else {
            if (!writePartSmbFileLocked(params.path)) {
                err = "SmBrepData::WritePartToFile failed for " + params.path;
                return false;
            }
        }
        resp.cadmBytes.clear();
        resp.chainHash = chainHash_;
        populateResponseMetaLocked(resp, "Exported CAD -> " + ff::filenameOnly(params.path));
        return true;
    }

    return true;
}

void SmlibSession::Impl::applyOutcomeToResponse(const OpOutcome& outcome, ff::cad::CadRpcResponseT& resp) const {
    resp.clampedLimit = outcome.clampedLimit;
    resp.hasClampedValue = outcome.hasClampedValue;
    resp.clampedValue = outcome.clampedValue;
    if (outcome.sectionCurveCount > 0) resp.sectionCurveCount = outcome.sectionCurveCount;
    if (outcome.offsetCurveCount > 0) resp.offsetCurveCount = outcome.offsetCurveCount;
    if (outcome.filletCurveCount > 0) resp.filletCurveCount = outcome.filletCurveCount;
    if (outcome.filletedCorners > 0) resp.filletedCorners = outcome.filletedCorners;
    if (outcome.boolean2dFaces > 0) resp.boolean2dFaces = outcome.boolean2dFaces;
    if (outcome.createdSurfaceBodyId > 0) resp.createdSurfaceBodyId = outcome.createdSurfaceBodyId;
    if (!outcome.polylines2d.empty()) {
        resp.polylines2d.clear();
        resp.polylines2d.reserve(outcome.polylines2d.size());
        for (const auto& poly : outcome.polylines2d) {
            auto pl = std::make_unique<ff::cad::Polyline2dT>();
            pl->points.reserve(poly.size());
            for (const auto& pt : poly) {
                pl->points.emplace_back(sm::cleanZero(pt[0]), sm::cleanZero(pt[1]));
            }
            resp.polylines2d.push_back(std::move(pl));
        }
    }
    if (!outcome.intersectionPoints2d.empty()) {
        resp.intersectionPoints2d.clear();
        resp.intersectionPoints2d.reserve(outcome.intersectionPoints2d.size());
        for (const auto& pt : outcome.intersectionPoints2d) {
            resp.intersectionPoints2d.emplace_back(sm::cleanZero(pt[0]), sm::cleanZero(pt[1]));
        }
    }
}

void SmlibSession::Impl::exportSessionCurves2dLocked(
    const PlaneFrame& pf,
    std::vector<std::vector<std::array<double, 2>>>& outPolys
) const {
    outPolys.clear();
    outPolys.reserve(curves_.size());
    for (const auto& ce : curves_) {
        if (!ce.curve) continue;
        auto poly = sm::sampleCurveToPlane2d(ce.curve.get(), pf.origin, pf.xAxis, pf.yAxis, 32);
        outPolys.push_back(std::move(poly));
    }
}

void SmlibSession::Impl::exportSessionCurves2dToRespLocked(
    const PlaneFrame& pf,
    ff::cad::CadRpcResponseT& resp
) const {
    std::vector<std::vector<std::array<double, 2>>> polys;
    exportSessionCurves2dLocked(pf, polys);
    resp.polylines2d.clear();
    resp.polylines2d.reserve(polys.size());
    for (const auto& poly : polys) {
        auto pl = std::make_unique<ff::cad::Polyline2dT>();
        pl->points.reserve(poly.size());
        for (const auto& pt : poly) {
            pl->points.emplace_back(sm::cleanZero(pt[0]), sm::cleanZero(pt[1]));
        }
        resp.polylines2d.push_back(std::move(pl));
    }
}

void SmlibSession::Impl::replaceActiveGroupCurvesLocked(
    uint32_t groupId,
    const std::string& label,
    std::vector<std::unique_ptr<SmCurve>>&& newCurves
) {
    uint32_t effGroup = groupId;
    if (effGroup == 0) {
        effGroup = curves_.empty() ? 1u : curves_.back().groupId;
    }
    curves_.erase(
        std::remove_if(curves_.begin(), curves_.end(), [&](const CurveEntry& ce) {
            return ce.groupId == effGroup;
        }),
        curves_.end()
    );
    const std::string effLabel = label.empty() ? "SketchCurve" : label;
    for (auto& c : newCurves) {
        if (!c) continue;
        CurveEntry ce;
        ce.curveId = nextCurveId_++;
        ce.groupId = effGroup;
        ce.label = effLabel;
        ce.curve = std::move(c);
        curves_.push_back(std::move(ce));
    }
}

void SmlibSession::Impl::populateResponseMetaLocked(
    ff::cad::CadRpcResponseT& resp,
    const std::string& note,
    bool hasOpenOverride,
    ULONG openOverride,
    bool includeMass
) const {
    resp.note = note;
    resp.bodies.clear();
    resp.curves.clear();
    resp.canUndo = false;
    resp.canRedo = false;

    if (bodies_.empty() && curves_.empty()) {
        resp.isSolid = false;
        resp.faceCount = 0;
        resp.edgeCount = 0;
        resp.openEdgeCount = 0;
        resp.solidCount = 0;
        resp.voidCount = 0;
        resp.volumeM3 = 0.0;
        resp.areaM2 = 0.0;
        resp.centroid = sm::toFbVec3(Eigen::Vector3d::Zero());
        resp.bboxMin = sm::toFbVec3(Eigen::Vector3d::Zero());
        resp.bboxMax = sm::toFbVec3(Eigen::Vector3d::Zero());
        resp.curveCount = 0;
        resp.curvesClosed = false;
        return;
    }

    bool allSolid = true;
    ULONG totalFaces = 0, totalEdges = 0, totalOpen = 0;
    long totalSolids = 0, totalVoids = 0;
    double totalVol = 0.0, totalArea = 0.0;
    Eigen::Vector3d weightedCentroid = Eigen::Vector3d::Zero();
    Eigen::AlignedBox3d globalBox;

    resp.bodies.reserve(bodies_.size());
    for (size_t i = 0; i < bodies_.size(); ++i) {
        const auto& b = bodies_[i];
        const bool applyOverride = hasOpenOverride && bodies_.size() == 1;
        sm::BrepDiag d;
        const bool diagValid = !applyOverride && b.cachedDiag && b.cachedDiag->valid && b.cachedDiag->revision == b.revision;
        if (diagValid && (!includeMass || b.cachedDiag->hasMass)) {
            d = b.cachedDiag->diag;
        } else if (includeMass) {
            d = sm::computeBrepDiag(b.brep.get(), applyOverride, openOverride, 1e-4);
            if (!applyOverride) {
                auto cd = std::make_shared<CachedBodyDiag>();
                cd->valid = true;
                cd->revision = b.revision;
                cd->hasMass = true;
                cd->diag = d;
                b.cachedDiag = std::move(cd);
            }
        } else {
            d = sm::computeBrepTopologyDiag(b.brep.get(), applyOverride, openOverride);
            if (!applyOverride) {
                auto cd = std::make_shared<CachedBodyDiag>();
                cd->valid = true;
                cd->revision = b.revision;
                cd->hasMass = false;
                cd->diag = d;
                b.cachedDiag = std::move(cd);
            }
        }
        allSolid = allSolid && d.isSolid;
        totalFaces += d.faceCount;
        totalEdges += d.edgeCount;
        totalOpen += d.openEdgeCount;
        totalSolids += std::max<long>(d.solidCount, d.isSolid ? 1L : 0L);
        totalVoids += d.voidCount;
        totalVol += d.volumeM3;
        totalArea += d.areaM2;
        weightedCentroid += d.centroid * std::max(d.volumeM3, sm::kZeroEps);
        globalBox.extend(d.bbox);

        auto bm = std::make_unique<ff::cad::BodyMetaT>();
        bm->bodyId = b.bodyId;
        bm->name = b.name;
        bm->role = b.role;
        bm->isSolid = d.isSolid;
        bm->faceCount = static_cast<uint32_t>(d.faceCount);
        bm->edgeCount = static_cast<uint32_t>(d.edgeCount);
        bm->openEdgeCount = static_cast<uint32_t>(d.openEdgeCount);
        bm->volumeM3 = d.volumeM3;
        bm->areaM2 = d.areaM2;
        bm->firstFaceId = b.firstFaceId;
        bm->lastFaceId = b.lastFaceId;
        resp.bodies.push_back(std::move(bm));
    }

    if (hasOpenOverride && bodies_.size() > 1) {
        totalOpen = openOverride;
    }
    const Eigen::Vector3d ctr = (totalVol > sm::kZeroEps)
        ? Eigen::Vector3d(weightedCentroid / totalVol)
        : Eigen::Vector3d(globalBox.center());

    resp.curves.reserve(curves_.size());
    for (const auto& ce : curves_) {
        if (!ce.curve) continue;
        totalEdges += 1;
        SmPoint3d p0(0, 0, 0), p1(0, 0, 0);
        ce.curve->GetEnds(p0, p1);
        globalBox.extend(sm::toEigen(p0));
        globalBox.extend(sm::toEigen(p1));
        const SmExtent1d ivl = ce.curve->GetNaturalInterval();
        SmPoint3d pm(0, 0, 0);
        if (ce.curve->EvaluatePoint(0.5 * (ivl.GetMin() + ivl.GetMax()), pm) == SM_SUCCESS) {
            globalBox.extend(sm::toEigen(pm));
        }
        auto cm = std::make_unique<ff::cad::CurveMetaT>();
        cm->curveId = ce.curveId;
        cm->groupId = ce.groupId;
        cm->label = ce.label;
        resp.curves.push_back(std::move(cm));
    }
    if (bodies_.empty()) {
        allSolid = false;
    }

    resp.isSolid = allSolid;
    resp.faceCount = static_cast<uint32_t>(totalFaces);
    resp.edgeCount = static_cast<uint32_t>(totalEdges);
    resp.openEdgeCount = static_cast<uint32_t>(totalOpen);
    resp.solidCount = static_cast<uint32_t>(std::max<long>(0, totalSolids));
    resp.voidCount = static_cast<uint32_t>(std::max<long>(0, totalVoids));
    resp.volumeM3 = sm::cleanZero(totalVol);
    resp.areaM2 = sm::cleanZero(totalArea);
    resp.centroid = sm::toFbVec3(ctr);
    resp.bboxMin = sm::toFbVec3(globalBox.isEmpty() ? Eigen::Vector3d::Zero() : Eigen::Vector3d(globalBox.min()));
    resp.bboxMax = sm::toFbVec3(globalBox.isEmpty() ? Eigen::Vector3d::Zero() : Eigen::Vector3d(globalBox.max()));
    resp.curveCount = static_cast<uint32_t>(curves_.size());
    resp.curvesClosed = areCurvesClosedLocked();
}

bool SmlibSession::Impl::rebuildCadmLocked(std::vector<uint8_t>& outCadm, std::string& err) {
    if (bodies_.empty() && curves_.empty()) {
        err = "No active B-Rep or sketch curves to tessellate";
        return false;
    }

    CadmMeshData mesh;
    mesh.chunkId = 1;
    uint32_t globalNextFid = 1;

    for (auto& entry : bodies_) {
        if (!entry.brep) continue;

        SmTArray<SmFace*> brepFaces;
        SmApiGetFaces(entry.brep.get(), brepFaces);
        const ULONG nBrepFaces = brepFaces.GetSize();

        const bool cacheHit = entry.cachedTess
            && entry.cachedTess->valid
            && entry.cachedTess->revision == entry.revision
            && std::abs(entry.cachedTess->tessAngleDeg - tessAngleDeg_) < 1e-9;

        std::shared_ptr<const CachedBodyTess> tessPtr = entry.cachedTess;
        if (!cacheHit) {
            auto newCache = std::make_shared<CachedBodyTess>();
            auto& cache = *newCache;
            cache.revision = entry.revision;
            cache.tessAngleDeg = tessAngleDeg_;

            const SmTessellationParams params = ff::modeling::makeAdaptiveTessParams(
                entry.brep.get(), tessAngleDeg_, 5e-4
            );
            SmPolyBrep* rawPoly = nullptr;
            SmTArray<SmTessellationFailure> failures;
            SmTessellationReport report;
            SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiTessellate(entry.brep.get(), rawPoly, params, FALSE, &failures, &report);
            });
            if (st != SM_SUCCESS || !rawPoly) {
                rawPoly = nullptr;
                failures.RemoveAll();
                report = SmTessellationReport{};
                st = ff::seh::guardStatus([&] {
                    return SmApiTessellate(entry.brep.get(), rawPoly, params, TRUE, &failures, &report);
                });
            }
            ff::modeling::logTessReport(entry.name, report);
            if (st != SM_SUCCESS || !rawPoly) {
                err = "SmApiTessellate failed for body '" + entry.name + "' (" + sm::statusToString(st) + ")";
                return false;
            }
            std::unique_ptr<SmPolyBrep> poly(rawPoly);

            std::unordered_map<const SmFace*, uint32_t> localFaceMap;
            localFaceMap.reserve(nBrepFaces);
            for (ULONG i = 0; i < nBrepFaces; ++i) {
                localFaceMap[brepFaces[i]] = static_cast<uint32_t>(i);
            }
            uint32_t nextLocalFid = static_cast<uint32_t>(nBrepFaces);

            SmTArray<SmPolyFace*> pfaces;
            poly->GetPolyFaces(pfaces);
            Eigen::AlignedBox3d bodyBb;
            double bodyExtent = 1.0;
            if (sm::brepBoundingBox(entry.brep.get(), bodyBb) && !bodyBb.isEmpty()) {
                bodyExtent = std::max(bodyBb.diagonal().norm(), 1e-6);
            }
            const double invPosQuant = 1.0 / (bodyExtent * 1e-6);
            struct PosNormKey {
                uint32_t lfid;
                int64_t px;
                int64_t py;
                int64_t pz;
                int16_t nx;
                int16_t ny;
                int16_t nz;
                bool operator==(const PosNormKey& o) const noexcept {
                    return lfid == o.lfid && px == o.px && py == o.py && pz == o.pz &&
                           nx == o.nx && ny == o.ny && nz == o.nz;
                }
            };
            struct PosNormKeyHash {
                size_t operator()(const PosNormKey& k) const noexcept {
                    size_t h = static_cast<size_t>(k.lfid) * 2654435761u;
                    h ^= static_cast<size_t>(static_cast<uint64_t>(k.px) * 73856093ULL);
                    h ^= static_cast<size_t>(static_cast<uint64_t>(k.py) * 19349663ULL);
                    h ^= static_cast<size_t>(static_cast<uint64_t>(k.pz) * 83492791ULL);
                    h ^= static_cast<size_t>(static_cast<uint16_t>(k.nx)) * 40503u;
                    h ^= static_cast<size_t>(static_cast<uint16_t>(k.ny)) * 12289u;
                    h ^= static_cast<size_t>(static_cast<uint16_t>(k.nz)) * 49157u;
                    return h;
                }
            };
            std::unordered_map<PosNormKey, uint32_t, PosNormKeyHash> vertDedup;
            vertDedup.reserve(static_cast<size_t>(pfaces.GetSize()) * 2u + 16u);
            cache.positions.reserve(static_cast<size_t>(pfaces.GetSize()) * 6u);
            cache.normals.reserve(static_cast<size_t>(pfaces.GetSize()) * 6u);
            cache.indices.reserve(static_cast<size_t>(pfaces.GetSize()) * 3u);
            cache.triLocalFaceIds.reserve(static_cast<size_t>(pfaces.GetSize()));

            std::vector<ff::modeling::TessTriOut> tris;
            for (ULONG i = 0; i < pfaces.GetSize(); ++i) {
                SmPolyFace* pf = pfaces[i];
                if (!pf) continue;
                const SmFace* orig = pf->GetOriginalFace();
                uint32_t lfid = 0;
                if (orig) {
                    auto it = localFaceMap.find(orig);
                    if (it != localFaceMap.end()) {
                        lfid = it->second;
                    } else {
                        lfid = nextLocalFid++;
                        localFaceMap[orig] = lfid;
                    }
                }
                tris.clear();
                ff::modeling::triangulatePolyFaceToTris(pf, orig, tris);
                for (const auto& tri : tris) {
                    for (int k = 0; k < 3; ++k) {
                        const double px = tri.p[k].x();
                        const double py = tri.p[k].y();
                        const double pz = tri.p[k].z();
                        const double nx = tri.n[k].x();
                        const double ny = tri.n[k].y();
                        const double nz = tri.n[k].z();
                        const PosNormKey key{
                            lfid,
                            static_cast<int64_t>(std::llround(px * invPosQuant)),
                            static_cast<int64_t>(std::llround(py * invPosQuant)),
                            static_cast<int64_t>(std::llround(pz * invPosQuant)),
                            static_cast<int16_t>(std::llround(std::clamp(nx, -1.0, 1.0) * 1000.0)),
                            static_cast<int16_t>(std::llround(std::clamp(ny, -1.0, 1.0) * 1000.0)),
                            static_cast<int16_t>(std::llround(std::clamp(nz, -1.0, 1.0) * 1000.0)),
                        };
                        auto vit = vertDedup.find(key);
                        if (vit == vertDedup.end()) {
                            const uint32_t newIdx = static_cast<uint32_t>(cache.positions.size() / 3);
                            vertDedup.emplace(key, newIdx);
                            cache.positions.push_back(static_cast<float>(px));
                            cache.positions.push_back(static_cast<float>(py));
                            cache.positions.push_back(static_cast<float>(pz));
                            cache.normals.push_back(static_cast<float>(nx));
                            cache.normals.push_back(static_cast<float>(ny));
                            cache.normals.push_back(static_cast<float>(nz));
                            cache.indices.push_back(newIdx);
                        } else {
                            cache.indices.push_back(vit->second);
                        }
                    }
                    cache.triLocalFaceIds.push_back(lfid);
                }
            }
            cache.localFaceCount = nextLocalFid;

            SmTArray<SmEdge*> brepEdges;
            SmApiGetEdges(entry.brep.get(), brepEdges);
            std::unordered_map<const SmEdge*, uint32_t> localEdgeMap;
            localEdgeMap.reserve(brepEdges.GetSize());
            for (ULONG i = 0; i < brepEdges.GetSize(); ++i) {
                localEdgeMap[brepEdges[i]] = static_cast<uint32_t>(i);
            }
            cache.localEdgeCount = static_cast<uint32_t>(brepEdges.GetSize());

            SmTArray<SmPoint3d> edgePts;
            SmTArray<ULONG> edgeCounts;
            SmTArray<SmEdge*> edges;
            const SmApiStatus tbSt = ff::seh::guardStatus([&] {
                return SmApiTessellateBoundaries(entry.brep.get(), tessAngleDeg_, edgePts, edgeCounts, edges);
            });
            if (tbSt == SM_SUCCESS) {
                ULONG cursor = 0;
                for (ULONG e = 0; e < edgeCounts.GetSize(); ++e) {
                    const ULONG cnt = edgeCounts[e];
                    uint32_t localEid = UINT32_MAX;
                    if (e < edges.GetSize() && edges[e]) {
                        auto eit = localEdgeMap.find(edges[e]);
                        if (eit != localEdgeMap.end()) {
                            localEid = eit->second;
                        }
                    }
                    if (cnt >= 2 && cursor + cnt <= edgePts.GetSize()) {
                        const uint32_t startV = static_cast<uint32_t>(cache.positions.size() / 3);
                        for (ULONG k = 0; k < cnt; ++k) {
                            const auto& p = edgePts[cursor + k];
                            cache.positions.push_back(static_cast<float>(p.x));
                            cache.positions.push_back(static_cast<float>(p.y));
                            cache.positions.push_back(static_cast<float>(p.z));
                            cache.normals.push_back(0.0f);
                            cache.normals.push_back(0.0f);
                            cache.normals.push_back(1.0f);
                        }
                        for (ULONG k = 0; k + 1 < cnt; ++k) {
                            cache.edgeIndices.push_back(startV + static_cast<uint32_t>(k));
                            cache.edgeIndices.push_back(startV + static_cast<uint32_t>(k + 1));
                            cache.edgeLocalIds.push_back(localEid);
                        }
                    }
                    cursor += cnt;
                }
            }
            cache.valid = true;
            entry.cachedTess = newCache;
            tessPtr = std::move(newCache);
        }
        const auto& cache = *tessPtr;

        entry.firstFaceId = globalNextFid;
        const uint32_t faceCountForBody = std::max<uint32_t>(cache.localFaceCount, static_cast<uint32_t>(nBrepFaces));
        globalNextFid += faceCountForBody;
        entry.lastFaceId = (globalNextFid > entry.firstFaceId) ? (globalNextFid - 1) : entry.firstFaceId;

        if (mesh.faceTags.size() < globalNextFid - 1) {
            mesh.faceTags.resize(globalNextFid - 1, 0ULL);
        }
        for (ULONG i = 0; i < nBrepFaces; ++i) {
            mesh.faceTags[entry.firstFaceId - 1 + i] = readFaceTag(brepFaces[i]);
        }

        const uint32_t vBase = mesh.numVerts();
        mesh.positions.insert(mesh.positions.end(), cache.positions.begin(), cache.positions.end());
        mesh.normals.insert(mesh.normals.end(), cache.normals.begin(), cache.normals.end());
        mesh.indices.reserve(mesh.indices.size() + cache.indices.size());
        for (uint32_t id : cache.indices) {
            mesh.indices.push_back(vBase + id);
        }
        mesh.triFaceIds.reserve(mesh.triFaceIds.size() + cache.triLocalFaceIds.size());
        for (uint32_t lfid : cache.triLocalFaceIds) {
            mesh.triFaceIds.push_back(entry.firstFaceId + lfid);
        }
        mesh.edgeIndices.reserve(mesh.edgeIndices.size() + cache.edgeIndices.size());
        for (uint32_t id : cache.edgeIndices) {
            mesh.edgeIndices.push_back(vBase + id);
        }
        mesh.edgeIds.reserve(mesh.edgeIds.size() + cache.edgeLocalIds.size());
        for (uint32_t leid : cache.edgeLocalIds) {
            mesh.edgeIds.push_back((leid == UINT32_MAX) ? 0u : (entry.firstEdgeId + leid));
        }
    }

    for (const auto& ce : curves_) {
        if (!ce.curve) continue;
        const SmExtent1d ivl = ce.curve->GetNaturalInterval();
        const int nSeg = ce.curve->IsKindOf(SmLine_TYPE) ? 1 : 32;
        const uint32_t startV = mesh.numVerts();
        uint32_t addedV = 0;
        for (int k = 0; k <= nSeg; ++k) {
            const double t = ivl.GetMin() + (ivl.GetMax() - ivl.GetMin()) * (static_cast<double>(k) / nSeg);
            SmPoint3d p(0, 0, 0);
            if (ce.curve->EvaluatePoint(t, p) == SM_SUCCESS) {
                mesh.positions.push_back(static_cast<float>(p.x));
                mesh.positions.push_back(static_cast<float>(p.y));
                mesh.positions.push_back(static_cast<float>(p.z));
                mesh.normals.push_back(0.0f);
                mesh.normals.push_back(0.0f);
                mesh.normals.push_back(1.0f);
                ++addedV;
            }
        }
        for (uint32_t k = 0; k + 1 < addedV; ++k) {
            mesh.edgeIndices.push_back(startV + k);
            mesh.edgeIndices.push_back(startV + k + 1);
            mesh.edgeIds.push_back(0u);
        }
    }

    mesh.numFaces = (globalNextFid > 1) ? (globalNextFid - 1) : 0;
    if (mesh.faceTags.size() < mesh.numFaces) {
        mesh.faceTags.resize(mesh.numFaces, 0ULL);
    }
    mesh.recomputeBbox();
    lastMesh_ = std::move(mesh);
    currentCadm_ = lastMesh_.encodeCadmV1();
    outCadm = currentCadm_;
    return true;
}

}
