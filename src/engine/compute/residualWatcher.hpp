#pragma once

#include "computeRpcGenerated.h"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

namespace ff::compute {

struct ResidualParser {
    struct Entry {
        std::string field;
        double initial = 0.0;
        double finalVal = 0.0;
    };
    double iteration = 0.0;
    bool inStep = false;
    std::vector<Entry> entries;
    std::map<std::string, size_t> fieldIdx;

    void resetAll() {
        iteration = 0.0;
        inStep = false;
        entries.clear();
        fieldIdx.clear();
    }

    void resetStep(double nextIter) {
        iteration = nextIter;
        inStep = true;
        entries.clear();
        fieldIdx.clear();
    }

    static bool isTerminationLine(const std::string& line) {
        size_t a = 0;
        while (a < line.size() && (line[a] == ' ' || line[a] == '\t')) ++a;
        const std::string t = line.substr(a);
        return t == "End" || t.rfind("Finalising parallel run", 0) == 0;
    }

    void fillSample(TelemetryWireFbT& outSample) const {
        outSample = TelemetryWireFbT{};
        outSample.kind = TelemetryKind::Sample;
        outSample.iteration = iteration;
        for (const auto& e : entries) {
            auto fb = std::make_unique<ResidualEntryFbT>();
            fb->field = e.field;
            fb->initial = e.initial;
            fb->finalVal = e.finalVal;
            outSample.residuals.push_back(std::move(fb));
            if (e.field == "p" || e.field == "p_rgh") outSample.p = e.initial;
            else if (e.field == "Ux" || e.field == "U") outSample.ux = e.initial;
            else if (e.field == "Uy") outSample.uy = e.initial;
            else if (e.field == "Uz") outSample.uz = e.initial;
            else if (e.field == "k") outSample.k = e.initial;
            else if (e.field == "omega" || e.field == "epsilon") outSample.omega = e.initial;
            else if (e.field == "h" || e.field == "e" || e.field == "T") outSample.energy = e.initial;
        }
    }

    bool feedLine(const std::string& line, TelemetryWireFbT& outSample) {
        size_t a = 0;
        while (a < line.size() && (line[a] == ' ' || line[a] == '\t')) ++a;
        const std::string t = line.substr(a);
        if (t.rfind("Time = ", 0) == 0) {
            char* endPtr = nullptr;
            const double nextIter = std::strtod(t.c_str() + 7, &endPtr);
            if (endPtr == t.c_str() + 7 || !std::isfinite(nextIter)) return false;
            const bool emit = inStep && !entries.empty();
            if (emit) fillSample(outSample);
            resetStep(nextIter);
            return emit;
        }
        if (t == "End" || t.rfind("Finalising parallel run", 0) == 0) {
            return flush(outSample);
        }
        if (!inStep) return false;
        const size_t pos = t.find("Solving for ");
        if (pos != std::string::npos) {
            const size_t fStart = pos + 12;
            const size_t comma = t.find(',', fStart);
            if (comma != std::string::npos) {
                std::string field = t.substr(fStart, comma - fStart);
                while (!field.empty() && std::isspace(static_cast<unsigned char>(field.back()))) field.pop_back();
                const size_t ir = t.find("Initial residual = ", comma);
                if (ir != std::string::npos && !field.empty()) {
                    const double initVal = std::strtod(t.c_str() + ir + 19, nullptr);
                    double finVal = initVal;
                    const size_t fr = t.find("Final residual = ", ir + 19);
                    if (fr != std::string::npos) {
                        const double fv = std::strtod(t.c_str() + fr + 17, nullptr);
                        if (std::isfinite(fv)) finVal = fv;
                    }
                    if (std::isfinite(initVal)) {
                        auto it = fieldIdx.find(field);
                        if (it == fieldIdx.end()) {
                            fieldIdx[field] = entries.size();
                            entries.push_back(Entry{field, initVal, finVal});
                        } else {
                            entries[it->second].finalVal = finVal;
                        }
                    }
                }
            }
        }
        return false;
    }

