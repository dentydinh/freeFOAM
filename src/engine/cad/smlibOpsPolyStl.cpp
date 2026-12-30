#include "smlibModelingHelpers.hpp"

namespace ff {

namespace {

SmFileType detectStlFileType(const fs::path& p) {
    return ff::isBinaryStlFile(p) ? SM_BINARY : SM_ASCII;
}

std::unique_ptr<SmPolyBrep> loadPolyBrepFromStlPath(const std::string& path, std::string& err) {
    if (path.empty()) {
        err = "STL path is empty";
        return nullptr;
    }
    const fs::path fpath = ff::pathFromUtf8(path);
    std::error_code ec;
    if (!fs::is_regular_file(fpath, ec)) {
        err = "STL file does not exist: " + path;
        return nullptr;
    }
    SmContext* ctx = SmApiGetOrCreateContext();
    if (!ctx) {
        err = "Failed to initialize SMLib context";
        return nullptr;
    }
    SmPolyBrep* raw = nullptr;
    const SmFileType ftype = detectStlFileType(fpath);
#ifdef _WIN32
    const std::wstring wpath = fpath.wstring();
    SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return SmPolyBrep::ReadFromSTLFile(*ctx, wpath.c_str(), raw, ftype, FALSE, 1);
    });
    if (st != SM_SUCCESS || !raw) {
        const SmFileType alt = (ftype == SM_BINARY) ? SM_ASCII : SM_BINARY;
        raw = nullptr;
        st = ff::seh::guardStatus<SmStatus>([&] {
            return SmPolyBrep::ReadFromSTLFile(*ctx, wpath.c_str(), raw, alt, FALSE, 1);
        });
    }
#else
    SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
        return SmPolyBrep::ReadFromSTLFile(*ctx, path.c_str(), raw, ftype, FALSE, 1);
    });
    if (st != SM_SUCCESS || !raw) {
        const SmFileType alt = (ftype == SM_BINARY) ? SM_ASCII : SM_BINARY;
        raw = nullptr;
        st = ff::seh::guardStatus<SmStatus>([&] {
            return SmPolyBrep::ReadFromSTLFile(*ctx, path.c_str(), raw, alt, FALSE, 1);
        });
    }
#endif
    if (st != SM_SUCCESS || !raw) {
        err = "SmPolyBrep::ReadFromSTLFile failed (" + sm::statusToString(st) + ")";
        return nullptr;
    }
    return std::unique_ptr<SmPolyBrep>(raw);
}

std::unique_ptr<SmPolyBrep> clonePolyBrep(const SmPolyBrep* src, std::string& err) {
    if (!src) {
        err = "Null SmPolyBrep source";
        return nullptr;
    }
    SmPolyBrep* raw = nullptr;
    const SmApiStatus st = ff::seh::guardStatus([&] {
        return SmApiPolyBrepCopy(src, raw);
    });
    if (st != SM_SUCCESS || !raw) {
        err = "SmApiPolyBrepCopy failed (" + sm::statusToString(st) + ")";
        return nullptr;
    }
    return std::unique_ptr<SmPolyBrep>(raw);
}

struct PolyStlStats {
    bool isManifoldSolid = false;
    uint32_t triCount = 0;
    uint32_t openEdges = 0;
    uint32_t nonManifoldEdges = 0;
    uint32_t shellCount = 0;
    double areaM2 = 0.0;
    double volumeM3 = 0.0;
};

