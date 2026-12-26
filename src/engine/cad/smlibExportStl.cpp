#include "smlibModelingHelpers.hpp"
#include "engineCommon.hpp"
#include "smlibMath.hpp"

#include <algorithm>
#include <cmath>
#include <fstream>
#include <memory>
#include <sstream>
#include <unordered_map>
#include <unordered_set>

namespace ff {

struct NamedPatchStlSpec {
    std::string name;
    std::vector<uint32_t> faceIds;
};

struct StlTri {
    Eigen::Vector3d n;
    Eigen::Vector3d p0;
    Eigen::Vector3d p1;
    Eigen::Vector3d p2;
};

static std::vector<NamedPatchStlSpec> parsePatchSpec(const std::string& spec) {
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

static void writeStlFacet(std::ofstream& ofs, const StlTri& t) {
    ofs << "  facet normal " << ff::formatCleanDouble(t.n.x()) << ' '
        << ff::formatCleanDouble(t.n.y()) << ' ' << ff::formatCleanDouble(t.n.z()) << "\n"
        << "    outer loop\n"
        << "      vertex " << ff::formatCleanDouble(t.p0.x()) << ' '
        << ff::formatCleanDouble(t.p0.y()) << ' ' << ff::formatCleanDouble(t.p0.z()) << "\n"
        << "      vertex " << ff::formatCleanDouble(t.p1.x()) << ' '
        << ff::formatCleanDouble(t.p1.y()) << ' ' << ff::formatCleanDouble(t.p1.z()) << "\n"
        << "      vertex " << ff::formatCleanDouble(t.p2.x()) << ' '
        << ff::formatCleanDouble(t.p2.y()) << ' ' << ff::formatCleanDouble(t.p2.z()) << "\n"
        << "    endloop\n"
        << "  endfacet\n";
}

bool SmlibSession::Impl::exportNamedStlLocked(
    const std::string& path,
    double angleDeg,
    const std::string& patchSpec,
    const std::vector<uint32_t>& hiddenBodies,
    size_t& outTriCount,
    std::string& err
) {
    outTriCount = 0;
    if (bodies_.empty()) {
        err = "No active SMLib B-Rep bodies to tessellate";
        return false;
    }

    const double effAngle = std::clamp(angleDeg > 0.0 ? angleDeg : 3.0, 1.0, 15.0);

    std::unordered_set<uint32_t> hiddenSet(hiddenBodies.begin(), hiddenBodies.end());
    std::unordered_map<uint32_t, std::vector<StlTri>> faceTris;
    std::vector<uint32_t> activeFaceOrder;

    uint32_t globalNextFid = 1;
    size_t activeBodiesCount = 0;
    for (const auto& entry : bodies_) {
        if (!entry.brep) continue;
        SmTArray<SmFace*> brepFaces;
        SmApiGetFaces(entry.brep.get(), brepFaces);
        const uint32_t firstFid = globalNextFid;
        std::unordered_map<const SmFace*, uint32_t> faceIdMap;
        for (ULONG i = 0; i < brepFaces.GetSize(); ++i) {
            const uint32_t fid = globalNextFid++;
            faceIdMap[brepFaces[i]] = fid;
            if (!hiddenSet.count(entry.bodyId)) {
                activeFaceOrder.push_back(fid);
            }
        }
        if (hiddenSet.count(entry.bodyId)) {
            continue;
        }
        ++activeBodiesCount;

        const SmTessellationParams params = ff::modeling::makeAdaptiveTessParams(
            entry.brep.get(), effAngle, 1e-4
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
        ff::modeling::logTessReport("STL:" + entry.name, report);
        if (st != SM_SUCCESS || !rawPoly) {
            err = "SmApiTessellate failed for body '" + entry.name + "' (" + sm::statusToString(st) + ")";
            return false;
        }
        std::unique_ptr<SmPolyBrep> poly(rawPoly);

        SmTArray<SmPolyFace*> pfaces;
        poly->GetPolyFaces(pfaces);
        std::vector<ff::modeling::TessTriOut> tris;
        for (ULONG i = 0; i < pfaces.GetSize(); ++i) {
            SmPolyFace* pf = pfaces[i];
            if (!pf) continue;
            uint32_t fid = firstFid;
            const SmFace* orig = pf->GetOriginalFace();
            if (orig) {
                auto it = faceIdMap.find(orig);
                if (it != faceIdMap.end()) {
                    fid = it->second;
                }
            }
            tris.clear();
            ff::modeling::triangulatePolyFaceToTris(pf, orig, tris);
            auto& bucket = faceTris[fid];
            for (const auto& tOut : tris) {
                StlTri tri;
                const Eigen::Vector3d e1 = tOut.p[1] - tOut.p[0];
                const Eigen::Vector3d e2 = tOut.p[2] - tOut.p[0];
                const Eigen::Vector3d cross = e1.cross(e2);
                const double cl = cross.norm();
                if (std::isfinite(cl) && cl > sm::kZeroEps) {
                    tri.n = cross / cl;
                } else {
                    tri.n = sm::safeNormalized(tOut.n[0] + tOut.n[1] + tOut.n[2], Eigen::Vector3d::UnitZ());
                }
                tri.p0 = tOut.p[0];
                tri.p1 = tOut.p[1];
                tri.p2 = tOut.p[2];
                bucket.push_back(tri);
            }
        }
    }

    const std::filesystem::path outPath = ff::pathFromUtf8(path);
    std::error_code ec;
    if (outPath.has_parent_path()) {
        std::filesystem::create_directories(outPath.parent_path(), ec);
    }
    std::ofstream ofs(outPath, std::ios::binary | std::ios::trunc);
    if (!ofs.is_open()) {
        err = "Failed to open STL output path: " + path;
        return false;
    }

    const auto groups = parsePatchSpec(patchSpec);
    std::unordered_set<uint32_t> assigned;
    for (const auto& g : groups) {
        ofs << "solid " << g.name << "\n";
        for (uint32_t fid : g.faceIds) {
            assigned.insert(fid);
            auto it = faceTris.find(fid);
            if (it == faceTris.end()) continue;
            for (const auto& tri : it->second) {
                writeStlFacet(ofs, tri);
                ++outTriCount;
            }
        }
        ofs << "endsolid " << g.name << "\n";
    }

    bool wroteUnassignedHeader = false;
    for (uint32_t fid : activeFaceOrder) {
        if (assigned.count(fid)) continue;
        auto it = faceTris.find(fid);
        if (it == faceTris.end() || it->second.empty()) continue;
        if (!wroteUnassignedHeader) {
            ofs << "solid wall\n";
            wroteUnassignedHeader = true;
        }
        for (const auto& tri : it->second) {
            writeStlFacet(ofs, tri);
            ++outTriCount;
        }
    }
    if (wroteUnassignedHeader) {
        ofs << "endsolid wall\n";
    }

    ofs.flush();
    if (activeBodiesCount == 0) {
        err = "All CAD bodies are suppressed (0 active bodies)";
        return false;
    }
    if (!ofs.good() || outTriCount == 0) {
        err = outTriCount == 0 ? "SMLib STL tessellation produced 0 triangles" : ("Failed writing STL: " + path);
        return false;
    }
    return true;
}

}
