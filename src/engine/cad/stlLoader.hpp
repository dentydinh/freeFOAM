#pragma once

#include "cadmEncoder.hpp"
#include "engineCommon.hpp"
#ifndef EIGEN_MPL2_ONLY
#define EIGEN_MPL2_ONLY
#endif
#include <Eigen/Dense>

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <limits>
#include <queue>
#include <sstream>
#include <string>
#include <unordered_map>
#include <vector>

namespace ff {

struct StlDiagnostics {
    bool isAscii = false;
    bool isMultiSolid = false;
    bool watertight = false;
    uint32_t triCount = 0;
    uint32_t vertexCount = 0;
    uint32_t openEdges = 0;
    uint32_t nonManifoldEdges = 0;
    uint32_t connectedShells = 0;
    std::array<float, 3> bboxMin = {0.0f, 0.0f, 0.0f};
    std::array<float, 3> bboxMax = {0.0f, 0.0f, 0.0f};
    std::vector<std::string> solidNames;
};

inline bool isBinaryStlBytes(const uint8_t* data, size_t size, uint32_t& outTriCount) {
    outTriCount = 0;
    if (!data || size < 84) return false;
    uint32_t nTris = 0;
    std::memcpy(&nTris, data + 80, sizeof(uint32_t));
    const uint64_t expected = 84ULL + static_cast<uint64_t>(nTris) * 50ULL;
    if (expected == static_cast<uint64_t>(size) && nTris > 0) {
        outTriCount = nTris;
        return true;
    }
    return false;
}

inline bool isBinaryStlFile(const std::filesystem::path& path, uint32_t* outTriCount = nullptr) {
    std::error_code ec;
    const uintmax_t fsize = std::filesystem::file_size(path, ec);
    if (ec || fsize < 84) return false;
    std::ifstream ifs(path, std::ios::binary);
    if (!ifs) return false;
    uint8_t hdr[84];
    ifs.read(reinterpret_cast<char*>(hdr), 84);
    if (ifs.gcount() != 84) return false;
    uint32_t nTris = 0;
    std::memcpy(&nTris, hdr + 80, sizeof(uint32_t));
    const uint64_t expected = 84ULL + static_cast<uint64_t>(nTris) * 50ULL;
    if (expected == static_cast<uint64_t>(fsize) && nTris > 0) {
        if (outTriCount) *outTriCount = nTris;
        return true;
    }
    return false;
}

namespace detail {

inline Eigen::Vector3f normalizedOrZ(const Eigen::Vector3f& v) {
    const float len = v.norm();
    if (len >= 1e-12f) {
        return v / len;
    }
    return Eigen::Vector3f::UnitZ();
}

struct QuantKey {
    int64_t x, y, z;
    bool operator==(const QuantKey& o) const { return x == o.x && y == o.y && z == o.z; }
};

struct QuantKeyHash {
    size_t operator()(const QuantKey& k) const noexcept {
        uint64_t h = static_cast<uint64_t>(k.x) * 73856093ULL ^
                     static_cast<uint64_t>(k.y) * 19349663ULL ^
                     static_cast<uint64_t>(k.z) * 83492791ULL;
        return static_cast<size_t>(h);
    }
};

struct EdgeKey {
    uint32_t a, b;
    bool operator==(const EdgeKey& o) const { return a == o.a && b == o.b; }
};

struct EdgeKeyHash {
    size_t operator()(const EdgeKey& e) const noexcept {
        return static_cast<size_t>(packEdgeKey(e.a, e.b));
    }
};

inline EdgeKey makeEdge(uint32_t u, uint32_t v) {
    return u < v ? EdgeKey{u, v} : EdgeKey{v, u};
}

inline std::string trimCopy(const std::string& s) {
    return trimStr(s);
}

struct RawStlData {
    bool anyAscii = false;
    std::vector<Eigen::Vector3f> triVerts;
    std::vector<uint32_t> triSolidIdx;
    std::vector<std::string> solidNames;
};

inline bool parseSingleStlFile(
    const std::string& path,
    RawStlData& acc,
    std::string& err
) {
    std::ifstream ifs(pathFromUtf8(path), std::ios::binary | std::ios::ate);
    if (!ifs) {
        err = "cannot open STL file: " + path;
        return false;
    }
    const std::streamsize fileSize = ifs.tellg();
    if (fileSize < 15) {
        err = "STL file too small: " + path;
        return false;
    }
    ifs.seekg(0, std::ios::beg);
    std::vector<uint8_t> raw(static_cast<size_t>(fileSize));
    if (!ifs.read(reinterpret_cast<char*>(raw.data()), fileSize)) {
        err = "failed reading STL file: " + path;
        return false;
    }

    const std::string fileStem = pathToUtf8(pathFromUtf8(path).stem());
    const std::string fallbackName = fileStem.empty() ? "stlBody" : fileStem;

    uint32_t binTris = 0;
    if (isBinaryStlBytes(raw.data(), raw.size(), binTris)) {
        const uint32_t solidId = static_cast<uint32_t>(acc.solidNames.size());
        acc.solidNames.push_back(fallbackName);
        acc.triVerts.reserve(acc.triVerts.size() + static_cast<size_t>(binTris) * 3);
        acc.triSolidIdx.reserve(acc.triSolidIdx.size() + static_cast<size_t>(binTris));
        const uint8_t* ptr = raw.data() + 84;
        for (uint32_t t = 0; t < binTris; ++t) {
            float floats[12];
            std::memcpy(floats, ptr, 48);
            acc.triVerts.push_back({floats[3], floats[4], floats[5]});
            acc.triVerts.push_back({floats[6], floats[7], floats[8]});
            acc.triVerts.push_back({floats[9], floats[10], floats[11]});
            acc.triSolidIdx.push_back(solidId);
            ptr += 50;
        }
        return true;
    }

    acc.anyAscii = true;
    std::string text(reinterpret_cast<const char*>(raw.data()), raw.size());
    std::istringstream iss(text);
    std::string line;
    uint32_t currentSolid = UINT32_MAX;
    int triVertInFacet = 0;
    Eigen::Vector3f facetV[3]{};
    uint32_t unnamedCounter = 1;

    while (std::getline(iss, line)) {
        std::string trimmed = trimCopy(line);
        if (trimmed.empty()) continue;

        if (trimmed.rfind("solid", 0) == 0 && (trimmed.size() == 5 || trimmed[5] == ' ' || trimmed[5] == '\t')) {
            std::string sname = trimCopy(trimmed.substr(5));
            if (sname.empty()) {
                sname = (unnamedCounter == 1) ? fallbackName : (fallbackName + "_" + std::to_string(unnamedCounter));
                ++unnamedCounter;
            }
            currentSolid = static_cast<uint32_t>(acc.solidNames.size());
            acc.solidNames.push_back(sname);
            triVertInFacet = 0;
            continue;
        }

        if (trimmed.rfind("vertex", 0) == 0 && (trimmed.size() > 6 && (trimmed[6] == ' ' || trimmed[6] == '\t'))) {
            const char* p = trimmed.c_str() + 6;
            char* endPtr = nullptr;
            const float vx = std::strtof(p, &endPtr);
            bool ok = (endPtr != p);
            p = endPtr;
            const float vy = ok ? std::strtof(p, &endPtr) : 0.0f;
            ok = ok && (endPtr != p);
            p = endPtr;
            const float vz = ok ? std::strtof(p, &endPtr) : 0.0f;
            ok = ok && (endPtr != p);
            if (ok) {
                const Eigen::Vector3f v(vx, vy, vz);
                if (currentSolid == UINT32_MAX) {
                    currentSolid = static_cast<uint32_t>(acc.solidNames.size());
                    acc.solidNames.push_back(fallbackName);
                }
                facetV[triVertInFacet++] = v;
                if (triVertInFacet == 3) {
                    acc.triVerts.push_back(facetV[0]);
                    acc.triVerts.push_back(facetV[1]);
                    acc.triVerts.push_back(facetV[2]);
                    acc.triSolidIdx.push_back(currentSolid);
                    triVertInFacet = 0;
                }
            }
        }
    }

    return true;
}

inline void analyzeStlTopology(
    const RawStlData& raw,
    double scale,
    const std::string& originMode,
    std::vector<Eigen::Vector3f>& scaledTriVerts,
    std::vector<Eigen::Vector3f>& weldedPts,
    std::vector<std::array<uint32_t, 3>>& weldedTris,
    std::vector<Eigen::Vector3f>& triNormals,
    std::unordered_map<EdgeKey, std::vector<uint32_t>, EdgeKeyHash>& edgeTris,
    StlDiagnostics& diag
) {
    const size_t triCount = raw.triVerts.size() / 3;
    const double sd = (std::isfinite(scale) && scale > 1e-12) ? scale : 1.0;

    Eigen::Vector3d rmin = Eigen::Vector3d::Constant(std::numeric_limits<double>::infinity());
    Eigen::Vector3d rmax = Eigen::Vector3d::Constant(-std::numeric_limits<double>::infinity());
    for (const auto& p : raw.triVerts) {
        const Eigen::Vector3d pd = p.cast<double>();
        rmin = rmin.cwiseMin(pd);
        rmax = rmax.cwiseMax(pd);
    }

    Eigen::Vector3d shift = Eigen::Vector3d::Zero();
    if (originMode == "center") {
        shift = -0.5 * (rmin + rmax) * sd;
    } else if (originMode == "minZ") {
        shift = Eigen::Vector3d(
            -0.5 * (rmin.x() + rmax.x()) * sd,
            -0.5 * (rmin.y() + rmax.y()) * sd,
            -rmin.z() * sd
        );
    }

    std::vector<Eigen::Vector3d> scaledD(raw.triVerts.size());
    scaledTriVerts.resize(raw.triVerts.size());
    for (size_t i = 0; i < raw.triVerts.size(); ++i) {
        scaledD[i] = raw.triVerts[i].cast<double>() * sd + shift;
        scaledTriVerts[i] = scaledD[i].cast<float>();
    }

    const Eigen::Vector3d span = (rmax - rmin) * sd;
    const double extent = std::max(span.maxCoeff(), 1e-6);
    const double invQuant = 1.0 / (extent * 1e-5);

    std::unordered_map<QuantKey, uint32_t, QuantKeyHash> weldedMap;
    weldedMap.reserve(triCount);
    weldedPts.clear();
    weldedTris.resize(triCount);
    triNormals.resize(triCount);

    for (size_t t = 0; t < triCount; ++t) {
        const Eigen::Vector3d n64 = (scaledD[t * 3 + 1] - scaledD[t * 3 + 0]).cross(scaledD[t * 3 + 2] - scaledD[t * 3 + 0]);
        const double nLen = n64.norm();
        triNormals[t] = (std::isfinite(nLen) && nLen > 1e-12) ? Eigen::Vector3f((n64 / nLen).cast<float>()) : Eigen::Vector3f::UnitZ();

        for (int k = 0; k < 3; ++k) {
            const auto& p = scaledTriVerts[t * 3 + k];
            QuantKey qk{
                static_cast<int64_t>(std::llround(static_cast<double>(p.x()) * invQuant)),
                static_cast<int64_t>(std::llround(static_cast<double>(p.y()) * invQuant)),
                static_cast<int64_t>(std::llround(static_cast<double>(p.z()) * invQuant)),
            };
            auto it = weldedMap.find(qk);
            if (it == weldedMap.end()) {
                uint32_t id = static_cast<uint32_t>(weldedPts.size());
                weldedMap.emplace(qk, id);
                weldedPts.push_back(p);
                weldedTris[t][k] = id;
            } else {
                weldedTris[t][k] = it->second;
            }
        }
    }

    edgeTris.clear();
    edgeTris.reserve(triCount * 2);
    for (uint32_t t = 0; t < static_cast<uint32_t>(triCount); ++t) {
        const auto& tri = weldedTris[t];
        if (tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0]) continue;
        edgeTris[makeEdge(tri[0], tri[1])].push_back(t);
        edgeTris[makeEdge(tri[1], tri[2])].push_back(t);
        edgeTris[makeEdge(tri[2], tri[0])].push_back(t);
    }

