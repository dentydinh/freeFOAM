#pragma once

#include "smlibSessionImpl.hpp"
#include <SmBrepCutting.h>
#include <SmPolyDecimate.h>
#include <unordered_set>

namespace ff::modeling {

inline bool capCoplanarEdgesOnBrep(
    SmBrep* brep,
    const std::vector<SmEdge*>& candidateEdges,
    double tol,
    ULONG& outCapsAdded,
    std::unordered_set<SmFace*>* outNewFaces = nullptr
) {
    outCapsAdded = 0;
    if (!brep || candidateEdges.empty()) return false;
    const SmContext* ctx = brep->GetContext();
    if (!ctx) ctx = SmApiGetOrCreateContext();

    std::unordered_set<SmEdge*> seen;
    std::vector<std::unique_ptr<SmCurve>> ownedCurves;
    SmTArray<SmCurve*> rawCurves;
    for (SmEdge* e : candidateEdges) {
        if (!e || !seen.insert(e).second) continue;
        SmCurve* orig = e->GetCurve();
        if (!orig) continue;
        SmCurve* cp = nullptr;
        if (orig->Copy(*ctx, cp) == SM_SUCCESS && cp) {
            ownedCurves.emplace_back(cp);
            rawCurves.Add(cp);
        }
    }
    if (rawCurves.GetSize() == 0) return false;

    SmTArray<SmFace*> newFaces;
    const double effTol = std::max(sm::computeModelTol(brep), tol);
    const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return brep->CreatePlanarFacesWith3DCurves(nullptr, rawCurves, effTol, newFaces);
    });
    if (st == SM_SUCCESS && newFaces.GetSize() > 0) {
        for (auto& c : ownedCurves) c.release();
        outCapsAdded = newFaces.GetSize();
        if (outNewFaces) {
            for (ULONG i = 0; i < newFaces.GetSize(); ++i) {
                if (newFaces[i]) outNewFaces->insert(newFaces[i]);
            }
        }
        return true;
    }
    return false;
}

inline bool capFaceLoopOnBrep(
    SmBrep* brep,
    const std::vector<SmEdge*>& loopEdges,
    double tol,
    std::unordered_set<SmFace*>* outNewFaces = nullptr
) {
    if (!brep || loopEdges.empty()) return false;
    const SmContext* ctx = brep->GetContext();
    if (!ctx) ctx = SmApiGetOrCreateContext();

    std::vector<std::unique_ptr<SmCurve>> ownedCurves;
    SmTArray<SmCurve*> rawCurves;
    for (SmEdge* e : loopEdges) {
        SmCurve* orig = e ? e->GetCurve() : nullptr;
        if (!orig) continue;
        SmCurve* cp = nullptr;
        if (orig->Copy(*ctx, cp) == SM_SUCCESS && cp) {
            ownedCurves.emplace_back(cp);
            rawCurves.Add(cp);
        }
    }
    if (rawCurves.GetSize() == 0) return false;

    SmFace* newFace = nullptr;
    const double effTol = std::max(sm::computeModelTol(brep), tol);
    const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return brep->CreatePlanarFaceWith3DCurves(nullptr, rawCurves, effTol, newFace);
    });
    if (st == SM_SUCCESS && newFace) {
        for (auto& c : ownedCurves) c.release();
        if (outNewFaces) outNewFaces->insert(newFace);
        return true;
    }
    return false;
}

