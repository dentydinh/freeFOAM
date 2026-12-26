#pragma once

#include "cadmEncoder.hpp"
#include "vtkMeshBridge.hpp"

#include <Eigen/Dense>
#include <algorithm>
#include <array>
#include <atomic>
#include <cctype>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <unordered_set>
#include <vector>

#ifdef FREEFOAM_WITH_OPENMP
#include <omp.h>
#endif

namespace ff::fastSkin {

namespace fs = std::filesystem;

struct PatchRange {
    std::string name;
    std::string patchType;
    uint64_t startFace = 0;
    uint64_t nFaces = 0;
};

inline bool isAsciiFoamFile(const fs::path& p) {
    std::ifstream ifs(p, std::ios::binary);
    if (!ifs) return false;
    std::string head(2048, '\0');
    ifs.read(head.data(), static_cast<std::streamsize>(head.size()));
    head.resize(static_cast<size_t>(ifs.gcount()));
    if (head.find("format") != std::string::npos && head.find("binary") != std::string::npos) {
        return false;
    }
    return true;
}

inline std::vector<PatchRange> parseBoundaryRanges(const fs::path& boundaryPath, const std::function<bool(const std::string&)>& isExcluded) {
    std::vector<PatchRange> out;
    std::ifstream ifs(boundaryPath);
    if (!ifs) return out;
    std::ostringstream oss;
    oss << ifs.rdbuf();
    const std::string raw = oss.str();

    std::string clean;
    clean.reserve(raw.size());
    bool inLine = false;
    bool inBlock = false;
    for (size_t i = 0; i < raw.size(); ++i) {
        if (inLine) {
            if (raw[i] == '\n') { inLine = false; clean.push_back('\n'); }
            continue;
        }
        if (inBlock) {
            if (raw[i] == '*' && i + 1 < raw.size() && raw[i + 1] == '/') { inBlock = false; ++i; }
            continue;
        }
        if (raw[i] == '/' && i + 1 < raw.size() && raw[i + 1] == '/') { inLine = true; ++i; continue; }
        if (raw[i] == '/' && i + 1 < raw.size() && raw[i + 1] == '*') { inBlock = true; ++i; continue; }
        clean.push_back(raw[i]);
    }

    size_t pos = clean.find("FoamFile");
    if (pos != std::string::npos) {
        const size_t ob = clean.find('{', pos);
        if (ob != std::string::npos) {
            int depth = 1;
            size_t j = ob + 1;
            while (j < clean.size() && depth > 0) {
                if (clean[j] == '{') ++depth;
                else if (clean[j] == '}') --depth;
                ++j;
            }
            pos = j;
        }
    } else {
        pos = 0;
    }

    const size_t openParen = clean.find('(', pos);
    if (openParen == std::string::npos) return out;
    size_t i = openParen + 1;
    while (i < clean.size()) {
        while (i < clean.size() && std::isspace(static_cast<unsigned char>(clean[i]))) ++i;
        if (i >= clean.size() || clean[i] == ')') break;
        const size_t ns = i;
        while (i < clean.size() && !std::isspace(static_cast<unsigned char>(clean[i])) && clean[i] != '{' && clean[i] != ')') ++i;
        const std::string pname = clean.substr(ns, i - ns);
        const size_t ob = clean.find('{', i);
        if (ob == std::string::npos) break;
        int depth = 1;
        size_t j = ob + 1;
        while (j < clean.size() && depth > 0) {
            if (clean[j] == '{') ++depth;
            else if (clean[j] == '}') --depth;
            ++j;
        }
        const std::string body = clean.substr(ob + 1, (j > ob + 1) ? (j - ob - 2) : 0);
        i = j;
        if (pname.empty() || isExcluded(pname)) continue;

        PatchRange pr;
        pr.name = pname;
        pr.patchType = "patch";
        std::istringstream bss(body);
        std::string tok;
        while (bss >> tok) {
            if (tok == "type") {
                std::string val;
                if (bss >> val) {
                    if (!val.empty() && val.back() == ';') val.pop_back();
                    pr.patchType = val;
                }
            } else if (tok == "nFaces") {
                std::string val;
                if (bss >> val) {
                    if (!val.empty() && val.back() == ';') val.pop_back();
                    pr.nFaces = std::strtoull(val.c_str(), nullptr, 10);
                }
            } else if (tok == "startFace") {
                std::string val;
                if (bss >> val) {
                    if (!val.empty() && val.back() == ';') val.pop_back();
                    pr.startFace = std::strtoull(val.c_str(), nullptr, 10);
                }
            }
        }
        if (pr.nFaces > 0) out.push_back(std::move(pr));
    }
    return out;
}

inline bool readFastAsciiPoints(const fs::path& p, std::vector<float>& xyz) {
    std::ifstream ifs(p, std::ios::binary | std::ios::ate);
    if (!ifs) return false;
    const auto sz = ifs.tellg();
    if (sz <= 0) return false;
    std::string buf(static_cast<size_t>(sz), '\0');
    ifs.seekg(0);
    ifs.read(buf.data(), sz);

    const char* s = buf.data();
    const char* end = s + buf.size();
    const char* ff = std::strstr(s, "FoamFile");
    if (ff) {
        const char* ob = std::strchr(ff, '{');
        if (ob) {
            int depth = 1;
            const char* q = ob + 1;
            while (q < end && depth > 0) {
                if (*q == '{') ++depth;
                else if (*q == '}') --depth;
                ++q;
            }
            s = q;
        }
    }
    auto skipCommentsAndNonDigit = [&](const char*& cur) {
        while (cur < end) {
            if (cur + 1 < end && cur[0] == '/' && cur[1] == '/') {
                cur += 2;
                while (cur < end && *cur != '\n') ++cur;
                continue;
            }
            if (cur + 1 < end && cur[0] == '/' && cur[1] == '*') {
                cur += 2;
                while (cur + 1 < end && !(cur[0] == '*' && cur[1] == '/')) ++cur;
                if (cur + 1 < end) cur += 2;
                continue;
            }
            if (std::isdigit(static_cast<unsigned char>(*cur))) break;
            ++cur;
        }
    };
    skipCommentsAndNonDigit(s);
    char* next = nullptr;
    const unsigned long long nPts = std::strtoull(s, &next, 10);
    if (nPts == 0 || next == s) return false;
    s = std::strchr(next, '(');
    if (!s) return false;
    ++s;
    xyz.clear();
    xyz.reserve(static_cast<size_t>(nPts) * 3);
    for (unsigned long long i = 0; i < nPts; ++i) {
        while (s < end && *s != '(') ++s;
        if (s >= end) return false;
        ++s;
        float x = std::strtof(s, &next); s = next;
        float y = std::strtof(s, &next); s = next;
        float z = std::strtof(s, &next); s = next;
        xyz.push_back(x);
        xyz.push_back(y);
        xyz.push_back(z);
        while (s < end && *s != ')') ++s;
        if (s < end) ++s;
    }
    return true;
}

struct ProcSkinResult {
    bool ok = false;
    uint64_t nPoints = 0;
    std::map<std::string, CadmMeshData> patchMeshes;
    std::map<std::string, double> patchAreas;
    std::map<std::string, uint64_t> patchFaces;
    std::map<std::string, std::string> patchTypes;
};

inline ProcSkinResult loadSinglePolyMeshSkin(
    const fs::path& polyDir,
    const std::function<bool(const std::string&)>& isExcluded
) {
    ProcSkinResult res;
    const fs::path bPath = polyDir / "boundary";
    const fs::path pPath = polyDir / "points";
    const fs::path fPath = polyDir / "faces";
    std::error_code ec;
    if (!fs::is_regular_file(bPath, ec) || !fs::is_regular_file(pPath, ec) || !fs::is_regular_file(fPath, ec)) {
        return res;
    }
    if (!isAsciiFoamFile(pPath) || !isAsciiFoamFile(fPath)) {
        return res;
    }
    auto ranges = parseBoundaryRanges(bPath, isExcluded);
    if (ranges.empty()) {
        res.ok = true;
        return res;
    }

    uint64_t minStart = UINT64_MAX;
    uint64_t maxEnd = 0;
    for (const auto& r : ranges) {
        minStart = std::min(minStart, r.startFace);
        maxEnd = std::max(maxEnd, r.startFace + r.nFaces);
    }

    std::vector<float> pts;
    if (!readFastAsciiPoints(pPath, pts)) return res;
    const size_t nPts = pts.size() / 3;
    res.nPoints = static_cast<uint64_t>(nPts);

    std::ifstream ifs(fPath, std::ios::binary | std::ios::ate);
    if (!ifs) return res;
    const auto fsz = ifs.tellg();
    if (fsz <= 0) return res;
    std::string fbuf(static_cast<size_t>(fsz), '\0');
    ifs.seekg(0);
    ifs.read(fbuf.data(), fsz);

    const char* s = fbuf.data();
    const char* end = s + fbuf.size();
    const char* ff = std::strstr(s, "FoamFile");
    if (ff) {
        const char* ob = std::strchr(ff, '{');
        if (ob) {
            int depth = 1;
            const char* q = ob + 1;
            while (q < end && depth > 0) {
                if (*q == '{') ++depth;
                else if (*q == '}') --depth;
                ++q;
            }
            s = q;
        }
    }
    while (s < end) {
        if (s + 1 < end && s[0] == '/' && s[1] == '/') {
            s += 2;
            while (s < end && *s != '\n') ++s;
            continue;
        }
        if (s + 1 < end && s[0] == '/' && s[1] == '*') {
            s += 2;
            while (s + 1 < end && !(s[0] == '*' && s[1] == '/')) ++s;
            if (s + 1 < end) s += 2;
            continue;
        }
        if (std::isdigit(static_cast<unsigned char>(*s))) break;
        ++s;
    }
    char* next = nullptr;
    const unsigned long long totalFaces = std::strtoull(s, &next, 10);
    if (totalFaces == 0 || maxEnd > totalFaces) return res;
    s = std::strchr(next, '(');
    if (!s) return res;
    ++s;

    std::sort(ranges.begin(), ranges.end(), [](const PatchRange& a, const PatchRange& b) {
        return a.startFace < b.startFace;
    });

    std::vector<std::unordered_set<uint64_t>> seenEdgeSets(ranges.size());
    std::vector<CadmMeshData> localMeshes(ranges.size());
    std::vector<double> localAreas(ranges.size(), 0.0);
    std::vector<uint32_t> faceVerts;
    faceVerts.reserve(16);

    size_t rIdx = 0;
    for (uint64_t fi = 0; fi < maxEnd; ++fi) {
        while (s < end && *s != '(') ++s;
        if (s >= end) return res;
        const char* close = static_cast<const char*>(std::memchr(s, ')', static_cast<size_t>(end - s)));
        if (!close) return res;

        while (rIdx < ranges.size() && fi >= ranges[rIdx].startFace + ranges[rIdx].nFaces) {
            ++rIdx;
        }
        if (rIdx < ranges.size() && fi >= ranges[rIdx].startFace) {
            faceVerts.clear();
            const char* p = s + 1;
            while (p < close) {
                while (p < close && !std::isdigit(static_cast<unsigned char>(*p))) ++p;
                if (p >= close) break;
                char* np = nullptr;
                const uint32_t vid = static_cast<uint32_t>(std::strtoul(p, &np, 10));
                if (vid < nPts) faceVerts.push_back(vid);
                p = np;
            }
            const size_t m = faceVerts.size();
            if (m >= 3) {
                Eigen::Vector3d n = Eigen::Vector3d::Zero();
                for (size_t k = 0; k < m; ++k) {
                    const size_t ia = static_cast<size_t>(faceVerts[k]) * 3;
                    const size_t ib = static_cast<size_t>(faceVerts[(k + 1) % m]) * 3;
                    n.x() += (pts[ia + 1] - pts[ib + 1]) * (pts[ia + 2] + pts[ib + 2]);
                    n.y() += (pts[ia + 2] - pts[ib + 2]) * (pts[ia + 0] + pts[ib + 0]);
                    n.z() += (pts[ia + 0] - pts[ib + 0]) * (pts[ia + 1] + pts[ib + 1]);
                }
                const double nLen = n.norm();
                localAreas[rIdx] += 0.5 * nLen;
                if (nLen > 1e-18) n /= nLen;
                else n = Eigen::Vector3d(0.0, 0.0, 1.0);

                CadmMeshData& dst = localMeshes[rIdx];
                const uint32_t vbase = dst.numVerts();
                for (size_t k = 0; k < m; ++k) {
                    const size_t ia = static_cast<size_t>(faceVerts[k]) * 3;
                    dst.positions.push_back(pts[ia + 0]);
                    dst.positions.push_back(pts[ia + 1]);
                    dst.positions.push_back(pts[ia + 2]);
                    dst.normals.push_back(static_cast<float>(n.x()));
                    dst.normals.push_back(static_cast<float>(n.y()));
                    dst.normals.push_back(static_cast<float>(n.z()));
                }
                for (size_t k = 1; k + 1 < m; ++k) {
                    dst.indices.push_back(vbase);
                    dst.indices.push_back(vbase + static_cast<uint32_t>(k));
                    dst.indices.push_back(vbase + static_cast<uint32_t>(k + 1));
                }
                auto& seen = seenEdgeSets[rIdx];
                for (size_t k = 0; k < m; ++k) {
                    const uint32_t oa = faceVerts[k];
                    const uint32_t ob = faceVerts[(k + 1) % m];
                    const uint64_t ek = (static_cast<uint64_t>(std::min(oa, ob)) << 32) | static_cast<uint64_t>(std::max(oa, ob));
                    if (seen.insert(ek).second) {
                        dst.edgeIndices.push_back(vbase + static_cast<uint32_t>(k));
                        dst.edgeIndices.push_back(vbase + static_cast<uint32_t>((k + 1) % m));
                    }
                }
            }
        }
        s = close + 1;
    }

    for (size_t i = 0; i < ranges.size(); ++i) {
        res.patchMeshes[ranges[i].name] = std::move(localMeshes[i]);
        res.patchAreas[ranges[i].name] = localAreas[i];
        res.patchFaces[ranges[i].name] = ranges[i].nFaces;
        res.patchTypes[ranges[i].name] = ranges[i].patchType;
    }
    res.ok = true;
    return res;
}

inline uint64_t computeMeshCacheKey(const fs::path& caseDir, const std::vector<fs::path>& polyDirs) {
    uint64_t h = 14695981039346656037ULL;
    auto mix = [&](const void* data, size_t n) {
        const auto* b = reinterpret_cast<const uint8_t*>(data);
        for (size_t i = 0; i < n; ++i) {
            h ^= b[i];
            h *= 1099511628211ULL;
        }
    };
    const std::string cs = caseDir.string();
    mix(cs.data(), cs.size());
    std::error_code ec;
    for (const auto& pd : polyDirs) {
        for (const char* fn : {"boundary", "faces", "points", "owner"}) {
            const fs::path fp = pd / fn;
            const uint64_t sz = fs::is_regular_file(fp, ec) ? static_cast<uint64_t>(fs::file_size(fp, ec)) : 0ULL;
            const auto wt = fs::is_regular_file(fp, ec) ? fs::last_write_time(fp, ec).time_since_epoch().count() : 0LL;
            mix(&sz, sizeof(sz));
            mix(&wt, sizeof(wt));
        }
    }
    return h;
}

inline fs::path meshCacheBasePath(uint64_t key) {
    std::error_code ec;
    const fs::path dir = fs::temp_directory_path(ec) / "freeFOAM_mesh_cache";
    fs::create_directories(dir, ec);
    char hex[32];
    std::snprintf(hex, sizeof(hex), "skin_%016llx", static_cast<unsigned long long>(key));
    return dir / hex;
}

inline bool writeMeshCache(const fs::path& base, const std::vector<uint8_t>& cadmBytes, const MeshLoadStats& st) {
    std::ofstream cf(base.string() + ".cadm", std::ios::binary);
    if (!cf) return false;
    cf.write(reinterpret_cast<const char*>(cadmBytes.data()), static_cast<std::streamsize>(cadmBytes.size()));
    std::ofstream mf(base.string() + ".meta", std::ios::binary);
    if (!mf) return false;
    auto putVal = [&](const auto& v) { mf.write(reinterpret_cast<const char*>(&v), sizeof(v)); };
    auto putStr = [&](const std::string& s) {
        const uint32_t n = static_cast<uint32_t>(s.size());
        putVal(n);
        if (n > 0) mf.write(s.data(), n);
    };
    const uint32_t magic = 0x4D434646u;
    putVal(magic);
    putVal(st.numCells);
    putVal(st.numFaces);
    putVal(st.numPoints);
    putVal(st.bboxMin);
    putVal(st.bboxMax);
    const uint32_t np = static_cast<uint32_t>(st.patchDetails.size());
    putVal(np);
    for (const auto& pd : st.patchDetails) {
        putStr(pd.name);
        putStr(pd.patchType);
        putVal(pd.nFaces);
        putVal(pd.areaM2);
    }
    return mf.good() && cf.good();
}

inline bool readMeshCache(const fs::path& base, std::vector<uint8_t>& outCadm, MeshLoadStats& st) {
    std::ifstream cf(base.string() + ".cadm", std::ios::binary | std::ios::ate);
    std::ifstream mf(base.string() + ".meta", std::ios::binary);
    if (!cf || !mf) return false;
    auto getVal = [&](auto& v) -> bool {
        mf.read(reinterpret_cast<char*>(&v), sizeof(v));
        return mf.good();
    };
    auto getStr = [&](std::string& s) -> bool {
        uint32_t n = 0;
        if (!getVal(n) || n > 4096) return false;
        s.resize(n);
        if (n > 0) mf.read(s.data(), n);
        return mf.good();
    };
    uint32_t magic = 0;
    if (!getVal(magic) || magic != 0x4D434646u) return false;
    if (!getVal(st.numCells) || !getVal(st.numFaces) || !getVal(st.numPoints)) return false;
    if (!getVal(st.bboxMin) || !getVal(st.bboxMax)) return false;
    uint32_t np = 0;
    if (!getVal(np) || np > 100000) return false;
    st.patches.clear();
    st.patchDetails.clear();
    st.patches.reserve(np);
    st.patchDetails.reserve(np);
    for (uint32_t i = 0; i < np; ++i) {
        MeshPatchStats ps;
        if (!getStr(ps.name) || !getStr(ps.patchType) || !getVal(ps.nFaces) || !getVal(ps.areaM2)) return false;
        st.patches.push_back(ps.name);
        st.patchDetails.push_back(std::move(ps));
    }
    const auto sz = cf.tellg();
    if (sz <= 56) return false;
    outCadm.resize(static_cast<size_t>(sz));
    cf.seekg(0);
    cf.read(reinterpret_cast<char*>(outCadm.data()), sz);
    return cf.good();
}

inline bool tryLoadOpenFoamSkinParallel(
    const fs::path& caseDir,
    bool decomposed,
    const std::vector<fs::path>& procDirs,
    const std::function<bool(const std::string&)>& isExcluded,
    uint64_t estCells,
    uint64_t estFaces,
    uint64_t estInternalFaces,
    std::vector<uint8_t>& outCadm,
    MeshLoadStats& st
) {
    std::vector<fs::path> polyDirs;
    if (decomposed && !procDirs.empty()) {
        for (const auto& pd : procDirs) polyDirs.push_back(pd / "constant" / "polyMesh");
    } else {
        polyDirs.push_back(caseDir / "constant" / "polyMesh");
    }
    const uint64_t cacheKey = computeMeshCacheKey(caseDir, polyDirs);
    const fs::path cacheBase = meshCacheBasePath(cacheKey);
    if (readMeshCache(cacheBase, outCadm, st)) {
        if (estCells > 0) st.numCells = estCells;
        if (estFaces > 0) st.numFaces = estFaces;
        st.loaded = true;
        return true;
    }

    const int nDirs = static_cast<int>(polyDirs.size());
    std::vector<ProcSkinResult> results(static_cast<size_t>(nDirs));
    std::atomic<bool> allOk{true};

#ifdef FREEFOAM_WITH_OPENMP
#pragma omp parallel for schedule(dynamic)
#endif
    for (int i = 0; i < nDirs; ++i) {
        if (!allOk.load(std::memory_order_relaxed)) continue;
        results[static_cast<size_t>(i)] = loadSinglePolyMeshSkin(polyDirs[static_cast<size_t>(i)], isExcluded);
        if (!results[static_cast<size_t>(i)].ok) {
            allOk.store(false, std::memory_order_relaxed);
        }
    }
    if (!allOk.load()) return false;

    std::map<std::string, MeshPatchStats> aggDetails;
    uint64_t totalPts = 0;
    for (const auto& r : results) {
        totalPts += r.nPoints;
        for (const auto& kv : r.patchFaces) {
            auto& d = aggDetails[kv.first];
            d.name = kv.first;
            d.nFaces += kv.second;
            auto itA = r.patchAreas.find(kv.first);
            if (itA != r.patchAreas.end()) d.areaM2 += itA->second;
            auto itT = r.patchTypes.find(kv.first);
            if (itT != r.patchTypes.end() && d.patchType.empty()) d.patchType = itT->second;
        }
    }
    if (aggDetails.empty()) return false;

    CadmMeshData cadm;
    cadm.chunkId = 100;
    uint32_t fid = 1;
    uint64_t surfFacesTotal = 0;
    for (auto& kv : aggDetails) {
        const std::string& pname = kv.first;
        st.patches.push_back(pname);
        surfFacesTotal += kv.second.nFaces;
        st.patchDetails.push_back(kv.second);

        for (const auto& r : results) {
            auto itM = r.patchMeshes.find(pname);
            if (itM == r.patchMeshes.end() || itM->second.positions.empty()) continue;
            const CadmMeshData& src = itM->second;
            const uint32_t vbase = cadm.numVerts();
            cadm.positions.insert(cadm.positions.end(), src.positions.begin(), src.positions.end());
            cadm.normals.insert(cadm.normals.end(), src.normals.begin(), src.normals.end());
            for (uint32_t idx : src.indices) cadm.indices.push_back(vbase + idx);
            const size_t nTris = src.indices.size() / 3;
            cadm.triFaceIds.insert(cadm.triFaceIds.end(), nTris, fid);
            for (uint32_t eidx : src.edgeIndices) cadm.edgeIndices.push_back(vbase + eidx);
        }
        ++fid;
    }

    cadm.numFaces = static_cast<uint32_t>(st.patches.size());
    cadm.recomputeBbox();
    st.loaded = true;
    st.numCells = estCells > 0 ? estCells : static_cast<uint64_t>(cadm.numTris());
    st.numPoints = totalPts > 0 ? totalPts : static_cast<uint64_t>(cadm.numVerts());
    st.numFaces = estFaces > 0 ? estFaces : (estInternalFaces + surfFacesTotal);
    st.bboxMin = cadm.bboxMin;
    st.bboxMax = cadm.bboxMax;

    outCadm = cadm.encodeCadmV1(true);
    writeMeshCache(cacheBase, outCadm, st);
    return true;
}

}