    uint32_t openE = 0;
    uint32_t nonManifoldE = 0;
    std::vector<std::vector<uint32_t>> triAdj(triCount);
    for (const auto& [ek, list] : edgeTris) {
        if (list.size() == 1) {
            ++openE;
        } else if (list.size() == 2) {
            triAdj[list[0]].push_back(list[1]);
            triAdj[list[1]].push_back(list[0]);
        } else if (list.size() > 2) {
            ++nonManifoldE;
            for (size_t i = 0; i < list.size(); ++i) {
                for (size_t j = i + 1; j < list.size(); ++j) {
                    triAdj[list[i]].push_back(list[j]);
                    triAdj[list[j]].push_back(list[i]);
                }
            }
        }
    }

    std::vector<uint8_t> visited(triCount, 0);
    uint32_t shells = 0;
    std::queue<uint32_t> q;
    for (uint32_t t = 0; t < static_cast<uint32_t>(triCount); ++t) {
        if (visited[t]) continue;
        ++shells;
        visited[t] = 1;
        q.push(t);
        while (!q.empty()) {
            uint32_t cur = q.front();
            q.pop();
            for (uint32_t nb : triAdj[cur]) {
                if (!visited[nb]) {
                    visited[nb] = 1;
                    q.push(nb);
                }
            }
        }
    }