inline bool splitBrepHalfWithPlane(
    std::unique_ptr<SmBrep>& brep,
    const Eigen::Vector3d& origin,
    const Eigen::Vector3d& removeNormal,
    double tol,
    std::string& err
) {
    if (!brep) return false;
    SmPlaneCutter cutter(sm::toSmPoint(origin), sm::toSmVec(removeNormal));
    SmTemporaryChangeValue<SmBoolean> editGuard(brep->m_bEditingEnabled, TRUE);
    SmBrepCutting cutting(brep.get());
    const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return cutting.DoCut(&cutter, tol, TRUE, nullptr);
    });
    if (st != SM_SUCCESS) {
        err = "SmBrepCutting::DoCut failed (" + sm::statusToString(st) + ")";
        return false;
    }

    std::vector<SmEdge*> capEdges;
    SmTArray<SmEdge*>& cutEdges = cutter.GetCutterEdges();
    for (ULONG i = 0; i < cutEdges.GetSize(); ++i) {
        if (cutEdges[i]) capEdges.push_back(cutEdges[i]);
    }
    SmTArray<SmEdge*> allEdges;
    SmApiGetEdges(brep.get(), allEdges);
    for (ULONG i = 0; i < allEdges.GetSize(); ++i) {
        SmEdge* e = allEdges[i];
        if (!e || e->IsLamina() != TRUE) continue;
        SmCurve* c = e->GetCurve();
        if (!c) continue;
        const SmExtent1d ivl = c->GetNaturalInterval();
        SmPoint3d mp(0, 0, 0);
        if (c->EvaluatePoint(0.5 * (ivl.GetMin() + ivl.GetMax()), mp) == SM_SUCCESS) {
            const double planeDist = std::abs((sm::toEigen(mp) - origin).dot(removeNormal));
            if (planeDist <= std::max(1e-3, tol * 100.0)) {
                capEdges.push_back(e);
            }
        }
    }

    ULONG capsAdded = 0;
    capCoplanarEdgesOnBrep(brep.get(), capEdges, tol, capsAdded);

    ULONG stitched = 0, lamina = 0;
    double maxV = 0.0, maxE = 0.0;
    const double stitchTol = std::max(sm::computeModelTol(brep.get()), tol * 10.0);
    ff::seh::guardStatus([&] {
        return SmApiStitchAdvanced(brep.get(), stitchTol, TRUE, TRUE, TRUE, TRUE, stitched, lamina, maxV, maxE);
    });
    sm::ensureWatertightSolid(brep);

    SmTArray<SmFace*> faces;
    SmApiGetFaces(brep.get(), faces);
    if (faces.GetSize() == 0) {
        err = "SplitBody half produced empty B-Rep.";
        return false;
    }
    return true;
}

struct TessTriOut {
    std::array<Eigen::Vector3d, 3> p;
    std::array<Eigen::Vector3d, 3> n;
};

inline SmTessellationParams makeAdaptiveTessParams(const SmBrep* brep, double angleDeg, double chordFrac) {
    SmTessellationParams params;
    params.dCurveAngleTolDeg = angleDeg;
    params.dSurfaceAngleTolDeg = angleDeg;
    Eigen::AlignedBox3d bb;
    if (brep && sm::brepBoundingBox(brep, bb) && !bb.isEmpty()) {
        const double diag = bb.diagonal().norm();
        if (std::isfinite(diag) && diag > 1e-9 && chordFrac > 0.0) {
            params.dChordHeightTol = std::max(1e-7, diag * chordFrac);
        }
    }
    return params;
}

inline void logTessReport(const std::string& label, const SmTessellationReport& report) {
    if (report.failures.GetSize() > 0 || report.outputManifold == FALSE || report.laminaEdges > 0) {
        std::fprintf(
            stderr,
            "[CAD-TESS] %s: failures=%lu lamina=%lu spine=%lu outManifold=%d hasMesh=%d\n",
            label.c_str(),
            static_cast<unsigned long>(report.failures.GetSize()),
            static_cast<unsigned long>(report.laminaEdges),
            static_cast<unsigned long>(report.spineEdges),
            static_cast<int>(report.outputManifold == TRUE),
            static_cast<int>(report.hasMesh == TRUE)
        );
    }
}

inline bool matchPolyVertexNormal(
    SmPolyVertex* pv,
    const SmTopology* target,
    Eigen::Vector3d& outNorm
) {
    if (!pv || !target) return false;
    SmTArray<SmTopology*>& vFaces = pv->GetFacesRef();
    SmTArray<SmVector3d>& vNorms = pv->GetNormalsRef();
    const ULONG cnt = std::min(vFaces.GetSize(), vNorms.GetSize());
    for (ULONG i = 0; i < cnt; ++i) {
        if (vFaces[i] == target) {
            const Eigen::Vector3d n = sm::toEigen(vNorms[i]);
            const double len = n.norm();
            if (n.allFinite() && len > sm::kZeroEps) {
                outNorm = n / len;
                return true;
            }
        }
    }
    return false;
}