    bool flush(TelemetryWireFbT& outSample) {
        if (!inStep || entries.empty()) return false;
        fillSample(outSample);
        entries.clear();
        fieldIdx.clear();
        inStep = false;
        return true;
    }
};

struct ResidualFileWatcher {
    std::string caseDir;
    std::string solverId;
    std::filesystem::path logPath;
    uint64_t logOffset = 0;
    ResidualParser parser;
    std::string datSig;
    double lastEmittedIter = -1e30;
    bool pendingAnchor = false;

    static std::string lowerAscii(std::string s) {
        for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        return s;
    }

    static bool isExcludedLogName(const std::string& low) {
        for (const char* bad : {
                 "blockmesh", "snappyhexmesh", "cartesianmesh", "tetmesh", "pmesh",
                 "checkmesh", "renumbermesh", "decomposepar", "reconstructpar",
                 "createpatch", "toposet", "surfacefeature", "potentialfoam",
                 "console_", "freefoam"
             }) {
            if (low.find(bad) != std::string::npos) return true;
        }
        return false;
    }

    static std::filesystem::path findActiveSolverLog(const std::string& dir, const std::string& solver) {
        namespace fs = std::filesystem;
        std::error_code ec;
        const fs::path root(dir);
        if (!fs::is_directory(root, ec)) return {};
        if (!solver.empty()) {
            const fs::path c1 = root / (solver + ".log");
            if (fs::is_regular_file(c1, ec) && fs::file_size(c1, ec) > 0) return c1;
            const fs::path c2 = root / ("log." + solver);
            if (fs::is_regular_file(c2, ec) && fs::file_size(c2, ec) > 0) return c2;
        }
        fs::path best;
        fs::file_time_type bestTime{};
        bool hasBest = false;
        for (const auto& entry : fs::directory_iterator(root, ec)) {
            if (!entry.is_regular_file(ec)) continue;
            const std::string name = entry.path().filename().string();
            const std::string low = lowerAscii(name);
            const bool isLog = low.rfind("log.", 0) == 0 || (low.size() > 4 && low.substr(low.size() - 4) == ".log");
            if (!isLog || isExcludedLogName(low)) continue;
            if (fs::file_size(entry.path(), ec) == 0) continue;
            const auto mt = fs::last_write_time(entry.path(), ec);
            if (!hasBest || mt > bestTime) {
                best = entry.path();
                bestTime = mt;
                hasBest = true;
            }
        }
        return best;
    }

    static std::vector<std::filesystem::path> collectSolverInfoDats(const std::string& dir) {
        namespace fs = std::filesystem;
        std::vector<fs::path> out;
        std::error_code ec;
        const fs::path postDir = fs::path(dir) / "postProcessing";
        if (!fs::is_directory(postDir, ec)) return out;
        for (const auto& entry : fs::recursive_directory_iterator(postDir, ec)) {
            if (!entry.is_regular_file(ec)) continue;
            const std::string fn = lowerAscii(entry.path().filename().string());
            if (fn.rfind("solverinfo", 0) == 0 && fn.size() > 4 && fn.substr(fn.size() - 4) == ".dat") {
                out.push_back(entry.path());
            }
        }
        std::sort(out.begin(), out.end());
        return out;
    }

    static std::string computeDatSignature(const std::vector<std::filesystem::path>& files) {
        namespace fs = std::filesystem;
        std::error_code ec;
        std::ostringstream os;
        for (const auto& p : files) {
            const uint64_t sz = fs::file_size(p, ec);
            const auto mt = fs::last_write_time(p, ec).time_since_epoch().count();
            os << p.string() << "|" << sz << "|" << mt << ";";
        }
        return os.str();
    }

    void configure(const std::string& nextCaseDir, const std::string& nextSolverId, bool anchorToEnd) {
        caseDir = nextCaseDir;
        solverId = nextSolverId;
        logPath.clear();
        logOffset = 0;
        parser.resetAll();
        datSig.clear();
        lastEmittedIter = -1e30;
        pendingAnchor = anchorToEnd;
        if (anchorToEnd && !caseDir.empty()) {
            namespace fs = std::filesystem;
            std::error_code ec;
            logPath = findActiveSolverLog(caseDir, solverId);
            if (!logPath.empty() && fs::is_regular_file(logPath, ec)) {
                logOffset = fs::file_size(logPath, ec);
            }
            const auto dats = collectSolverInfoDats(caseDir);
            datSig = computeDatSignature(dats);
            pendingAnchor = false;
        }
    }

