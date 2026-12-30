#pragma once

#ifndef EIGEN_MPL2_ONLY
#define EIGEN_MPL2_ONLY
#endif

#include "cadRpcGenerated.h"
#include "engineCommon.hpp"

#include <Eigen/Dense>
#include <Eigen/Geometry>

#include <SmApiBrep.h>
#include <SmApiCurves.h>
#include <SmApiGeneral.h>
#ifdef _WIN32
#include <excpt.h>
#endif

#include <SmApiHeal.h>
#include <SmApiImportExport.h>
#include <SmApiIntersectors.h>
#include <SmApiPrimitives.h>
#include <SmApiQueries.h>
#include <SmApiSurfaces.h>
#include <SmApiTrimmedSurfaces.h>
#include <SmAxis2Placement.h>
#include <SmAssertArray.h>
#include <SmBSplineCurve.h>
#include <SmBrep.h>
#include <SmBrepData.h>
#include <SmCircle.h>
#include <SmCone.h>
#include <SmCurve.h>
#include <SmCylinder.h>
#include <SmEdge.h>
#include <SmEllipse.h>
#include <SmFace.h>
#include <SmFaceuse.h>
#include <SmLine.h>
#include <SmMessages.h>
#include <SmPlane.h>
#include <SmPrimitiveCreation.h>
#include <SmRegion.h>
#include <SmShell.h>
#include <SmSphere.h>
#include <SmSurface.h>
#include <SmTol.h>
#include <SmTorus.h>
#include <SmVector3d.h>

#include <algorithm>
#include <array>
#include <cmath>
#include <memory>
#include <sstream>
#include <string>
#include <unordered_set>
#include <vector>

namespace ff::seh {

using ThunkFn = void (*)(void*);

inline bool invokeRaw(ThunkFn fn, void* ctx) noexcept {
#ifdef _WIN32
    __try {
        fn(ctx);
        return true;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return false;
    }
#else
    fn(ctx);
    return true;
#endif
}

template <typename R = SmApiStatus, typename Fn>
inline R guardStatus(Fn&& fn, R fallback = static_cast<R>(SM_ERR_FATAL)) noexcept {
    struct Ctx {
        Fn* fn;
        R status;
    } ctx{&fn, fallback};
    const bool ok = invokeRaw([](void* raw) {
        auto* c = static_cast<Ctx*>(raw);
        c->status = static_cast<R>((*c->fn)());
    }, &ctx);
    return ok ? ctx.status : fallback;
}

template <typename Fn>
inline bool guardBool(Fn&& fn, bool fallback = false) noexcept {
    struct Ctx {
        Fn* fn;
        bool result;
    } ctx{&fn, fallback};
    const bool ok = invokeRaw([](void* raw) {
        auto* c = static_cast<Ctx*>(raw);
        c->result = static_cast<bool>((*c->fn)());
    }, &ctx);
    return ok ? ctx.result : fallback;
}

}