    diag.isAscii = raw.anyAscii;
    diag.triCount = static_cast<uint32_t>(triCount);
    diag.vertexCount = static_cast<uint32_t>(weldedPts.size());
    diag.openEdges = openE;
    diag.nonManifoldEdges = nonManifoldE;
    diag.watertight = (triCount > 0 && openE == 0 && nonManifoldE == 0);
    diag.connectedShells = shells;
    diag.bboxMin = {static_cast<float>(rmin.x()), static_cast<float>(rmin.y()), static_cast<float>(rmin.z())};
    diag.bboxMax = {static_cast<float>(rmax.x()), static_cast<float>(rmax.y()), static_cast<float>(rmax.z())};
    diag.solidNames = raw.solidNames;
    diag.isMultiSolid = (raw.solidNames.size() > 1 || shells > 1);
}

}

inline bool probeStlFiles(
    const std::vector<std::string>& paths,
    StlDiagnostics& outDiag,
    std::string& err
) {
    if (paths.empty()) {
        err = "no STL paths provided";
        return false;
    }
    detail::RawStlData raw;
    for (const auto& p : paths) {
        if (!detail::parseSingleStlFile(p, raw, err)) {
            return false;
        }
    }
    if (raw.triVerts.size() < 3) {
        err = "no triangles found in STL";
        return false;
    }
    std::vector<Eigen::Vector3f> scaled, weldedPts, triNormals;
    std::vector<std::array<uint32_t, 3>> weldedTris;
    std::unordered_map<detail::EdgeKey, std::vector<uint32_t>, detail::EdgeKeyHash> edgeTris;
    detail::analyzeStlTopology(raw, 1.0, "keep", scaled, weldedPts, weldedTris, triNormals, edgeTris, outDiag);
    return true;
}

