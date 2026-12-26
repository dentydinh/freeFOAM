#pragma once

#include "computeRpcGenerated.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <shellapi.h>
#endif

namespace ff::compute {

inline void mixFnv64(uint64_t& h, const void* data, size_t n) {
    const auto* b = reinterpret_cast<const uint8_t*>(data);
    for (size_t i = 0; i < n; ++i) {
        h ^= b[i];
        h *= 1099511628211ULL;
    }
}

inline void mixFileStat(uint64_t& h, const std::string& rel, const std::filesystem::path& p) {
    std::error_code ec;
    mixFnv64(h, rel.data(), rel.size());
    const uint64_t sz = std::filesystem::is_regular_file(p, ec) ? static_cast<uint64_t>(std::filesystem::file_size(p, ec)) : 0ULL;
    const int64_t mt = std::filesystem::is_regular_file(p, ec) ? std::filesystem::last_write_time(p, ec).time_since_epoch().count() : 0LL;
    mixFnv64(h, &sz, sizeof(sz));
    mixFnv64(h, &mt, sizeof(mt));
}

inline uint64_t computeCaseDictsHashCpp(const std::string& caseDir) {
    namespace fs = std::filesystem;
    std::error_code ec;
    const fs::path root(caseDir);
    if (!fs::is_directory(root, ec)) return 0;
    std::vector<std::pair<std::string, fs::path>> entries;
    for (const char* sub : {"system", "constant", "0"}) {
        const fs::path d = root / sub;
        if (!fs::is_directory(d, ec)) continue;
        for (const auto& ent : fs::directory_iterator(d, ec)) {
            if (!ent.is_regular_file(ec)) continue;
            const std::string rel = std::string(sub) + "/" + ent.path().filename().string();
            entries.emplace_back(rel, ent.path());
        }
    }
    std::sort(entries.begin(), entries.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    uint64_t h = 14695981039346656037ULL;
    for (const auto& kv : entries) {
        mixFileStat(h, kv.first, kv.second);
    }
    return h;
}

inline uint64_t computeFastPolyMeshHashCpp(const std::string& caseDir) {
    namespace fs = std::filesystem;
    std::error_code ec;
    const fs::path root(caseDir);
    fs::path pm = root / "constant" / "polyMesh";
    if (!fs::is_regular_file(pm / "boundary", ec)) {
        pm = root / "processor0" / "constant" / "polyMesh";
        if (!fs::is_regular_file(pm / "boundary", ec)) return 0;
    }
    uint64_t h = 14695981039346656037ULL;
    for (const char* fn : {"boundary", "faces", "points", "owner"}) {
        mixFileStat(h, fn, pm / fn);
    }
    return h;
}

inline std::vector<std::string> listCaseStlFilesCpp(const std::string& caseDir) {
    namespace fs = std::filesystem;
    std::vector<std::string> out;
    std::error_code ec;
    const fs::path triDir = fs::path(caseDir) / "constant" / "triSurface";
    if (!fs::is_directory(triDir, ec)) return out;
    for (const auto& ent : fs::directory_iterator(triDir, ec)) {
        if (!ent.is_regular_file(ec)) continue;
        std::string ext = ent.path().extension().string();
        for (char& c : ext) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        if (ext == ".stl") {
            out.push_back(ent.path().filename().string());
        }
    }
    std::sort(out.begin(), out.end());
    return out;
}

inline bool executeCaseMonitors(
    const std::string& caseDir,
    std::vector<std::unique_ptr<CaseMonitorEntryFbT>>& outMonitors,
    std::string& err
) {
    namespace fs = std::filesystem;
    outMonitors.clear();
    std::error_code ec;
    const fs::path ppDir = fs::path(caseDir) / "postProcessing";
    if (!fs::is_directory(ppDir, ec)) {
        return true;
    }
    std::vector<fs::path> monDirs;
    for (const auto& ent : fs::directory_iterator(ppDir, ec)) {
        if (!ent.is_directory(ec)) continue;
        const std::string nm = ent.path().filename().string();
        std::string lowNm = nm;
        for (char& ch : lowNm) ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
        if (lowNm == "residuals" || lowNm == "solverinfo") continue;
        monDirs.push_back(ent.path());
    }
    std::sort(monDirs.begin(), monDirs.end());
    for (const auto& md : monDirs) {
        std::vector<std::pair<double, fs::path>> datFiles;
        for (const auto& sub : fs::directory_iterator(md, ec)) {
            if (!sub.is_directory(ec)) continue;
            const std::string tStr = sub.path().filename().string();
            char* ep = nullptr;
            const double tVal = std::strtod(tStr.c_str(), &ep);
            const double tKey = (ep != tStr.c_str() && std::isfinite(tVal)) ? tVal : 0.0;
            for (const auto& f : fs::directory_iterator(sub.path(), ec)) {
                if (!f.is_regular_file(ec)) continue;
                if (f.path().extension() == ".dat") {
                    datFiles.emplace_back(tKey, f.path());
                }
            }
        }
        std::sort(datFiles.begin(), datFiles.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
        std::vector<std::string> cols;
        std::map<std::string, std::pair<std::vector<double>, std::vector<double>>> seriesMap;
        for (const auto& item : datFiles) {
            std::ifstream ifs(item.second);
            if (!ifs) continue;
            std::string line;
            while (std::getline(ifs, line)) {
                size_t a = 0;
                while (a < line.size() && (line[a] == ' ' || line[a] == '\t')) ++a;
                if (a >= line.size()) continue;
                if (line[a] == '#') {
                    std::string rest = line.substr(a + 1);
                    std::istringstream hs(rest);
                    std::vector<std::string> toks;
                    std::string tok;
                    while (hs >> tok) toks.push_back(tok);
                    if (!toks.empty() && toks[0] == "Time") {
                        cols = std::move(toks);
                    }
                    continue;
                }
                std::string cleanLine = line.substr(a);
                for (char& ch : cleanLine) {
                    if (ch == '(' || ch == ')') ch = ' ';
                }
                std::istringstream ds(cleanLine);
                std::vector<double> vals;
                double v = 0.0;
                while (ds >> v) {
                    if (std::isfinite(v)) vals.push_back(v);
                }
                if (vals.size() < 2) continue;
                const double t = vals[0];
                for (size_t i = 1; i < vals.size(); ++i) {
                    const std::string cname = (i < cols.size()) ? cols[i] : ("col_" + std::to_string(i));
                    auto& dst = seriesMap[cname];
                    dst.first.push_back(t);
                    dst.second.push_back(vals[i]);
                }
            }
        }
        if (seriesMap.empty()) continue;
        auto mon = std::make_unique<CaseMonitorEntryFbT>();
        mon->name = md.filename().string();
        for (auto& kv : seriesMap) {
            if (kv.second.first.empty()) continue;
            auto ser = std::make_unique<CaseMonitorSeriesFbT>();
            ser->name = kv.first;
            ser->times = std::move(kv.second.first);
            ser->values = std::move(kv.second.second);
            mon->series.push_back(std::move(ser));
        }
        if (!mon->series.empty()) {
            outMonitors.push_back(std::move(mon));
        }
    }
    (void)err;
    return true;
}

inline bool resolveSafeSubPath(const std::filesystem::path& root, const std::string& rel, std::filesystem::path& outPath, std::string& err) {
    namespace fs = std::filesystem;
    if (rel.empty()) {
        err = "Empty relative path";
        return false;
    }
    const fs::path rp(rel);
    if (rp.is_absolute()) {
        err = "Absolute path rejected";
        return false;
    }
    for (const auto& part : rp) {
        if (part == "..") {
            err = "Parent traversal rejected";
            return false;
        }
    }
    outPath = root / rp;
    return true;
}

inline bool recycleDeletePath(const std::filesystem::path& target, std::string& err) {
    namespace fs = std::filesystem;
    std::error_code ec;
    if (!fs::exists(target, ec)) return true;
#ifdef _WIN32
    std::wstring w = target.wstring();
    w.push_back(L'\0');
    w.push_back(L'\0');
    SHFILEOPSTRUCTW op{};
    op.wFunc = FO_DELETE;
    op.pFrom = w.c_str();
    op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI;
    const int rc = SHFileOperationW(&op);
    if (rc != 0 || op.fAnyOperationsAborted != 0) {
        err = "Recycle Bin removal failed (code=" + std::to_string(rc) + ")";
        return false;
    }
    return true;
#else
    fs::remove_all(target, ec);
    if (ec) { err = ec.message(); return false; }
    return true;
#endif
}

inline bool isNumericTimeDirName(const std::string& name) {
    if (name.empty() || name == "0" || name == "0.orig" || name[0] == '-' || name[0] == '+') return false;
    char* ep = nullptr;
    const double v = std::strtod(name.c_str(), &ep);
    return ep != nullptr && *ep == '\0' && std::isfinite(v) && v > 0.0;
}

inline bool executeCaseFileOp(
    const std::string& caseDir,
    const std::string& opKind,
    const std::string& relPath,
    const std::string& destRelPath,
    std::string& err
) {
    namespace fs = std::filesystem;
    std::error_code ec;
    const fs::path root(caseDir);
    if (!fs::is_directory(root, ec)) {
        err = "Case directory not found: " + caseDir;
        return false;
    }
    if (opKind == "cleanCase") {
        for (const auto& ent : fs::directory_iterator(root, ec)) {
            const fs::path p = ent.path();
            const std::string name = p.filename().string();
            if (ent.is_directory(ec)) {
                const bool isTransient =
                    isNumericTimeDirName(name)
                    || name.rfind("processor", 0) == 0
                    || name == "postProcessing"
                    || name == "VTK"
                    || name == "dynamicCode";
                if (isTransient) {
                    std::string delErr;
                    recycleDeletePath(p, delErr);
                }
            } else if (ent.is_regular_file(ec)) {
                const bool isLog =
                    name.rfind("log.", 0) == 0
                    || (name.size() > 4 && name.substr(name.size() - 4) == ".log");
                if (isLog) {
                    std::string delErr;
                    recycleDeletePath(p, delErr);
                }
            }
        }
        return true;
    }
    fs::path src;
    if (!resolveSafeSubPath(root, relPath, src, err)) return false;

    if (opKind == "mkdir") {
        fs::create_directories(src, ec);
        if (ec) { err = ec.message(); return false; }
        return true;
    }
    if (opKind == "newFile") {
        if (src.has_parent_path()) fs::create_directories(src.parent_path(), ec);
        std::ofstream ofs(src, std::ios::binary | std::ios::trunc);
        if (!ofs) { err = "Failed creating file: " + relPath; return false; }
        return true;
    }
    if (opKind == "rename") {
        fs::path dst;
        if (!resolveSafeSubPath(root, destRelPath, dst, err)) return false;
        fs::rename(src, dst, ec);
        if (ec) { err = ec.message(); return false; }
        return true;
    }
    if (opKind == "copy") {
        fs::path dst;
        if (!resolveSafeSubPath(root, destRelPath, dst, err)) return false;
        fs::copy(src, dst, fs::copy_options::recursive | fs::copy_options::overwrite_existing, ec);
        if (ec) { err = ec.message(); return false; }
        return true;
    }
    if (opKind == "recycleDelete") {
        return recycleDeletePath(src, err);
    }
    err = "Unsupported fileOpKind: " + opKind;
    return false;
}

}