namespace ff::smlib {

constexpr double kZeroEps = 1e-12;

inline double cleanZero(double v, double eps = kZeroEps) {
    if (!std::isfinite(v)) return 0.0;
    return (std::abs(v) < eps) ? 0.0 : v;
}

inline std::string statusToString(SmStatus st) {
    switch (st) {
        case SM_SUCCESS: return "SM_SUCCESS";
        case SM_ERR: return "SM_ERR";
        case SM_ERR_OUT_OF_MEMORY: return "SM_ERR_OUT_OF_MEMORY";
        case SM_ERR_UNKNOWN: return "SM_ERR_UNKNOWN";
        case SM_ERR_FATAL: return "SM_ERR_FATAL";
        case SM_ERR_ASSERT_FAILURE: return "SM_ERR_ASSERT_FAILURE";
        case SM_ERR_NULL_POINTER: return "SM_ERR_NULL_POINTER";
        case SM_ERR_INVALID_INPUT: return "SM_ERR_INVALID_INPUT";
        case SM_ERR_NON_NULL_OUTPUT_POINTER: return "SM_ERR_NON_NULL_OUTPUT_POINTER";
        case SM_ERR_ASSERTVALID_FAILURE: return "SM_ERR_ASSERTVALID_FAILURE";
        case SM_ERR_OUTSIDE_OF_DOMAIN: return "SM_ERR_OUTSIDE_OF_DOMAIN";
        case SM_ERR_NOT_WITHIN_TOLERANCE: return "SM_ERR_NOT_WITHIN_TOLERANCE";
        case SM_ERR_NOT_CONVERGING: return "SM_ERR_NOT_CONVERGING";
        case SM_ERR_WARNING: return "SM_ERR_WARNING";
        case SM_ERR_MESSAGE: return "SM_ERR_MESSAGE";
        case SM_ERR_AXIS_INSIDE_FACE: return "SM_ERR_AXIS_INSIDE_FACE";
        case SM_ERR_LICENSE_EXPIRED: return "SM_ERR_LICENSE_EXPIRED";
        case SM_ERR_BAD_INTERSECTIONS: return "SM_ERR_BAD_INTERSECTIONS";
        case SM_ERR_BAD_COINCIDENT_VERTICES: return "SM_ERR_BAD_COINCIDENT_VERTICES";
        case SM_ERR_BAD_SURFACE_POINT: return "SM_ERR_BAD_SURFACE_POINT";
        case SM_ERR_BAD_TANGENT_DROP: return "SM_ERR_BAD_TANGENT_DROP";
        case SM_ERR_DEGENERATE_SURFACE: return "SM_ERR_DEGENERATE_SURFACE";
        case SM_ERR_BAD_FIND_DEGEN_PARAM: return "SM_ERR_BAD_FIND_DEGEN_PARAM";
        case SM_ERR_METHOD_FAILURE_QUITING: return "SM_ERR_METHOD_FAILURE_QUITING";
        case SM_ERR_NOTYET_HEAL_FACE: return "SM_ERR_NOTYET_HEAL_FACE";
        case SM_ERR_TESS_FAIL_FACE: return "SM_ERR_TESS_FAIL_FACE";
        default: return "SM_STATUS_" + std::to_string(st);
    }
}

inline Eigen::Vector3d toEigen(const SmVector3d& v) {
    return Eigen::Vector3d(v.x, v.y, v.z);
}

inline Eigen::Vector3d toEigen(const std::array<double, 3>& a) {
    return Eigen::Vector3d(a[0], a[1], a[2]);
}

inline Eigen::Vector3d toEigen(const ff::cad::Vec3d& v) {
    return Eigen::Vector3d(v.x(), v.y(), v.z());
}

inline std::unique_ptr<ff::cad::Vec3d> toFbVec3(const Eigen::Vector3d& v) {
    return std::make_unique<ff::cad::Vec3d>(cleanZero(v.x()), cleanZero(v.y()), cleanZero(v.z()));
}

inline Eigen::Vector3d optFbVec3(
    const std::unique_ptr<ff::cad::Vec3d>& v,
    bool present,
    const Eigen::Vector3d& fallback
) {
    if (present && v) {
        return toEigen(*v);
    }
    return fallback;
}

inline SmPoint3d toSmPoint(const Eigen::Vector3d& v) {
    return SmPoint3d(cleanZero(v.x()), cleanZero(v.y()), cleanZero(v.z()));
}

inline SmVector3d toSmVec(const Eigen::Vector3d& v) {
    return SmVector3d(cleanZero(v.x()), cleanZero(v.y()), cleanZero(v.z()));
}

inline Eigen::Vector3d safeNormalized(const Eigen::Vector3d& v, const Eigen::Vector3d& fallback) {
    const double n = v.norm();
    return (std::isfinite(n) && n > kZeroEps) ? (v / n) : fallback;
}

inline void orthonormalBasis(
    const Eigen::Vector3d& rawNormal,
    Eigen::Vector3d& xAxis,
    Eigen::Vector3d& yAxis,
    Eigen::Vector3d& zAxis
) {
    zAxis = safeNormalized(rawNormal, Eigen::Vector3d::UnitZ());
    Eigen::Vector3d ref = Eigen::Vector3d::UnitZ();
    if (std::abs(zAxis.z()) >= 0.9) {
        ref = Eigen::Vector3d::UnitY();
    }
    xAxis = ref.cross(zAxis).normalized();
    yAxis = zAxis.cross(xAxis).normalized();
}

inline SmAxis2Placement makePlanePlacement(
    const Eigen::Vector3d& origin,
    const Eigen::Vector3d& normal
) {
    Eigen::Vector3d xAxis, yAxis, zAxis;
    orthonormalBasis(normal, xAxis, yAxis, zAxis);
    return SmAxis2Placement(toSmPoint(origin), toSmVec(xAxis), toSmVec(yAxis));
}

inline Eigen::Vector3d triangleNormalEigen(
    const SmPoint3d& p0,
    const SmPoint3d& p1,
    const SmPoint3d& p2
) {
    const Eigen::Vector3d e1 = toEigen(p1) - toEigen(p0);
    const Eigen::Vector3d e2 = toEigen(p2) - toEigen(p0);
    return safeNormalized(e1.cross(e2), Eigen::Vector3d::UnitZ());
}

inline std::unique_ptr<SmBrep> cloneBrep(const SmBrep* src) {
    if (!src) return nullptr;
    SmBrep* raw = nullptr;
    const SmApiStatus st = ff::seh::guardStatus([&] {
        return SmApiBrepCopy(src, raw);
    });
    if (st != SM_SUCCESS || !raw) {
        return nullptr;
    }
    return std::unique_ptr<SmBrep>(raw);
}

inline bool brepBoundingBox(const SmBrep* brep, Eigen::AlignedBox3d& outBox, bool tight = false) {
    if (!brep) return false;
    SmPoint3d bmin(0, 0, 0), bmax(0, 0, 0);
    SmApiStatus st = ff::seh::guardStatus([&] {
        return SmApiBrepBoundingBox(brep, tight ? TRUE : FALSE, bmin, bmax);
    });
    if (st != SM_SUCCESS && tight) {
        st = ff::seh::guardStatus([&] {
            return SmApiBrepBoundingBox(brep, FALSE, bmin, bmax);
        });
    }
    if (st != SM_SUCCESS) return false;
    outBox = Eigen::AlignedBox3d(toEigen(bmin), toEigen(bmax));
    return true;
}

inline double computeModelTol(const SmBrep* brep) {
    if (!brep) return 1e-5;
    const double brepTol = static_cast<double>(brep->GetTolerance());
    Eigen::AlignedBox3d bb;
    if (brepBoundingBox(brep, bb) && !bb.isEmpty()) {
        const double diag = bb.diagonal().norm();
        if (std::isfinite(diag) && diag > kZeroEps) {
            const double relTol = std::clamp(diag * 1e-6, 1e-7, 1e-4);
            if (std::isfinite(brepTol) && brepTol > 0.0) {
                return std::clamp(std::max(relTol, brepTol), 1e-7, 1e-4);
            }
            return relTol;
        }
    }
    if (std::isfinite(brepTol) && brepTol > 0.0) {
        return std::clamp(brepTol, 1e-7, 1e-4);
    }
    return 1e-5;
}

inline SmStatus curveLengthSafe(const SmCurve* crv, const SmExtent1d& ivl, double& outLength) {
    outLength = 0.0;
    if (!crv) return SM_ERR_INVALID_INPUT;
    return ff::seh::guardStatus<SmStatus>([&] {
        const SmStatus st = crv->Length(ivl, 1e-6, outLength);
        if (st == SM_SUCCESS && std::isfinite(outLength)) return SM_SUCCESS;
        outLength = crv->ApproximateLength(ivl, 32);
        return (std::isfinite(outLength) && outLength >= 0.0) ? SM_SUCCESS : st;
    });
}

struct BrepDiag {
    bool isSolid = false;
    ULONG faceCount = 0;
    ULONG edgeCount = 0;
    ULONG openEdgeCount = 0;
    long solidCount = 0;
    long voidCount = 0;
    double volumeM3 = 0.0;
    double areaM2 = 0.0;
    Eigen::Vector3d centroid = Eigen::Vector3d::Zero();
    Eigen::AlignedBox3d bbox = Eigen::AlignedBox3d(Eigen::Vector3d::Zero(), Eigen::Vector3d::Zero());
};

inline BrepDiag computeBrepTopologyDiag(
    SmBrep* brep,
    bool hasOpenOverride = false,
    ULONG openOverride = 0
) {
    BrepDiag d;
    if (!brep) return d;

    brepBoundingBox(brep, d.bbox, false);
    if (!d.bbox.isEmpty()) {
        const Eigen::Vector3d c = d.bbox.center();
        d.centroid = Eigen::Vector3d(cleanZero(c.x()), cleanZero(c.y()), cleanZero(c.z()));
    }

    SmTArray<SmFace*> faces;
    SmTArray<SmEdge*> edges;
    SmApiGetFaces(brep, faces);
    SmApiGetEdges(brep, edges);
    d.faceCount = faces.GetSize();
    d.edgeCount = edges.GetSize();

    SmApiBrepMaterialCensus(brep, d.solidCount, d.voidCount);

    SmBoolean manifoldSolid = FALSE;
    ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(brep, manifoldSolid); });

    if (hasOpenOverride) {
        d.openEdgeCount = openOverride;
    } else {
        ULONG lamina = 0;
        for (ULONG i = 0; i < edges.GetSize(); ++i) {
            if (edges[i] && edges[i]->IsLamina() == TRUE) {
                ++lamina;
            }
        }
        d.openEdgeCount = lamina;
    }
    d.isSolid = (manifoldSolid == TRUE) || (d.openEdgeCount == 0 && d.solidCount > 0);
    return d;
}

inline BrepDiag computeBrepDiag(
    SmBrep* brep,
    bool hasOpenOverride = false,
    ULONG openOverride = 0,
    double relAccOverride = 1e-3
) {
    BrepDiag d = computeBrepTopologyDiag(brep, hasOpenOverride, openOverride);
    if (!brep) return d;

    const double relAcc = (std::isfinite(relAccOverride) && relAccOverride > 0.0)
        ? relAccOverride
        : 1e-3;
    double area = 0.0, volume = 0.0, mass = 0.0;
    SmPoint3d centroid(0, 0, 0);
    SmVector3d moi(0, 0, 0), poi(0, 0, 0);
    ff::seh::guardStatus([&] {
        return SmApiBrepComputeMassProperties(
            brep, relAcc, 1.0, SmPoint3d(0, 0, 0),
            area, volume, mass, centroid, moi, poi
        );
    });
    d.volumeM3 = cleanZero(std::abs(volume));
    d.areaM2 = cleanZero(std::abs(area));
    if (d.areaM2 <= kZeroEps && d.faceCount > 0) {
        double sheetArea = 0.0;
        const SmApiStatus ast = ff::seh::guardStatus([&] {
            return SmApiBrepComputeArea(brep, relAcc, sheetArea);
        });
        if (ast == SM_SUCCESS && std::isfinite(sheetArea)) {
            d.areaM2 = cleanZero(std::abs(sheetArea));
        }
    }
    if (d.volumeM3 > kZeroEps) {
        d.centroid = Eigen::Vector3d(cleanZero(centroid.x), cleanZero(centroid.y), cleanZero(centroid.z));
    }

    SmBoolean manifoldSolid = FALSE;
    ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(brep, manifoldSolid); });
    d.isSolid = (manifoldSolid == TRUE) || (d.openEdgeCount == 0 && d.volumeM3 > kZeroEps);
    return d;
}