inline bool loadStlFilesToCadm(
    const std::vector<std::string>& paths,
    double scale,
    double featureAngleDeg,
    bool keepStlSolids,
    const std::string& originMode,
    CadmMeshData& out,
    std::vector<std::string>& outPatchNames,
    StlDiagnostics& outDiag,
    std::string& err
) {
    if (paths.empty()) {
        err = "no STL paths provided";
        return false;
    }
    detail::RawStlData raw;
    for (const auto& p : paths) {
        if (!detail::parseSingleStlFile(p, raw, err)) {
            return false;
        }
    }
    const size_t triCount = raw.triVerts.size() / 3;
    if (triCount == 0) {
        err = "no triangles found in STL";
        return false;
    }

    std::vector<Eigen::Vector3f> scaledVerts, weldedPts, triNormals;
    std::vector<std::array<uint32_t, 3>> weldedTris;
    std::unordered_map<detail::EdgeKey, std::vector<uint32_t>, detail::EdgeKeyHash> edgeTris;
    detail::analyzeStlTopology(
        raw, scale, originMode, scaledVerts, weldedPts, weldedTris, triNormals, edgeTris, outDiag
    );

    const float angleRad = static_cast<float>(std::clamp(featureAngleDeg, 1.0, 179.0) * 3.14159265358979323846 / 180.0);
    const float cosCrease = std::cos(angleRad);

    const bool useNamedSolids = keepStlSolids && (raw.solidNames.size() > 1);
    std::vector<uint32_t> faceIds(triCount, 0);
    std::vector<detail::EdgeKey> sharpEdges;
    outPatchNames.clear();

    if (useNamedSolids) {
        for (size_t t = 0; t < triCount; ++t) {
            faceIds[t] = raw.triSolidIdx[t] + 1;
        }
        outPatchNames = raw.solidNames;
        for (const auto& [ek, list] : edgeTris) {
            if (list.size() == 2) {
                const bool diffSolid = (raw.triSolidIdx[list[0]] != raw.triSolidIdx[list[1]]);
                const float d = triNormals[list[0]].dot(triNormals[list[1]]);
                if (diffSolid || d < cosCrease) {
                    sharpEdges.push_back(ek);
                }
            } else {
                sharpEdges.push_back(ek);
            }
        }
    } else {
        std::vector<std::vector<uint32_t>> smoothAdj(triCount);
        for (const auto& [ek, list] : edgeTris) {
            if (list.size() == 2) {
                const float d = triNormals[list[0]].dot(triNormals[list[1]]);
                if (d >= cosCrease) {
                    smoothAdj[list[0]].push_back(list[1]);
                    smoothAdj[list[1]].push_back(list[0]);
                } else {
                    sharpEdges.push_back(ek);
                }
            } else {
                sharpEdges.push_back(ek);
            }
        }

        uint32_t nextFid = 1;
        std::queue<uint32_t> q;
        for (uint32_t t = 0; t < static_cast<uint32_t>(triCount); ++t) {
            if (faceIds[t] != 0) continue;
            const uint32_t fid = nextFid++;
            faceIds[t] = fid;
            q.push(t);
            while (!q.empty()) {
                uint32_t cur = q.front();
                q.pop();
                for (uint32_t nb : smoothAdj[cur]) {
                    if (faceIds[nb] == 0) {
                        faceIds[nb] = fid;
                        q.push(nb);
                    }
                }
            }
        }
    }

    uint32_t maxFid = 1;
    for (uint32_t fid : faceIds) maxFid = std::max(maxFid, fid);

    out = CadmMeshData{};
    out.numFaces = maxFid;
    out.positions.reserve(triCount * 9 + sharpEdges.size() * 6);
    out.normals.reserve(triCount * 9 + sharpEdges.size() * 6);
    out.indices.reserve(triCount * 3);
    out.triFaceIds = std::move(faceIds);

    for (size_t t = 0; t < triCount; ++t) {
        const auto n = triNormals[t];
        const uint32_t base = static_cast<uint32_t>(t * 3);
        for (int k = 0; k < 3; ++k) {
            const auto& p = scaledVerts[t * 3 + k];
            out.positions.push_back(p.x());
            out.positions.push_back(p.y());
            out.positions.push_back(p.z());
            out.normals.push_back(n.x());
            out.normals.push_back(n.y());
            out.normals.push_back(n.z());
            out.indices.push_back(base + k);
        }
    }

    out.edgeIndices.reserve(sharpEdges.size() * 2);
    for (const auto& ek : sharpEdges) {
        const uint32_t i0 = out.numVerts();
        const auto& pa = weldedPts[ek.a];
        const auto& pb = weldedPts[ek.b];
        out.positions.push_back(pa.x()); out.positions.push_back(pa.y()); out.positions.push_back(pa.z());
        out.normals.push_back(0.0f); out.normals.push_back(0.0f); out.normals.push_back(1.0f);

        const uint32_t i1 = out.numVerts();
        out.positions.push_back(pb.x()); out.positions.push_back(pb.y()); out.positions.push_back(pb.z());
        out.normals.push_back(0.0f); out.normals.push_back(0.0f); out.normals.push_back(1.0f);

        out.edgeIndices.push_back(i0);
        out.edgeIndices.push_back(i1);
    }

    out.recomputeBbox();
    return true;
}

}