inline Eigen::Vector3d resolvePolyVertexNormal(
    SmPolyVertex* pv,
    const SmPolyFace* triPf,
    const SmPolyFace* parentPf,
    const SmFace* origFace,
    const Eigen::Vector3d& fallbackNorm
) {
    Eigen::Vector3d n;
    if (matchPolyVertexNormal(pv, triPf, n)) return n;
    if (parentPf && parentPf != triPf && matchPolyVertexNormal(pv, parentPf, n)) return n;
    if (origFace && matchPolyVertexNormal(pv, origFace, n)) return n;
    if (pv && origFace) {
        SmTArray<SmTopology*>& vFaces = pv->GetFacesRef();
        SmTArray<SmVector3d>& vNorms = pv->GetNormalsRef();
        const ULONG cnt = std::min(vFaces.GetSize(), vNorms.GetSize());
        for (ULONG i = 0; i < cnt; ++i) {
            SmTopology* ft = vFaces[i];
            if (ft && ft->IsKindOf(SmPolyFace_TYPE)) {
                if (static_cast<const SmPolyFace*>(ft)->GetOriginalFace() == origFace) {
                    const Eigen::Vector3d vn = sm::toEigen(vNorms[i]);
                    const double len = vn.norm();
                    if (vn.allFinite() && len > sm::kZeroEps) {
                        return vn / len;
                    }
                }
            }
        }
    }
    return fallbackNorm;
}

inline void emitSinglePolyTri(
    SmPolyFace* triPf,
    const SmPolyFace* parentPf,
    const SmFace* origFace,
    std::vector<TessTriOut>& outTris
) {
    if (!triPf) return;
    SmPolyLoop* loop = triPf->GetOuterPolyLoop();
    if (!loop) return;
    SmTArray<SmPolyVertex*> pverts;
    loop->GetPolyVertices(pverts);
    SmTArray<SmPoint3d> pts;
    loop->GetPoints(pts);
    const ULONG n = pts.GetSize();
    if (n < 3) return;

    SmBoolean isDegen = FALSE;
    Eigen::Vector3d faceNorm = sm::toEigen(triPf->GetNormal(TRUE, FALSE, &isDegen));
    if (isDegen == TRUE || !faceNorm.allFinite() || faceNorm.norm() < sm::kZeroEps) {
        faceNorm = sm::triangleNormalEigen(pts[0], pts[1], pts[2]);
    } else {
        faceNorm.normalize();
    }

    const bool hasVerts = (pverts.GetSize() == n);
    if (n == 3) {
        TessTriOut tri;
        for (ULONG k = 0; k < 3; ++k) {
            tri.p[k] = sm::toEigen(pts[k]);
            tri.n[k] = hasVerts
                ? resolvePolyVertexNormal(pverts[k], triPf, parentPf, origFace, faceNorm)
                : faceNorm;
        }
        outTris.push_back(tri);
        return;
    }

    const Eigen::Vector3d p0 = sm::toEigen(pts[0]);
    const Eigen::Vector3d n0 = hasVerts
        ? resolvePolyVertexNormal(pverts[0], triPf, parentPf, origFace, faceNorm)
        : faceNorm;
    for (ULONG k = 1; k + 1 < n; ++k) {
        TessTriOut tri;
        tri.p[0] = p0;
        tri.p[1] = sm::toEigen(pts[k]);
        tri.p[2] = sm::toEigen(pts[k + 1]);
        tri.n[0] = n0;
        tri.n[1] = hasVerts
            ? resolvePolyVertexNormal(pverts[k], triPf, parentPf, origFace, faceNorm)
            : faceNorm;
        tri.n[2] = hasVerts
            ? resolvePolyVertexNormal(pverts[k + 1], triPf, parentPf, origFace, faceNorm)
            : faceNorm;
        outTris.push_back(tri);
    }
}