inline double faceOutwardSign(const SmFace* face) {
    if (!face) return 1.0;
    SmFaceuse* fu1 = nullptr;
    SmFaceuse* fu2 = nullptr;
    face->GetFaceuses(fu1, fu2);
    SmFaceuse* fuOut = nullptr;
    if (fu1 && fu1->GetRegion() && fu1->GetRegion()->IsInfiniteRegion() == TRUE) {
        fuOut = fu1;
    } else if (fu2 && fu2->GetRegion() && fu2->GetRegion()->IsInfiniteRegion() == TRUE) {
        fuOut = fu2;
    } else if (fu1) {
        fuOut = fu1;
    } else if (fu2) {
        fuOut = fu2;
    }
    if (fuOut && fuOut->GetOrientation() == SM_OT_OPPOSITE) {
        return -1.0;
    }
    return 1.0;
}

inline bool evaluateFaceFrame(
    SmFace* face,
    const SmPoint3d* optHint,
    SmPoint3d& outPt,
    Eigen::Vector3d& outNorm,
    std::string& outKind,
    double& outRadius
) {
    outPt = SmPoint3d(0, 0, 0);
    outNorm = Eigen::Vector3d::UnitZ();
    outKind = "nurbs";
    outRadius = 0.0;
    if (!face) return false;
    SmSurface* surf = face->GetSurface();
    if (!surf) return false;
    if (surf->IsKindOf(SmPlane_TYPE)) {
        outKind = "plane";
    } else if (surf->IsKindOf(SmCylinder_TYPE)) {
        outKind = "cylinder";
        outRadius = static_cast<SmCylinder*>(surf)->GetRadius();
    } else if (surf->IsKindOf(SmCone_TYPE)) {
        outKind = "cone";
        auto* cn = static_cast<SmCone*>(surf);
        outRadius = std::max(cn->GetBotRadius(), cn->GetTopRadius());
    } else if (surf->IsKindOf(SmSphere_TYPE)) {
        outKind = "sphere";
        outRadius = static_cast<SmSphere*>(surf)->GetRadius();
    } else if (surf->IsKindOf(SmTorus_TYPE)) {
        outKind = "torus";
        outRadius = static_cast<SmTorus*>(surf)->GetMajorRadius();
    }
    if (outKind == "nurbs") {
        const double planeTol = face->GetBrep()
            ? std::max(1e-5, computeModelTol(face->GetBrep()) * 10.0)
            : 1e-5;
        const SmBoolean planar = ff::seh::guardStatus<SmBoolean>([&] {
            return surf->IsPlanar(planeTol, nullptr, nullptr, nullptr);
        });
        if (planar == TRUE) {
            outKind = "plane";
        }
    }
    if (optHint) {
        outPt = *optHint;
    } else {
        const SmStatus ipSt = ff::seh::guardStatus<SmStatus>([&] {
            return face->CalculateAnInternalPoint(outPt);
        });
        if (ipSt != SM_SUCCESS) {
            ff::seh::guardStatus([&] { return SmApiFaceInternalPoint(face, outPt); });
        }
    }
    SmPoint3d dropped(0, 0, 0);
    SmTArray<SmPoint2d> uvs;
    double gap = 0.0;
    SmPoint2d uv(0.0, 0.0);
    const SmApiStatus cpSt = ff::seh::guardStatus([&] {
        return SmApiSurfaceClosestPoint(surf, outPt, dropped, uvs, gap);
    });
    if (cpSt == SM_SUCCESS && uvs.GetSize() > 0) {
        outPt = dropped;
        uv = uvs[0];
    }
    SmVector3d nRaw(0, 0, 1);
    const SmStatus nSt = ff::seh::guardStatus<SmStatus>([&] {
        return surf->EvaluateNormal(uv, TRUE, TRUE, nRaw);
    });
    if (nSt != SM_SUCCESS) {
        return false;
    }
    const double sgn = faceOutwardSign(face);
    outNorm = safeNormalized(toEigen(nRaw) * sgn, Eigen::Vector3d::UnitZ());
    return true;
}

struct BrepValidityReport {
    bool valid = false;
    bool isSolid = false;
    bool watertight = false;
    bool massPropsOk = false;
    bool invertedShell = false;
    ULONG ptrAssertCount = 0;
    ULONG geomAssertCount = 0;
    ULONG faceCount = 0;
    ULONG edgeCount = 0;
    ULONG openEdgeCount = 0;
    double volumeM3 = 0.0;
    double signedVolumeM3 = 0.0;
    double areaM2 = 0.0;
    std::string summary;
};

inline BrepValidityReport validateBrep(SmBrep* brep, SmAssertTestLevel level = SM_LEVEL_2) {
    BrepValidityReport rep;
    if (!brep) {
        rep.summary = "null brep";
        return rep;
    }

    SmAssertArray ptrAsserts;
    const SmStatus ptrSt = ff::seh::guardStatus<SmStatus>([&] {
        return brep->ValidatePointers(&ptrAsserts, level, nullptr, SM_WALK);
    });
    rep.ptrAssertCount = ptrAsserts.GetSize();

    if (ptrSt != SM_SUCCESS || rep.ptrAssertCount > 0) {
        std::ostringstream oss;
        oss << "valid=false ptrAsserts=" << rep.ptrAssertCount
            << " ptrStatus=" << statusToString(ptrSt);
        rep.summary = oss.str();
        return rep;
    }

    SmAssertArray geomAsserts;
    const bool geomOk = ff::seh::guardBool([&] {
        return brep->AssertValid(&geomAsserts, level, SM_WALK) == TRUE;
    });
    rep.geomAssertCount = geomAsserts.GetSize();

    SmTArray<SmFace*> faces;
    SmTArray<SmEdge*> edges;
    SmApiGetFaces(brep, faces);
    SmApiGetEdges(brep, edges);
    rep.faceCount = faces.GetSize();
    rep.edgeCount = edges.GetSize();

    ULONG lamina = 0;
    for (ULONG i = 0; i < edges.GetSize(); ++i) {
        if (edges[i] && edges[i]->IsLamina() == TRUE) {
            ++lamina;
        }
    }
    rep.openEdgeCount = lamina;
    rep.watertight = (lamina == 0 && rep.faceCount > 0);

    SmBoolean manifoldSolid = FALSE;
    ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(brep, manifoldSolid); });

    double area = 0.0, volume = 0.0, mass = 0.0;
    SmPoint3d centroid(0, 0, 0);
    SmVector3d moi(0, 0, 0), poi(0, 0, 0);
    const double relAcc = computeModelTol(brep);
    const SmApiStatus mpSt = ff::seh::guardStatus([&] {
        return SmApiBrepComputeMassProperties(
            brep, relAcc, 1.0, SmPoint3d(0, 0, 0),
            area, volume, mass, centroid, moi, poi
        );
    });
    rep.massPropsOk = (mpSt == SM_SUCCESS && std::isfinite(volume) && std::isfinite(area));
    if (rep.massPropsOk) {
        rep.signedVolumeM3 = cleanZero(volume);
        rep.volumeM3 = cleanZero(std::abs(volume));
        rep.areaM2 = cleanZero(std::abs(area));
    }

    rep.isSolid = (manifoldSolid == TRUE);
    rep.invertedShell = (rep.isSolid && rep.massPropsOk && volume < -kZeroEps);
    rep.valid = (ptrSt == SM_SUCCESS && rep.ptrAssertCount == 0
        && geomOk && rep.geomAssertCount == 0
        && !rep.invertedShell && rep.faceCount > 0);

    std::ostringstream oss;
    oss << "valid=" << (rep.valid ? "true" : "false")
        << " ptrAsserts=" << rep.ptrAssertCount
        << " geomAsserts=" << rep.geomAssertCount
        << " solid=" << (rep.isSolid ? "true" : "false")
        << " watertight=" << (rep.watertight ? "true" : "false")
        << " open=" << rep.openEdgeCount
        << " inverted=" << (rep.invertedShell ? "true" : "false")
        << " vol=" << ff::formatCleanDouble(rep.volumeM3);
    rep.summary = oss.str();
    return rep;
}