    void syncToDiskHeadWithoutEmit() {
        if (caseDir.empty()) return;
        namespace fs = std::filesystem;
        std::error_code ec;
        const fs::path cand = findActiveSolverLog(caseDir, solverId);
        if (!cand.empty() && fs::is_regular_file(cand, ec)) {
            logPath = cand;
            logOffset = fs::file_size(cand, ec);
            parser.resetAll();
        }
    }

    std::vector<TelemetryWireFbT> pollSamples() {
        std::vector<TelemetryWireFbT> out;
        if (caseDir.empty()) return out;
        namespace fs = std::filesystem;
        std::error_code ec;
        const fs::path cand = findActiveSolverLog(caseDir, solverId);
        if (!cand.empty() && fs::is_regular_file(cand, ec)) {
            if (cand != logPath) {
                logPath = cand;
                logOffset = 0;
                parser.resetAll();
            }
            const uint64_t sz = fs::file_size(logPath, ec);
            if (!ec && sz < logOffset) {
                logOffset = 0;
                parser.resetAll();
            }
            if (!ec && sz > logOffset) {
                std::ifstream ifs(logPath, std::ios::binary);
                if (ifs) {
                    ifs.seekg(static_cast<std::streamoff>(logOffset), std::ios::beg);
                    const uint64_t toRead = sz - logOffset;
                    std::string chunk(static_cast<size_t>(toRead), '\0');
                    ifs.read(chunk.data(), static_cast<std::streamsize>(toRead));
                    const std::streamsize got = ifs.gcount();
                    if (got > 0) {
                        chunk.resize(static_cast<size_t>(got));
                        const size_t lastNl = chunk.rfind('\n');
                        if (lastNl != std::string::npos) {
                            logOffset += static_cast<uint64_t>(lastNl + 1);
                            size_t start = 0;
                            while (start <= lastNl) {
                                const size_t nl = chunk.find('\n', start);
                                if (nl == std::string::npos || nl > lastNl) break;
                                std::string line = chunk.substr(start, nl - start);
                                if (!line.empty() && line.back() == '\r') line.pop_back();
                                start = nl + 1;
                                TelemetryWireFbT sample;
                                if (parser.feedLine(line, sample)) {
                                    lastEmittedIter = std::max(lastEmittedIter, sample.iteration);
                                    out.push_back(std::move(sample));
                                }
                            }
                        }
                    }
                }
            }
        }

        if (!out.empty()) return out;

        const auto dats = collectSolverInfoDats(caseDir);
        if (dats.empty()) return out;
        const std::string sig = computeDatSignature(dats);
        if (sig == datSig) return out;
        datSig = sig;
        for (const auto& dp : dats) {
            std::ifstream ifs(dp);
            if (!ifs) continue;
            std::vector<std::string> cols;
            std::string line;
            while (std::getline(ifs, line)) {
                size_t a = 0;
                while (a < line.size() && (line[a] == ' ' || line[a] == '\t')) ++a;
                if (a >= line.size()) continue;
                if (line[a] == '#') {
                    std::istringstream hs(line.substr(a + 1));
                    std::vector<std::string> toks;
                    std::string tok;
                    while (hs >> tok) toks.push_back(tok);
                    if (!toks.empty() && toks[0] == "Time") {
                        cols = std::move(toks);
                    }
                    continue;
                }
                if (cols.size() < 2) continue;
                std::istringstream ds(line.substr(a));
                std::vector<std::string> vals;
                std::string v;
                while (ds >> v) vals.push_back(v);
                if (vals.size() < 2) continue;
                char* ep = nullptr;
                const double iter = std::strtod(vals[0].c_str(), &ep);
                if (ep == vals[0].c_str() || !std::isfinite(iter) || iter <= lastEmittedIter) continue;
                ResidualParser rowBuilder;
                rowBuilder.resetStep(iter);
                const size_t n = std::min(cols.size(), vals.size());
                for (size_t i = 1; i < n; ++i) {
                    const std::string& cname = cols[i];
                    const bool isInit = cname.size() > 8 && cname.substr(cname.size() - 8) == "_initial";
                    const bool isFin = cname.size() > 6 && cname.substr(cname.size() - 6) == "_final";
                    if (!isInit && !isFin) continue;
                    char* vep = nullptr;
                    const double fv = std::strtod(vals[i].c_str(), &vep);
                    if (vep == vals[i].c_str() || !std::isfinite(fv)) continue;
                    const std::string fname = isInit ? cname.substr(0, cname.size() - 8) : cname.substr(0, cname.size() - 6);
                    auto it = rowBuilder.fieldIdx.find(fname);
                    if (it == rowBuilder.fieldIdx.end()) {
                        rowBuilder.fieldIdx[fname] = rowBuilder.entries.size();
                        rowBuilder.entries.push_back(ResidualParser::Entry{fname, fv, fv});
                    } else if (isInit) {
                        rowBuilder.entries[it->second].initial = fv;
                    } else {
                        rowBuilder.entries[it->second].finalVal = fv;
                    }
                }
                TelemetryWireFbT sample;
                if (rowBuilder.flush(sample)) {
                    lastEmittedIter = iter;
                    out.push_back(std::move(sample));
                }
            }
        }
        return out;
    }
};


struct CheckMeshParser {
    bool active = false;
    bool sawOk = false;
    uint32_t failedChecks = 0;
    double maxNonOrtho = 0.0;
    double maxSkewness = 0.0;
    double maxAspectRatio = 0.0;