inline void triangulatePolyFaceToTris(
    SmPolyFace* pf,
    const SmFace* origFace,
    std::vector<TessTriOut>& outTris
) {
    if (!pf) return;
    if (pf->IsTriangle() == TRUE) {
        emitSinglePolyTri(pf, pf, origFace, outTris);
        return;
    }

    SmTArray<SmPolyFace*> triFaces;
    SmStatus st = SM_ERR;
    if (pf->IsPlanar() == TRUE) {
        st = ff::seh::guardStatus<SmStatus>([&] { return pf->TriangulatePlanar(triFaces); });
        if (st != SM_SUCCESS || triFaces.GetSize() == 0) {
            triFaces.RemoveAll();
            st = ff::seh::guardStatus<SmStatus>([&] { return pf->TriangulateNonPlanar(triFaces); });
        }
    } else {
        st = ff::seh::guardStatus<SmStatus>([&] { return pf->TriangulateNonPlanar(triFaces); });
        if (st != SM_SUCCESS || triFaces.GetSize() == 0) {
            triFaces.RemoveAll();
            st = ff::seh::guardStatus<SmStatus>([&] { return pf->TriangulatePlanar(triFaces); });
        }
    }

    if (triFaces.GetSize() > 0) {
        bool sawSelf = false;
        for (ULONG i = 0; i < triFaces.GetSize(); ++i) {
            SmPolyFace* tf = triFaces[i];
            if (!tf) continue;
            if (tf == pf) sawSelf = true;
            emitSinglePolyTri(tf, pf, origFace, outTris);
        }
        if (!sawSelf && pf->IsTriangle() == TRUE) {
            emitSinglePolyTri(pf, pf, origFace, outTris);
        }
        return;
    }

    SmTArray<SmPolyLoop*> loops;
    pf->GetPolyLoops(loops);
    if (loops.GetSize() > 1) {
        std::fprintf(
            stderr,
            "[CAD-TESS] Triangulate failed on holed SmPolyFace (%s), loops=%lu\n",
            sm::statusToString(st).c_str(),
            static_cast<unsigned long>(loops.GetSize())
        );
        return;
    }
    emitSinglePolyTri(pf, pf, origFace, outTris);
}

struct NamedPatchStlSpec {
    std::string name;
    std::vector<uint32_t> faceIds;
};

inline std::vector<NamedPatchStlSpec> parsePatchSpec(const std::string& spec) {
    std::vector<NamedPatchStlSpec> out;
    size_t pos = 0;
    while (pos < spec.size()) {
        size_t end = spec.find(';', pos);
        if (end == std::string::npos) end = spec.size();
        const std::string tok = spec.substr(pos, end - pos);
        pos = end + 1;
        const size_t eq = tok.find('=');
        if (eq == std::string::npos || eq == 0) continue;
        NamedPatchStlSpec item;
        item.name = ff::trimStr(tok.substr(0, eq));
        if (item.name.empty()) continue;
        const std::string ids = tok.substr(eq + 1);
        size_t p2 = 0;
        while (p2 < ids.size()) {
            size_t c = ids.find(',', p2);
            if (c == std::string::npos) c = ids.size();
            const std::string num = ff::trimStr(ids.substr(p2, c - p2));
            p2 = c + 1;
            if (!num.empty()) {
                try {
                    item.faceIds.push_back(static_cast<uint32_t>(std::stoul(num)));
                } catch (...) {
                }
            }
        }
        if (!item.faceIds.empty()) {
            out.push_back(std::move(item));
        }
    }
    return out;
}

inline std::string sanitizeSolidName(const std::string& raw) {
    std::string out;
    out.reserve(raw.size());
    for (char c : raw) {
        if (c == ';' || c == '=' || std::isspace(static_cast<unsigned char>(c))) {
            continue;
        }
        out.push_back(c);
    }
    return out.empty() ? std::string("wall") : out;
}

}