inline SmApiStatus unifyAllShellNormals(SmBrep* brep, ULONG& totalFlipped) {
    totalFlipped = 0;
    if (!brep) return SM_ERR_INVALID_INPUT;
    SmTArray<SmShell*> shells;
    brep->GetShells(shells);
    SmApiStatus worstSt = SM_SUCCESS;
    std::unordered_set<SmFace*> visitedFaces;

    for (ULONG si = 0; si < shells.GetSize(); ++si) {
        SmShell* sh = shells[si];
        if (!sh) continue;
        SmTArray<SmFaceuse*> fus;
        sh->GetFaceuses(fus);
        SmFace* seed = nullptr;
        for (ULONG fi = 0; fi < fus.GetSize(); ++fi) {
            SmFace* f = fus[fi] ? fus[fi]->GetFace() : nullptr;
            if (!f) continue;
            if (visitedFaces.insert(f).second && !seed) {
                seed = f;
            }
        }
        if (!seed) continue;
        SmTArray<SmFace*> flipped;
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiUnifyNormals(brep, seed, 4, flipped);
        });
        if (st == SM_SUCCESS) {
            totalFlipped += flipped.GetSize();
        } else if (worstSt == SM_SUCCESS) {
            worstSt = st;
        }
    }

    if (shells.GetSize() == 0) {
        SmTArray<SmFace*> faces;
        SmApiGetFaces(brep, faces);
        if (faces.GetSize() > 0 && faces[0]) {
            SmTArray<SmFace*> flipped;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiUnifyNormals(brep, faces[0], 4, flipped);
            });
            if (st == SM_SUCCESS) {
                totalFlipped += flipped.GetSize();
            } else {
                worstSt = st;
            }
        }
    }
    return worstSt;
}

inline void simplifyBrepSafe(SmBrep* brep) {
    if (!brep) return;
    SmTemporaryChangeValue<SmBoolean> editGuard(brep->m_bEditingEnabled, TRUE);
    const double tol = computeModelTol(brep);
    ff::seh::guardStatus<SmStatus>([&] {
        return brep->Simplify(TRUE, TRUE, tol);
    });
}

inline void canonicalizeImportedBrep(std::shared_ptr<SmBrep>& brepOwner) {
    if (!brepOwner) return;
    Eigen::AlignedBox3d baseBb;
    const bool hasBaseBb = brepBoundingBox(brepOwner.get(), baseBb) && !baseBb.isEmpty();
    const double baseSpan = hasBaseBb ? baseBb.diagonal().norm() : 0.0;
    SmBoolean baseWasSolid = FALSE;
    ff::seh::guardStatus([&] {
        return SmApiBrepIsManifoldSolid(brepOwner.get(), baseWasSolid);
    });
    const auto baseDiag = computeBrepTopologyDiag(brepOwner.get());
    auto acceptCandidate = [&](std::unique_ptr<SmBrep>& cand) -> bool {
        if (!cand) return false;
        const auto afterDiag = computeBrepTopologyDiag(cand.get());
        if (afterDiag.faceCount == 0) return false;
        if (baseWasSolid == TRUE && (!afterDiag.isSolid || afterDiag.openEdgeCount > baseDiag.openEdgeCount)) {
            return false;
        }
        if (hasBaseBb && baseSpan > kZeroEps) {
            Eigen::AlignedBox3d afterBb;
            if (!brepBoundingBox(cand.get(), afterBb) || afterBb.isEmpty()) {
                return false;
            }
            const double afterSpan = afterBb.diagonal().norm();
            const double relSpanDiff = std::abs(afterSpan - baseSpan) / baseSpan;
            if (!std::isfinite(relSpanDiff) || relSpanDiff > 1e-3) {
                return false;
            }
        }
        return true;
    };
    auto setSize = [&](SmBrep* b) {
        if (hasBaseBb && baseSpan > kZeroEps) {
            SmTol::SetModelSizeEstimate(*b, baseSpan);
        }
    };
    auto work = cloneBrep(brepOwner.get());
    if (work) {
        setSize(work.get());
        {
            SmTemporaryChangeValue<SmBoolean> editGuard(work->m_bEditingEnabled, TRUE);
            ULONG n3d = 0;
            ULONG nUv = 0;
            ff::seh::guardStatus<SmStatus>([&] {
                return work->ConvertCurvesToAnalytics(n3d, nUv);
            });
        }
        simplifyBrepSafe(work.get());
        if (acceptCandidate(work)) {
            brepOwner = std::move(work);
            return;
        }
    }
    auto crvOnly = cloneBrep(brepOwner.get());
    if (crvOnly) {
        setSize(crvOnly.get());
        {
            SmTemporaryChangeValue<SmBoolean> editGuard(crvOnly->m_bEditingEnabled, TRUE);
            ULONG n3d = 0;
            ULONG nUv = 0;
            ff::seh::guardStatus<SmStatus>([&] {
                return crvOnly->ConvertCurvesToAnalytics(n3d, nUv);
            });
        }
        if (acceptCandidate(crvOnly)) {
            brepOwner = std::move(crvOnly);
            return;
        }
    }
}

template <typename T>
inline void destroySmArray(SmTArray<T*>& arr) {
    for (ULONG i = 0; i < arr.GetSize(); ++i) {
        std::unique_ptr<T> guard(arr[i]);
    }
    arr.RemoveAll();
}

template <typename T>
inline void destroySmVec(std::vector<T*>& vec) {
    for (T* p : vec) {
        std::unique_ptr<T> guard(p);
    }
    vec.clear();
}

struct SmCurvePool {
    std::vector<std::unique_ptr<SmCurve>> owned;
    SmTArray<SmCurve*> curves;
    SmTArray<SmBSplineCurve*> bsplines;

    void addCurve(SmCurve* c) {
        if (!c) return;
        owned.emplace_back(c);
        curves.Add(c);
    }

    void addBspline(SmBSplineCurve* bc) {
        if (!bc) return;
        owned.emplace_back(bc);
        curves.Add(bc);
        bsplines.Add(bc);
    }

    void releaseAll() {
        for (auto& p : owned) p.release();
        owned.clear();
        curves.RemoveAll();
        bsplines.RemoveAll();
    }
};