    void reset() {
        active = false;
        sawOk = false;
        failedChecks = 0;
        maxNonOrtho = 0.0;
        maxSkewness = 0.0;
        maxAspectRatio = 0.0;
    }

    static bool extractAfter(const std::string& line, const char* marker, double& outVal) {
        const size_t pos = line.find(marker);
        if (pos == std::string::npos) return false;
        size_t s = pos + std::char_traits<char>::length(marker);
        while (s < line.size() && (line[s] == ' ' || line[s] == '\t' || line[s] == '=' || line[s] == ':')) ++s;
        if (s >= line.size()) return false;
        char* ep = nullptr;
        const double v = std::strtod(line.c_str() + s, &ep);
        if (ep == line.c_str() + s || !std::isfinite(v)) return false;
        outVal = v;
        return true;
    }

    bool feedLine(const std::string& line, TelemetryWireFbT& outEv) {
        size_t a = 0;
        while (a < line.size() && (line[a] == ' ' || line[a] == '\t')) ++a;
        const std::string t = line.substr(a);
        if (t.find("Checking topology...") != std::string::npos) {
            reset();
            active = true;
            return false;
        }
        if (t.find("Checking geometry...") != std::string::npos) {
            active = true;
            return false;
        }
        double v = 0.0;
        if (t.find("Mesh non-orthogonality Max:") != std::string::npos && extractAfter(t, "Mesh non-orthogonality Max:", v)) {
            active = true;
            maxNonOrtho = v;
            return false;
        }
        if (t.find("Max skewness") != std::string::npos) {
            if (extractAfter(t, "=", v) || extractAfter(t, ":", v)) {
                active = true;
                maxSkewness = v;
            }
            return false;
        }
        if (t.find("Max aspect ratio") != std::string::npos) {
            if (extractAfter(t, "=", v) || extractAfter(t, ":", v)) {
                active = true;
                maxAspectRatio = v;
            }
            return false;
        }
        if (t.rfind("Failed ", 0) == 0 && t.find("mesh check") != std::string::npos) {
            active = true;
            failedChecks = static_cast<uint32_t>(std::strtoul(t.c_str() + 7, nullptr, 10));
            return buildEvent(outEv);
        }
        if (t == "Mesh OK." || t.rfind("Mesh OK", 0) == 0) {
            active = true;
            sawOk = true;
            return buildEvent(outEv);
        }
        return false;
    }

    bool buildEvent(TelemetryWireFbT& outEv) {
        if (!active) return false;
        outEv = TelemetryWireFbT{};
        outEv.kind = TelemetryKind::CheckMesh;
        outEv.checkOk = (failedChecks == 0) && sawOk;
        outEv.checkFailed = failedChecks;
        outEv.maxNonOrtho = maxNonOrtho;
        outEv.maxSkewness = maxSkewness;
        outEv.maxAspectRatio = maxAspectRatio;
        reset();
        return true;
    }
};

}