PolyStlStats inspectPolyBrep(const SmPolyBrep* poly) {
    PolyStlStats s;
    if (!poly) return s;
    SmBoolean manifold = FALSE;
    const SmApiStatus mst = ff::seh::guardStatus([&] {
        return SmApiPolyBrepIsManifoldSolid(poly, manifold);
    });
    if (mst == SM_SUCCESS) {
        s.isManifoldSolid = (manifold == TRUE);
    }
    s.openEdges = static_cast<uint32_t>(poly->GetNumberLaminaPolyEdges());
    SmTArray<SmPolyEdge*> nonManifold;
    poly->GetNonManifoldPolyEdges(nonManifold);
    s.nonManifoldEdges = static_cast<uint32_t>(nonManifold.GetSize());

    SmTArray<SmPolyFace*> faces;
    poly->GetPolyFaces(faces);
    s.triCount = static_cast<uint32_t>(faces.GetSize());

    SmTArray<SmPolyShell*> shells;
    poly->GetPolyShells(shells);
    s.shellCount = static_cast<uint32_t>(shells.GetSize());
    if (s.shellCount == 0 && s.triCount > 0) s.shellCount = 1;

    double area = 0.0;
    double vol = 0.0;
    double mass = 0.0;
    SmPoint3d centroid;
    SmVector3d moi;
    SmVector3d poi;
    const SmApiStatus mpSt = ff::seh::guardStatus([&] {
        return SmApiPolyBrepComputeMassProperties(
            poly, 1.0, SmPoint3d(0.0, 0.0, 0.0), area, vol, mass, centroid, moi, poi
        );
    });
    if (mpSt == SM_SUCCESS) {
        s.areaM2 = area;
        s.volumeM3 = vol;
    } else {
        SmPoint3d c;
        double a = 0.0;
        const SmStatus acSt = ff::seh::guardStatus<SmStatus>([&] {
            return const_cast<SmPolyBrep*>(poly)->ComputeAreaCentroid(a, c);
        });
        if (acSt == SM_SUCCESS) {
            s.areaM2 = a;
        }
    }
    return s;
}

void appendPolyBrepToCadm(const SmPolyBrep* poly, uint32_t faceId, CadmMeshData& out) {
    if (!poly) return;
    SmTArray<SmPolyFace*> faces;
    poly->GetPolyFaces(faces);
    const ULONG nf = faces.GetSize();
    std::unordered_set<uint64_t> seenEdges;
    std::vector<ff::modeling::TessTriOut> tris;
    for (ULONG i = 0; i < nf; ++i) {
        SmPolyFace* pf = faces[i];
        if (!pf) continue;
        tris.clear();
        ff::modeling::triangulatePolyFaceToTris(pf, pf->GetOriginalFace(), tris);
        for (const auto& tri : tris) {
            const uint32_t vbase = out.numVerts();
            for (int k = 0; k < 3; ++k) {
                out.positions.push_back(static_cast<float>(tri.p[k].x()));
                out.positions.push_back(static_cast<float>(tri.p[k].y()));
                out.positions.push_back(static_cast<float>(tri.p[k].z()));
                out.normals.push_back(static_cast<float>(tri.n[k].x()));
                out.normals.push_back(static_cast<float>(tri.n[k].y()));
                out.normals.push_back(static_cast<float>(tri.n[k].z()));
            }
            out.indices.push_back(vbase);
            out.indices.push_back(vbase + 1u);
            out.indices.push_back(vbase + 2u);
            out.triFaceIds.push_back(faceId);
            for (int k = 0; k < 3; ++k) {
                const uint32_t a = vbase + static_cast<uint32_t>(k);
                const uint32_t b = vbase + static_cast<uint32_t>((k + 1) % 3);
                const uint64_t ek = (static_cast<uint64_t>(std::min(a, b)) << 32) | static_cast<uint64_t>(std::max(a, b));
                if (seenEdges.insert(ek).second) {
                    out.edgeIndices.push_back(a);
                    out.edgeIndices.push_back(b);
                }
            }
        }
    }
}

void writePolyShellsCadm(
    const std::vector<std::unique_ptr<SmPolyBrep>>& shells,
    CadmMeshData& outMesh,
    std::vector<uint8_t>& outBytes,
    std::vector<std::string>& outPatchNames
) {
    outMesh = CadmMeshData{};
    outMesh.chunkId = 200;
    outPatchNames.clear();
    uint32_t fid = 1;
    for (const auto& sh : shells) {
        appendPolyBrepToCadm(sh.get(), fid, outMesh);
        outPatchNames.push_back("stlShell_" + std::to_string(fid));
        ++fid;
    }
    outMesh.numFaces = static_cast<uint32_t>(shells.size());
    outMesh.recomputeBbox();
    outBytes = outMesh.encodeCadmV1(true);
}