inline std::vector<std::array<double, 2>> sampleCurveToPlane2d(
    const SmCurve* crv,
    const Eigen::Vector3d& origin,
    const Eigen::Vector3d& xAxis,
    const Eigen::Vector3d& yAxis,
    int maxSamples = 48
) {
    std::vector<std::array<double, 2>> out;
    if (!crv) return out;
    const SmExtent1d ivl = crv->GetNaturalInterval();
    const double t0 = ivl.GetMin();
    const double t1 = ivl.GetMax();
    if (!std::isfinite(t0) || !std::isfinite(t1) || t1 <= t0 + kZeroEps) return out;
    const int nSeg = std::clamp(maxSamples, 2, 128);
    out.reserve(static_cast<size_t>(nSeg + 1));
    for (int i = 0; i <= nSeg; ++i) {
        const double t = t0 + (t1 - t0) * (static_cast<double>(i) / static_cast<double>(nSeg));
        SmPoint3d pt(0.0, 0.0, 0.0);
        if (crv->EvaluatePoint(t, pt) == SM_SUCCESS) {
            const Eigen::Vector3d rel = toEigen(pt) - origin;
            out.push_back({cleanZero(rel.dot(xAxis)), cleanZero(rel.dot(yAxis))});
        }
    }
    return out;
}

inline bool createPrimitiveBrep(
    const std::string& kind,
    const Eigen::Vector3d& origin,
    const Eigen::Vector3d& dims,
    double radius1,
    double radius2,
    std::unique_ptr<SmBrep>& outBrep,
    std::string& err
) {
    SmBrep* raw = nullptr;
    const double dx = std::max(1e-4, std::abs(dims.x()));
    const double dy = std::max(1e-4, std::abs(dims.y()));
    const double dz = std::max(1e-4, std::abs(dims.z()));
    const double r1 = std::max(1e-4, std::abs(radius1));
    const double r2 = std::max(0.0, std::abs(radius2));

    const SmApiStatus st = ff::seh::guardStatus([&] {
        if (kind == "cylinder") {
            return SmApiCreateCylinder(toSmVec(origin), r1, dz, raw);
        }
        if (kind == "sphere") {
            return SmApiCreateSphere(toSmVec(origin), r1, raw);
        }
        if (kind == "cone") {
            return SmApiCreateCone(toSmVec(origin), r1, r2, dz, raw);
        }
        if (kind == "torus") {
            const double rMinor = std::clamp(r2 > 1e-4 ? r2 : r1 * 0.25, 1e-4, r1 * 0.95);
            return SmApiCreateTorus(toSmVec(origin), r1, rMinor, raw);
        }
        if (kind == "pyramid") {
            return SmApiCreatePyramid(toSmVec(origin), dx, dz, raw);
        }
        return SmApiCreateBox(toSmVec(origin), dx, dy, dz, raw);
    });

    if (st != SM_SUCCESS || !raw) {
        err = "SMLib primitive '" + kind + "' failed (" + statusToString(st) + ")";
        return false;
    }
    outBrep.reset(raw);
    return true;
}

inline bool applyBooleanOnBody(
    std::shared_ptr<SmBrep>& target,
    std::unique_ptr<SmBrep>& tool,
    const std::string& mode,
    std::string& err
) {
    if (!target || !tool) {
        err = "Boolean requires valid target and tool SMLib B-Reps.";
        return false;
    }
    const bool isUnion = (mode == "union" || mode == "add");
    const bool isIntersect = (mode == "intersect");
    const bool isSubtract = (mode == "subtract" || mode == "difference" || mode == "cut" || mode == "diff");
    const bool isMerge = (mode == "merge");
    const bool isNonManifoldMerge = (mode == "nonManifoldMerge");
    const bool isImprint = (mode == "imprint");
    if (!isUnion && !isIntersect && !isSubtract && !isMerge && !isNonManifoldMerge && !isImprint) {
        err = "Unknown SMLib Boolean mode '" + mode + "'";
        return false;
    }

    Eigen::AlignedBox3d bbA, bbB;
    if (brepBoundingBox(target.get(), bbA) && brepBoundingBox(tool.get(), bbB) && !bbA.isEmpty() && !bbB.isEmpty()) {
        const double pad = std::max(computeModelTol(target.get()), computeModelTol(tool.get())) * 10.0;
        const Eigen::Vector3d padVec(pad, pad, pad);
        const Eigen::AlignedBox3d expA(bbA.min() - padVec, bbA.max() + padVec);
        if (!expA.intersects(bbB)) {
            if (isSubtract) {
                return true;
            }
            if (isIntersect) {
                err = "SMLib Boolean ('intersect') operands are disjoint.";
                return false;
            }
        }
    }
    auto targetClone = cloneBrep(target.get());
    if (!targetClone) {
        err = "SmApiBrepCopy failed for target body.";
        return false;
    }
    SmBrep* res = nullptr;
    SmApiStatus st = SM_SUCCESS;
    if (isUnion || isIntersect) {
        auto swapTarget = cloneBrep(target.get());
        auto swapTool = cloneBrep(tool.get());
        st = ff::seh::guardStatus([&] {
            return isUnion
                ? SmApiBooleanUnion(targetClone.get(), tool.get(), res)
                : SmApiBooleanIntersection(targetClone.get(), tool.get(), res);
        });
        if (st != SM_SUCCESS || !res) {
            if (swapTarget && swapTool) {
                SmBrep* swapRes = nullptr;
                const SmApiStatus swSt = ff::seh::guardStatus([&] {
                    return isUnion
                        ? SmApiBooleanUnion(swapTool.get(), swapTarget.get(), swapRes)
                        : SmApiBooleanIntersection(swapTool.get(), swapTarget.get(), swapRes);
                });
                if (swSt == SM_SUCCESS && swapRes) {
                    swapTarget.release();
                    if (swapRes == swapTool.get()) {
                        target = std::move(swapTool);
                    } else {
                        target.reset(swapRes);
                    }
                    return true;
                }
            }
            err = "SMLib Boolean ('" + mode + "') failed (" + statusToString(st) + ")";
            return false;
        }
    } else if (isMerge) {
        st = ff::seh::guardStatus([&] { return SmApiBooleanMerge(targetClone.get(), tool.get(), res); });
    } else if (isNonManifoldMerge) {
        st = ff::seh::guardStatus([&] { return SmApiNonManifoldBoolean(targetClone.get(), tool.get(), SM_BO_MERGE, res); });
    } else if (isImprint) {
        st = ff::seh::guardStatus([&] { return SmApiNonManifoldBoolean(targetClone.get(), tool.get(), SM_BO_IMPRINT, res); });
    } else {
        st = ff::seh::guardStatus([&] { return SmApiBooleanDifference(targetClone.get(), tool.get(), res); });
    }
    if (st != SM_SUCCESS || !res) {
        err = "SMLib Boolean ('" + mode + "') failed (" + statusToString(st) + ")";
        return false;
    }
    tool.release();
    if (res == targetClone.get()) {
        target = std::move(targetClone);
    } else {
        target.reset(res);
    }
    return true;
}

inline bool applyBooleanOnBody(
    std::unique_ptr<SmBrep>& target,
    std::unique_ptr<SmBrep>& tool,
    const std::string& mode,
    std::string& err
) {
    std::shared_ptr<SmBrep> sharedTarget(target.release());
    const bool ok = applyBooleanOnBody(sharedTarget, tool, mode, err);
    target = cloneBrep(sharedTarget.get());
    return ok && (target != nullptr);
}

inline bool buildSketchCurvesFromEntities(
    const std::vector<std::unique_ptr<ff::cad::SketchEntitySpecT>>& entities,
    double offsetDist,
    const SmAxis2Placement& planePlacement,
    SmCurvePool& pool,
    std::string& err
) {
    std::vector<std::array<double, 2>> weldedPts;
    auto weldPt2d = [&](double& x, double& y) {
        for (const auto& p : weldedPts) {
            if (std::hypot(x - p[0], y - p[1]) <= 1e-5) {
                x = p[0];
                y = p[1];
                return;
            }
        }
        weldedPts.push_back({x, y});
    };
    auto addStraightSeg = [&](double x0, double y0, double x1, double y1) -> bool {
        weldPt2d(x0, y0);
        weldPt2d(x1, y1);
        if (std::hypot(x1 - x0, y1 - y0) < 1e-7) return true;
        SmLine* ln = nullptr;
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiCreateLineSegment(SmPoint3d(x0, y0, 0.0), SmPoint3d(x1, y1, 0.0), ln);
        });
        if (st != SM_SUCCESS || !ln) {
            err = "SmApiCreateLineSegment failed (" + statusToString(st) + ")";
            return false;
        }
        ff::seh::guardStatus([&] { return SmApiTransform(ln, planePlacement); });
        pool.addBspline(ln);
        return true;
    };

    auto appendEntity = [&](const ff::cad::SketchEntitySpecT& e) -> bool {
        const std::string& kind = e.kind;
        if (kind == "circle") {
            const double r = std::max(1e-4, e.radius);
            SmBSplineCurve* bcRaw = nullptr;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateCircle(SmPoint3d(e.cx, e.cy, 0.0), r, bcRaw);
            });
            std::unique_ptr<SmBSplineCurve> bc(bcRaw);
            if (st != SM_SUCCESS || !bc) {
                err = "SmApiCreateCircle failed (" + statusToString(st) + ")";
                return false;
            }
            if (std::abs(offsetDist) > 1e-6) {
                SmBSplineCurve* off = nullptr;
                const SmApiStatus ost = ff::seh::guardStatus([&] {
                    return SmApiOffsetCurve(bc.get(), offsetDist, off);
                });
                if (ost == SM_SUCCESS && off) {
                    bc.reset(off);
                }
            }
            ff::seh::guardStatus([&] { return SmApiTransform(bc.get(), planePlacement); });
            pool.addBspline(bc.release());
            return true;
        }
        if (kind == "rectangle") {
            const double w = std::max(1e-4, e.width);
            const double h = std::max(1e-4, e.height);
            SmTArray<SmBSplineCurve*> rectCurves;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateRectangle(SmPoint3d(e.cx, e.cy, 0.0), w, h, rectCurves);
            });
            if (st != SM_SUCCESS || rectCurves.GetSize() == 0) {
                err = "SmApiCreateRectangle failed (" + statusToString(st) + ")";
                return false;
            }
            for (ULONG i = 0; i < rectCurves.GetSize(); ++i) {
                ff::seh::guardStatus([&] { return SmApiTransform(rectCurves[i], planePlacement); });
                pool.addBspline(rectCurves[i]);
            }
            return true;
        }
        if (kind == "polygon") {
            const ULONG sides = static_cast<ULONG>(std::clamp<uint32_t>(e.sides, 3, 64));
            const double r = std::max(1e-4, e.radius);
            SmTArray<SmBSplineCurve*> polyCurves;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateRegularPolygon(SmPoint3d(e.cx, e.cy, 0.0), sides, r, polyCurves);
            });
            if (st != SM_SUCCESS || polyCurves.GetSize() == 0) {
                err = "SmApiCreateRegularPolygon failed (" + statusToString(st) + ")";
                return false;
            }
            for (ULONG i = 0; i < polyCurves.GetSize(); ++i) {
                ff::seh::guardStatus([&] { return SmApiTransform(polyCurves[i], planePlacement); });
                pool.addBspline(polyCurves[i]);
            }
            return true;
        }
        if (kind == "ellipse") {
            const double r1 = std::max(1e-4, e.radius1);
            const double r2 = std::max(1e-4, e.radius2);
            SmEllipse* el = nullptr;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateEllipse(SmPoint3d(e.cx, e.cy, 0.0), r1, r2, el);
            });
            if (st != SM_SUCCESS || !el) {
                err = "SmApiCreateEllipse failed (" + statusToString(st) + ")";
                return false;
            }
            ff::seh::guardStatus([&] { return SmApiTransform(el, planePlacement); });
            pool.addBspline(el);
            return true;
        }
        if (kind == "arc") {
            const double r = std::max(1e-4, e.radius);
            SmBSplineCurve* arc = nullptr;
            const SmApiStatus st = ff::seh::guardStatus([&] {
                return SmApiCreateArc(SmPoint3d(e.cx, e.cy, 0.0), r, e.startDeg, e.endDeg, arc);
            });
            if (st != SM_SUCCESS || !arc) {
                err = "SmApiCreateArc failed (" + statusToString(st) + ")";
                return false;
            }
            ff::seh::guardStatus([&] { return SmApiTransform(arc, planePlacement); });
            pool.addBspline(arc);
            return true;
        }
        if (kind == "spline") {
            if (e.points.size() < 2) {
                err = "Spline requires at least 2 points";
                return false;
            }
            SmTArray<SmPoint3d> smPts;
            for (const auto& pt : e.points) {
                smPts.Add(SmPoint3d(cleanZero(pt.x()), cleanZero(pt.y()), 0.0));
            }
            if (e.points.size() >= 4) {
                SmCurve* crv = nullptr;
                const SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiCreateCurveInterpPoints(smPts, crv);
                });
                if (st != SM_SUCCESS || !crv) {
                    err = "SmApiCreateCurveInterpPoints failed (" + statusToString(st) + ")";
                    return false;
                }
                ff::seh::guardStatus([&] { return SmApiTransform(crv, planePlacement); });
                if (crv->IsKindOf(SmBSplineCurve_TYPE)) {
                    pool.addBspline(static_cast<SmBSplineCurve*>(crv));
                } else {
                    pool.addCurve(crv);
                }
            } else if (e.points.size() == 2) {
                const auto& p0 = e.points[0];
                const auto& p1 = e.points[1];
                return addStraightSeg(p0.x(), p0.y(), p1.x(), p1.y());
            } else {
                const Eigen::Vector2d p0(cleanZero(e.points[0].x()), cleanZero(e.points[0].y()));
                const Eigen::Vector2d p1(cleanZero(e.points[1].x()), cleanZero(e.points[1].y()));
                const Eigen::Vector2d p2(cleanZero(e.points[2].x()), cleanZero(e.points[2].y()));
                const Eigen::Vector2d q1 = 2.0 * p1 - 0.5 * (p0 + p2);
                SmTArray<SmPoint3d> ctrlPts;
                ctrlPts.Add(SmPoint3d(p0.x(), p0.y(), 0.0));
                ctrlPts.Add(SmPoint3d(q1.x(), q1.y(), 0.0));
                ctrlPts.Add(SmPoint3d(p2.x(), p2.y(), 0.0));
                SmTArray<double> knots;
                knots.Add(0.0);
                knots.Add(1.0);
                SmTArray<ULONG> mults;
                mults.Add(3UL);
                mults.Add(3UL);
                SmBSplineCurve* bc = nullptr;
                const SmApiStatus st = ff::seh::guardStatus([&] {
                    return SmApiCreateCanonicalCurve(ctrlPts, knots, mults, nullptr, 2UL, SM_CF_UNSPECIFIED, bc);
                });
                if (st != SM_SUCCESS || !bc) {
                    err = "SmApiCreateCanonicalCurve failed (" + statusToString(st) + ")";
                    return false;
                }
                ff::seh::guardStatus([&] { return SmApiTransform(bc, planePlacement); });
                pool.addBspline(bc);
            }
            return true;
        }
        if (kind == "line") {
            return addStraightSeg(e.x0, e.y0, e.x1, e.y1);
        }
        if (kind == "polyline") {
            if (e.points.size() < 2) {
                err = "Polyline requires at least 2 points";
                return false;
            }
            const size_t segCount = e.closed ? e.points.size() : (e.points.size() - 1);
            for (size_t i = 0; i < segCount; ++i) {
                const auto& a = e.points[i];
                const auto& b = e.points[(i + 1) % e.points.size()];
                if (!addStraightSeg(a.x(), a.y(), b.x(), b.y())) return false;
            }
            return true;
        }
        err = "Unknown 2D sketch entity kind '" + kind + "'";
        return false;
    };

    for (const auto& ent : entities) {
        if (!ent) continue;
        if (!appendEntity(*ent)) return false;
    }

    if (pool.curves.GetSize() == 0) {
        err = "No valid 2D sketch curves constructed.";
        return false;
    }
    if (pool.curves.GetSize() >= 2) {
        const ULONG origCount = pool.curves.GetSize();
        bool ordered = false;
        if (pool.bsplines.GetSize() == origCount) {
            const SmApiStatus ost = ff::seh::guardStatus([&] {
                return SmApiOrderCurves(pool.bsplines);
            });
            if (ost == SM_SUCCESS && pool.bsplines.GetSize() == origCount) {
                pool.curves.RemoveAll();
                for (ULONG i = 0; i < pool.bsplines.GetSize(); ++i) {
                    pool.curves.Add(pool.bsplines[i]);
                }
                ordered = true;
            }
        }
        if (!ordered) {
            SmTArray<ULONG> chainStarts;
            ff::seh::guardStatus<ULONG>([&] {
                return SmCurve::FixChainCurvesList(pool.curves, chainStarts, 1e-4, FALSE);
            }, 0UL);
            pool.bsplines.RemoveAll();
            for (ULONG i = 0; i < pool.curves.GetSize(); ++i) {
                if (pool.curves[i] && pool.curves[i]->IsKindOf(SmBSplineCurve_TYPE)) {
                    pool.bsplines.Add(static_cast<SmBSplineCurve*>(pool.curves[i]));
                }
            }
        }
    }
    return true;
}