void fillStlResponse(const PolyStlStats& s, const std::string& note, ff::cad::CadRpcResponseT& resp) {
    resp.ok = true;
    resp.httpStatus = 200;
    resp.isSolid = s.isManifoldSolid;
    resp.openEdgeCount = s.openEdges;
    resp.stlOpenEdges = s.openEdges;
    resp.stlNonManifoldEdges = s.nonManifoldEdges;
    resp.stlShellCount = s.shellCount;
    resp.stlTriCount = s.triCount;
    resp.faceCount = s.triCount;
    resp.areaM2 = s.areaM2;
    resp.volumeM3 = s.volumeM3;
    resp.note = note;
}

}

bool SmlibSession::Impl::tryHandlePolyStlOpLocked(
    ff::cad::CadOpCode opCode,
    const ff::cad::CadOpParamsT& params,
    ff::cad::CadRpcResponseT& resp,
    std::string& err,
    bool& handled
) {
    handled = false;
    const bool isStlOp =
        opCode == ff::cad::CadOpCode::StlCheck ||
        opCode == ff::cad::CadOpCode::StlAutoFix ||
        opCode == ff::cad::CadOpCode::StlSplitShells ||
        opCode == ff::cad::CadOpCode::StlDecimate ||
        opCode == ff::cad::CadOpCode::StlSmooth;
    if (!isStlOp) return true;
    handled = true;

    std::unique_ptr<SmPolyBrep> working;
    if (!polyStlShells_.empty() && (params.path.empty() || params.path == activeStlPath_)) {
        working = clonePolyBrep(polyStlShells_.front().get(), err);
        if (!working) return false;
    } else if ((params.path.empty() || params.path == activeStlPath_) && lastMesh_.indices.size() >= 3) {
        if (!buildPolyBrepFromCadm(lastMesh_, working) || !working) {
            err = "Failed to construct SmPolyBrep from active mesh";
            return false;
        }
    } else if (!params.path.empty()) {
        working = loadPolyBrepFromStlPath(params.path, err);
        if (!working) return false;
        activeStlPath_ = params.path;
    } else if (!activeStlPath_.empty()) {
        working = loadPolyBrepFromStlPath(activeStlPath_, err);
        if (!working) return false;
    } else {
        err = "No active STL surface mesh loaded";
        return false;
    }

    if (opCode == ff::cad::CadOpCode::StlCheck) {
        const PolyStlStats s = inspectPolyBrep(working.get());
        polyStlShells_.clear();
        polyStlShells_.push_back(std::move(working));
        fillStlResponse(s, "StlCheck: tris=" + std::to_string(s.triCount) + " open=" + std::to_string(s.openEdges) + " nonManifold=" + std::to_string(s.nonManifoldEdges) + " shells=" + std::to_string(s.shellCount), resp);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::StlAutoFix) {
        const SmStatus ast = ff::seh::guardStatus<SmStatus>([&] {
            working->RemoveDegenerateFaces();
            working->RemoveCoincidentFaces();
            working->RemoveInternalFaces();
            working->OrientedStitchWithCleanup(FALSE, nullptr, TRUE, FALSE);
            working->FillLaminaHoles();
            working->CleanSolidMesh(FALSE);
            return SM_SUCCESS;
        });
        if (ast != SM_SUCCESS) {
            err = "SmPolyBrep auto-fix failed (" + sm::statusToString(ast) + ")";
            return false;
        }

        const PolyStlStats s = inspectPolyBrep(working.get());
        polyStlShells_.clear();
        polyStlShells_.push_back(std::move(working));
        writePolyShellsCadm(polyStlShells_, lastMesh_, resp.cadmBytes, resp.patchNames);
        currentCadm_ = resp.cadmBytes;
        fillStlResponse(s, "StlAutoFix: tris=" + std::to_string(s.triCount) + " open=" + std::to_string(s.openEdges) + " manifold=" + std::string(s.isManifoldSolid ? "true" : "false"), resp);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::StlSplitShells) {
        SmTArray<SmPolyBrep*> rawShells;
        const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
            return working->MakePolyBrepsFromShells(rawShells, TRUE);
        });
        std::vector<std::unique_ptr<SmPolyBrep>> nextShells;
        if (st == SM_SUCCESS && rawShells.GetSize() > 0) {
            nextShells.reserve(rawShells.GetSize());
            for (ULONG i = 0; i < rawShells.GetSize(); ++i) {
                if (rawShells[i]) nextShells.emplace_back(rawShells[i]);
            }
        } else {
            nextShells.push_back(std::move(working));
        }

        PolyStlStats total;
        total.shellCount = static_cast<uint32_t>(nextShells.size());
        total.isManifoldSolid = true;
        for (const auto& sh : nextShells) {
            const PolyStlStats one = inspectPolyBrep(sh.get());
            total.triCount += one.triCount;
            total.openEdges += one.openEdges;
            total.nonManifoldEdges += one.nonManifoldEdges;
            total.areaM2 += one.areaM2;
            total.volumeM3 += one.volumeM3;
            total.isManifoldSolid = total.isManifoldSolid && one.isManifoldSolid;
        }
        polyStlShells_ = std::move(nextShells);
        writePolyShellsCadm(polyStlShells_, lastMesh_, resp.cadmBytes, resp.patchNames);
        currentCadm_ = resp.cadmBytes;
        fillStlResponse(total, "StlSplitShells: shells=" + std::to_string(total.shellCount) + " tris=" + std::to_string(total.triCount), resp);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::StlDecimate) {
        const double ratio = std::clamp(params.targetRatio, 0.05, 0.95);
        SmPolyDecimate decimator(working.get(), ratio, 0.0, FALSE, 30.0, 1.0, 1.0);
        const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
            return decimator.DoQuadricDecimation();
        });
        if (st != SM_SUCCESS) {
            err = "SmPolyDecimate::DoQuadricDecimation failed (" + sm::statusToString(st) + ")";
            return false;
        }
        const PolyStlStats s = inspectPolyBrep(working.get());
        polyStlShells_.clear();
        polyStlShells_.push_back(std::move(working));
        writePolyShellsCadm(polyStlShells_, lastMesh_, resp.cadmBytes, resp.patchNames);
        currentCadm_ = resp.cadmBytes;
        fillStlResponse(s, "StlDecimate: tris=" + std::to_string(s.triCount) + " ratio=" + std::to_string(ratio), resp);
        return true;
    }

    if (opCode == ff::cad::CadOpCode::StlSmooth) {
        SmTArray<SmPolyFace*> faces;
        working->GetPolyFaces(faces);
        const ULONG iters = static_cast<ULONG>(std::clamp<uint32_t>(params.iterations, 1u, 50u));
        const SmStatus st = ff::seh::guardStatus<SmStatus>([&] {
            return working->SmoothPolygons(faces, iters, 0.5);
        });
        if (st != SM_SUCCESS) {
            err = "SmPolyBrep::SmoothPolygons failed (" + sm::statusToString(st) + ")";
            return false;
        }
        const PolyStlStats s = inspectPolyBrep(working.get());
        polyStlShells_.clear();
        polyStlShells_.push_back(std::move(working));
        writePolyShellsCadm(polyStlShells_, lastMesh_, resp.cadmBytes, resp.patchNames);
        currentCadm_ = resp.cadmBytes;
        fillStlResponse(s, "StlSmooth: tris=" + std::to_string(s.triCount) + " iters=" + std::to_string(iters), resp);
        return true;
    }

    return true;
}

}