template <typename TryFn>
inline bool bisectMaxValid(
    double lo,
    double hi,
    int maxIters,
    TryFn&& tryFn,
    double& outBestVal,
    std::unique_ptr<SmBrep>& outBestBrep
) {
    outBestVal = 0.0;
    outBestBrep.reset();
    if (!(std::isfinite(lo) && std::isfinite(hi) && hi >= lo)) return false;
    for (int it = 0; it < maxIters; ++it) {
        const double mid = 0.5 * (lo + hi);
        std::unique_ptr<SmBrep> candidate;
        if (tryFn(mid, candidate) && candidate) {
            outBestVal = mid;
            outBestBrep = std::move(candidate);
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return outBestBrep != nullptr;
}

template <typename PtrT>
inline bool healBrepWithRegressionGatePtr(
    PtrT& brep,
    bool intoSolid,
    double tol,
    ULONG& outStitched,
    ULONG& outLamina,
    bool& outImproved,
    std::string& outErr
) {
    outStitched = 0;
    outLamina = 0;
    outImproved = false;
    if (!brep) {
        outErr = "null brep for healBrepWithRegressionGate";
        return false;
    }
    const BrepValidityReport before = validateBrep(brep.get(), SM_LEVEL_1);
    outLamina = before.openEdgeCount;
    const ULONG beforeAsserts = before.ptrAssertCount + before.geomAssertCount;

    auto probe = cloneBrep(brep.get());
    if (!probe) {
        outErr = "SmApiBrepCopy failed for healBrepWithRegressionGate";
        return false;
    }
    const double effTol = (std::isfinite(tol) && tol > 0.0) ? tol : computeModelTol(probe.get());
    const SmApiStatus hst = ff::seh::guardStatus([&] {
        return SmApiHealBrep(probe.get());
    });
    if (hst != SM_SUCCESS) {
        outErr = "SmApiHealBrep failed (" + statusToString(hst) + ")";
        return false;
    }
    ULONG stitched = 0, lamina = 0;
    double maxV = 0.0, maxE = 0.0;
    ff::seh::guardStatus([&] {
        return SmApiStitchAdvanced(
            probe.get(), effTol, TRUE, TRUE, intoSolid ? TRUE : FALSE, TRUE,
            stitched, lamina, maxV, maxE
        );
    });
    if (intoSolid) {
        SmBoolean isSol = FALSE;
        ULONG st2 = 0;
        double mv2 = 0.0, me2 = 0.0;
        ff::seh::guardStatus([&] {
            return SmApiStitchIntoSolid(probe.get(), isSol, st2, mv2, me2);
        });
        stitched += st2;
    }
    ULONG flipped = 0;
    unifyAllShellNormals(probe.get(), flipped);

    const BrepValidityReport after = validateBrep(probe.get(), SM_LEVEL_1);
    const ULONG afterAsserts = after.ptrAssertCount + after.geomAssertCount;
    const bool noAssertRegression = (afterAsserts <= beforeAsserts);
    const bool noOpenRegression = (after.openEdgeCount <= before.openEdgeCount);
    const bool becameSolid = (!before.isSolid && after.isSolid);
    const bool strictlyImproved = becameSolid
        || (after.openEdgeCount < before.openEdgeCount && noAssertRegression)
        || (afterAsserts < beforeAsserts && noOpenRegression)
        || (before.invertedShell && !after.invertedShell && noAssertRegression && noOpenRegression);

    if (after.faceCount > 0 && strictlyImproved && noAssertRegression && noOpenRegression) {
        brep = std::move(probe);
        outStitched = stitched;
        outLamina = after.openEdgeCount;
        outImproved = true;
    }
    return true;
}

inline bool healBrepWithRegressionGate(
    std::shared_ptr<SmBrep>& brep,
    bool intoSolid,
    double tol,
    ULONG& outStitched,
    ULONG& outLamina,
    bool& outImproved,
    std::string& outErr
) {
    return healBrepWithRegressionGatePtr(brep, intoSolid, tol, outStitched, outLamina, outImproved, outErr);
}

inline bool healBrepWithRegressionGate(
    std::unique_ptr<SmBrep>& brep,
    bool intoSolid,
    double tol,
    ULONG& outStitched,
    ULONG& outLamina,
    bool& outImproved,
    std::string& outErr
) {
    return healBrepWithRegressionGatePtr(brep, intoSolid, tol, outStitched, outLamina, outImproved, outErr);
}

template <typename PtrT>
inline bool ensureWatertightSolidPtr(PtrT& brep) {
    if (!brep) return false;
    SmBoolean isSol = FALSE;
    ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(brep.get(), isSol); });
    if (isSol == TRUE) {
        ULONG flipped = 0;
        unifyAllShellNormals(brep.get(), flipped);
        return true;
    }
    const BrepValidityReport before = validateBrep(brep.get(), SM_LEVEL_1);
    const ULONG beforeAsserts = before.ptrAssertCount + before.geomAssertCount;
    auto probe = cloneBrep(brep.get());
    if (!probe) {
        return false;
    }
    const double tol = computeModelTol(probe.get());
    ff::seh::guardStatus([&] { return SmApiHealBrep(probe.get()); });
    SmBoolean probeSol = FALSE;
    ULONG stitched = 0;
    double maxV = 0.0, maxE = 0.0;
    ff::seh::guardStatus([&] { return SmApiStitchIntoSolid(probe.get(), probeSol, stitched, maxV, maxE); });
    if (probeSol != TRUE) {
        ULONG lamina = 0;
        ff::seh::guardStatus([&] {
            return SmApiStitchAdvanced(probe.get(), tol, TRUE, TRUE, TRUE, TRUE, stitched, lamina, maxV, maxE);
        });
        ff::seh::guardStatus([&] { return SmApiBrepIsManifoldSolid(probe.get(), probeSol); });
    }
    ULONG flipped = 0;
    unifyAllShellNormals(probe.get(), flipped);
    const BrepValidityReport after = validateBrep(probe.get(), SM_LEVEL_1);
    const ULONG afterAsserts = after.ptrAssertCount + after.geomAssertCount;
    const bool improved = (!before.isSolid && after.isSolid)
        || (after.openEdgeCount < before.openEdgeCount && afterAsserts <= beforeAsserts)
        || (afterAsserts < beforeAsserts && after.openEdgeCount <= before.openEdgeCount);
    if (after.faceCount > 0 && improved) {
        brep = std::move(probe);
        return probeSol == TRUE;
    }
    return before.isSolid;
}

inline bool ensureWatertightSolid(std::unique_ptr<SmBrep>& brep) {
    return ensureWatertightSolidPtr(brep);
}

inline bool ensureWatertightSolid(std::shared_ptr<SmBrep>& brep) {
    return ensureWatertightSolidPtr(brep);
}

inline bool sweepSheetBrepToSolid(
    SmBrep* sheetBrep,
    const Eigen::Vector3d& dirIn,
    double distIn,
    bool bothSides,
    std::unique_ptr<SmBrep>& outSolid,
    std::string& err
) {
    if (!sheetBrep) {
        err = "sweepSheetBrepToSolid: null sheet B-Rep";
        return false;
    }
    Eigen::Vector3d dir = safeNormalized(dirIn, Eigen::Vector3d::UnitZ());
    double dist = distIn;
    if (dist < 0.0) {
        dir = -dir;
        dist = -dist;
    }
    dist = std::max(1e-4, dist);

    auto workSheet = cloneBrep(sheetBrep);
    if (!workSheet) {
        err = "sweepSheetBrepToSolid: SmApiBrepCopy failed";
        return false;
    }
    if (bothSides) {
        ff::seh::guardStatus([&] {
            return SmApiTranslate(workSheet.get(), toSmVec(-0.5 * dist * dir));
        });
    }

    SmTArray<SmFace*> faces;
    SmApiGetFaces(workSheet.get(), faces);
    if (faces.GetSize() == 0) {
        err = "sweepSheetBrepToSolid: no faces in target sheet";
        return false;
    }

    SmTArray<SmPoint3d> pathPts;
    for (int k = 0; k <= 3; ++k) {
        const double frac = static_cast<double>(k) / 3.0;
        pathPts.Add(toSmPoint(dir * (dist * frac)));
    }
    SmSweepOptions sweepOpts;
    sweepOpts.bCapEndsArg = TRUE;
    sweepOpts.bTranslationalSweep = TRUE;
    sweepOpts.bMoveToProfile = TRUE;
    SmBSplineCurve* pathRaw = nullptr;
    SmBrep* rawSolid = nullptr;
    const SmApiStatus cpSt = ff::seh::guardStatus([&] {
        return SmApiCreateCurve(pathPts, pathRaw);
    });
    if (cpSt == SM_SUCCESS && pathRaw) {
        std::unique_ptr<SmBSplineCurve> path(pathRaw);
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiCreateCurveSweepFromFaces(
                faces, path.get(), nullptr, nullptr, &sweepOpts, rawSolid, nullptr, nullptr, nullptr
            );
        });
        if (st != SM_SUCCESS || !rawSolid) {
            rawSolid = nullptr;
        }
    }

    if (!rawSolid) {
        SmTArray<SmEdge*> edges;
        SmApiGetEdges(workSheet.get(), edges);
        SmTArray<SmCurve*> loopCrvs;
        for (ULONG i = 0; i < edges.GetSize(); ++i) {
            if (edges[i] && edges[i]->GetCurve()) {
                loopCrvs.Add(edges[i]->GetCurve());
            }
        }
        if (loopCrvs.GetSize() == 0) {
            err = "sweepSheetBrepToSolid: sheet has no boundary curves";
            return false;
        }
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiCreateLinearSweep(loopCrvs, toSmVec(dir), dist, TRUE, rawSolid);
        });
        if (st != SM_SUCCESS || !rawSolid) {
            err = "SmApiCreateLinearSweep on sheet failed (" + statusToString(st) + ")";
            return false;
        }
    }

    std::unique_ptr<SmBrep> solidOwner(rawSolid);
    ensureWatertightSolid(solidOwner);
    outSolid = std::move(solidOwner);
    return true;
}

inline bool sweepSingleFaceToSolid(
    SmFace* face,
    const Eigen::Vector3d& dirIn,
    double distIn,
    std::unique_ptr<SmBrep>& outSolid,
    std::string& err
) {
    if (!face) {
        err = "sweepSingleFaceToSolid: null face";
        return false;
    }
    Eigen::Vector3d dir = safeNormalized(dirIn, Eigen::Vector3d::UnitZ());
    double dist = distIn;
    if (dist < 0.0) {
        dir = -dir;
        dist = -dist;
    }
    if (dist < 1e-5) {
        err = "sweepSingleFaceToSolid: distance below threshold";
        return false;
    }
    SmTArray<SmFace*> faces;
    faces.Add(face);
    SmTArray<SmPoint3d> pathPts;
    for (int k = 0; k <= 3; ++k) {
        const double frac = static_cast<double>(k) / 3.0;
        pathPts.Add(toSmPoint(dir * (dist * frac)));
    }
    SmSweepOptions sweepOpts;
    sweepOpts.bCapEndsArg = TRUE;
    sweepOpts.bTranslationalSweep = TRUE;
    sweepOpts.bMoveToProfile = TRUE;
    SmBSplineCurve* pathRaw = nullptr;
    SmBrep* rawSolid = nullptr;
    const SmApiStatus cpSt = ff::seh::guardStatus([&] {
        return SmApiCreateCurve(pathPts, pathRaw);
    });
    if (cpSt == SM_SUCCESS && pathRaw) {
        std::unique_ptr<SmBSplineCurve> path(pathRaw);
        const SmApiStatus st = ff::seh::guardStatus([&] {
            return SmApiCreateCurveSweepFromFaces(
                faces, path.get(), nullptr, nullptr, &sweepOpts, rawSolid, nullptr, nullptr, nullptr
            );
        });
        if (st != SM_SUCCESS || !rawSolid) {
            rawSolid = nullptr;
        }
    }
    if (!rawSolid) {
        err = "SmApiCreateCurveSweepFromFaces on picked face failed";
        return false;
    }
    std::unique_ptr<SmBrep> solidOwner(rawSolid);
    ensureWatertightSolid(solidOwner);
    outSolid = std::move(solidOwner);
    return true;
}

}
