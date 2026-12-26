#include "foamDictAgent.hpp"
#include "caseOpsExtra.hpp"
#include "wslConpty.hpp"

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <map>
#include <sstream>
#include <unordered_set>

namespace ff::compute {

namespace fs = std::filesystem;

namespace {

std::string trimStr(const std::string& s) {
    size_t a = 0;
    size_t b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a]))) ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1]))) --b;
    return s.substr(a, b - a);
}

std::string stripQuotes(const std::string& s) {
    if (s.size() >= 2 && s.front() == '"' && s.back() == '"') {
        return s.substr(1, s.size() - 2);
    }
    return s;
}

bool matchAtomSeq(const std::string& pat, size_t pi, const std::string& txt, size_t ti) {
    while (pi < pat.size()) {
        if (pat[pi] == '(') {
            int depth = 1;
            size_t close = pi + 1;
            std::vector<size_t> bars;
            while (close < pat.size() && depth > 0) {
                if (pat[close] == '\\' && close + 1 < pat.size()) {
                    close += 2;
                    continue;
                }
                if (pat[close] == '(') ++depth;
                else if (pat[close] == ')') --depth;
                else if (pat[close] == '|' && depth == 1) bars.push_back(close);
                if (depth > 0) ++close;
            }
            if (depth != 0) return false;
            const std::string suffix = pat.substr(close + 1);
            size_t segStart = pi + 1;
            bars.push_back(close);
            for (size_t barPos : bars) {
                const std::string branch = pat.substr(segStart, barPos - segStart);
                if (matchAtomSeq(branch + suffix, 0, txt, ti)) return true;
                segStart = barPos + 1;
            }
            return false;
        }

        if (pat[pi] == '^') {
            if (ti != 0) return false;
            ++pi;
            continue;
        }
        if (pat[pi] == '$' && pi + 1 == pat.size()) {
            return ti == txt.size();
        }

        auto matchSingle = [&](size_t& nextPi, char ch) -> bool {
            if (pat[pi] == '\\' && pi + 1 < pat.size()) {
                nextPi = pi + 2;
                return ch == pat[pi + 1];
            }
            if (pat[pi] == '.') {
                nextPi = pi + 1;
                return true;
            }
            if (pat[pi] == '[') {
                size_t cl = pat.find(']', pi + 1);
                if (cl != std::string::npos) {
                    nextPi = cl + 1;
                    bool neg = (pi + 1 < cl && pat[pi + 1] == '^');
                    size_t k = neg ? pi + 2 : pi + 1;
                    bool hit = false;
                    while (k < cl) {
                        if (k + 2 < cl && pat[k + 1] == '-') {
                            if (ch >= pat[k] && ch <= pat[k + 2]) hit = true;
                            k += 3;
                        } else {
                            if (ch == pat[k]) hit = true;
                            ++k;
                        }
                    }
                    return neg ? !hit : hit;
                }
            }
            nextPi = pi + 1;
            return ch == pat[pi];
        };

        size_t afterAtom = pi + 1;
        if (pat[pi] == '\\' && pi + 1 < pat.size()) afterAtom = pi + 2;
        else if (pat[pi] == '[') {
            size_t cl = pat.find(']', pi + 1);
            if (cl != std::string::npos) afterAtom = cl + 1;
        }

        const char quant = (afterAtom < pat.size() && (pat[afterAtom] == '*' || pat[afterAtom] == '+' || pat[afterAtom] == '?'))
            ? pat[afterAtom]
            : '\0';

        if (quant == '*') {
            size_t cur = ti;
            while (true) {
                if (matchAtomSeq(pat, afterAtom + 1, txt, cur)) return true;
                if (cur >= txt.size()) return false;
                size_t dummy = 0;
                if (!matchSingle(dummy, txt[cur])) return false;
                ++cur;
            }
        }
        if (quant == '+') {
            size_t cur = ti;
            size_t dummy = 0;
            if (cur >= txt.size() || !matchSingle(dummy, txt[cur])) return false;
            ++cur;
            while (true) {
                if (matchAtomSeq(pat, afterAtom + 1, txt, cur)) return true;
                if (cur >= txt.size()) return false;
                if (!matchSingle(dummy, txt[cur])) return false;
                ++cur;
            }
        }
        if (quant == '?') {
            if (matchAtomSeq(pat, afterAtom + 1, txt, ti)) return true;
            size_t dummy = 0;
            if (ti < txt.size() && matchSingle(dummy, txt[ti])) {
                return matchAtomSeq(pat, afterAtom + 1, txt, ti + 1);
            }
            return false;
        }

        if (ti >= txt.size()) return false;
        size_t nextPi = 0;
        if (!matchSingle(nextPi, txt[ti])) return false;
        pi = nextPi;
        ++ti;
    }
    return ti == txt.size();
}

struct FlatDictNode {
    std::string rawValue;
    bool isSubDict = false;
    bool isNonUniform = false;
    uint64_t nonUniformCount = 0;
    std::vector<std::pair<std::string, FlatDictNode>> ordered;

    const FlatDictNode* find(const std::string& key) const {
        for (auto it = ordered.rbegin(); it != ordered.rend(); ++it) {
            if (it->first == key) return &it->second;
        }
        return nullptr;
    }
};

struct FoamLexer {
    const std::string& src;
    size_t pos = 0;

    void skipWsAndComments() {
        while (pos < src.size()) {
            while (pos < src.size() && std::isspace(static_cast<unsigned char>(src[pos]))) ++pos;
            if (pos + 1 < src.size() && src[pos] == '/' && src[pos + 1] == '/') {
                pos += 2;
                while (pos < src.size() && src[pos] != '\n') ++pos;
                continue;
            }
            if (pos + 1 < src.size() && src[pos] == '/' && src[pos + 1] == '*') {
                pos += 2;
                while (pos + 1 < src.size() && !(src[pos] == '*' && src[pos + 1] == '/')) ++pos;
                if (pos + 1 < src.size()) pos += 2;
                continue;
            }
            break;
        }
    }

    std::string readKey() {
        skipWsAndComments();
        if (pos >= src.size()) return {};
        if (src[pos] == '"') {
            const size_t start = pos++;
            while (pos < src.size()) {
                if (src[pos] == '\\' && pos + 1 < src.size()) { pos += 2; continue; }
                if (src[pos] == '"') { ++pos; break; }
                ++pos;
            }
            return src.substr(start, pos - start);
        }
        const size_t start = pos;
        while (pos < src.size() && !std::isspace(static_cast<unsigned char>(src[pos])) &&
               src[pos] != '{' && src[pos] != '}' && src[pos] != ';') {
            ++pos;
        }
        return src.substr(start, pos - start);
    }

    void parseBlock(FlatDictNode& out) {
        out.isSubDict = true;
        while (pos < src.size()) {
            skipWsAndComments();
            if (pos >= src.size()) break;
            if (src[pos] == '}') { ++pos; break; }
            if (src[pos] == ';') { ++pos; continue; }
            if (src[pos] == '#') {
                while (pos < src.size() && src[pos] != '\n') ++pos;
                continue;
            }
            const std::string key = readKey();
            if (key.empty()) { ++pos; continue; }
            skipWsAndComments();
            if (pos < src.size() && src[pos] == '{') {
                ++pos;
                FlatDictNode child;
                parseBlock(child);
                out.ordered.emplace_back(key, std::move(child));
                continue;
            }
            const size_t valStart = pos;
            int parenDepth = 0;
            bool inStr = false;
            while (pos < src.size()) {
                const char c = src[pos];
                if (inStr) {
                    if (c == '\\' && pos + 1 < src.size()) { pos += 2; continue; }
                    if (c == '"') inStr = false;
                    ++pos;
                    continue;
                }
                if (c == '"') { inStr = true; ++pos; continue; }
                if (c == '(') { ++parenDepth; ++pos; continue; }
                if (c == ')') { if (parenDepth > 0) --parenDepth; ++pos; continue; }
                if (c == ';' && parenDepth == 0) break;
                if (c == '}' && parenDepth == 0) break;
                ++pos;
            }
            const size_t valEnd = pos;
            if (pos < src.size() && src[pos] == ';') ++pos;

            FlatDictNode leaf;
            const size_t spanLen = valEnd > valStart ? (valEnd - valStart) : 0;
            const std::string preview = trimStr(src.substr(valStart, std::min<size_t>(spanLen, 160)));
            if (preview.rfind("nonuniform", 0) == 0) {
                leaf.isNonUniform = true;
                size_t k = preview.find('>');
                if (k != std::string::npos) {
                    ++k;
                    while (k < preview.size() && !std::isdigit(static_cast<unsigned char>(preview[k]))) ++k;
                    if (k < preview.size()) {
                        leaf.nonUniformCount = std::strtoull(preview.c_str() + k, nullptr, 10);
                    }
                }
                leaf.rawValue = "nonuniform (" + std::to_string(leaf.nonUniformCount) + ")";
            } else {
                leaf.rawValue = trimStr(src.substr(valStart, spanLen));
            }
            out.ordered.emplace_back(key, std::move(leaf));
        }
    }
};

FlatDictNode parseExpandedDict(const std::string& text) {
    FlatDictNode root;
    FoamLexer lex{text, 0};
    lex.parseBlock(root);
    return root;
}

std::vector<fs::path> listProcDirs(const fs::path& caseDir) {
    std::vector<std::pair<int, fs::path>> indexed;
    std::error_code ec;
    for (const auto& entry : fs::directory_iterator(caseDir, ec)) {
        if (!entry.is_directory(ec)) continue;
        const std::string name = entry.path().filename().string();
        if (name.rfind("processor", 0) == 0 && name.size() > 9 &&
            std::all_of(name.begin() + 9, name.end(), [](unsigned char c) { return std::isdigit(c); })) {
            indexed.emplace_back(std::atoi(name.c_str() + 9), entry.path());
        }
    }
    std::sort(indexed.begin(), indexed.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    std::vector<fs::path> out;
    for (auto& kv : indexed) out.push_back(std::move(kv.second));
    return out;
}

bool isExcludedPatchName(const std::string& name) {
    if (name.empty()) return true;
    std::string lo = name;
    for (char& c : lo) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return lo == "internalmesh" || lo.rfind("procboundary", 0) == 0;
}

void parsePolyMeshHeaderAndPatches(const fs::path& caseDir, CaseSnapshotFbT& snap) {
    const auto procs = listProcDirs(caseDir);
    std::error_code ec;
    const bool hasSerial = fs::is_regular_file(caseDir / "constant" / "polyMesh" / "boundary", ec);
    snap.processorCount = static_cast<uint32_t>(procs.size());
    snap.decomposed = !procs.empty();
    snap.hasPolymesh = hasSerial || !procs.empty();
    if (!snap.hasPolymesh) return;

    std::vector<fs::path> polyDirs;
    if (snap.decomposed) {
        for (const auto& p : procs) polyDirs.push_back(p / "constant" / "polyMesh");
    } else {
        polyDirs.push_back(caseDir / "constant" / "polyMesh");
    }

    std::map<std::string, std::pair<std::string, uint64_t>> patchAgg;
    for (const auto& pd : polyDirs) {
        const fs::path ownerPath = pd / "owner";
        std::ifstream ownerIfs(ownerPath, std::ios::binary);
        if (ownerIfs) {
            std::string head(4096, '\0');
            ownerIfs.read(head.data(), static_cast<std::streamsize>(head.size()));
            head.resize(static_cast<size_t>(ownerIfs.gcount()));
            auto readNoteKey = [&](const char* key) -> uint64_t {
                size_t p = head.find(key);
                if (p == std::string::npos) return 0;
                p += std::strlen(key);
                while (p < head.size() && (head[p] == ':' || head[p] == ' ')) ++p;
                return std::strtoull(head.c_str() + p, nullptr, 10);
            };
            uint64_t pdCells = readNoteKey("nCells:");
            uint64_t pdPoints = readNoteKey("nPoints:");
            uint64_t pdFaces = readNoteKey("nFaces:");
            uint64_t pdIntFaces = readNoteKey("nInternalFaces:");
            if (pdCells == 0) {
                std::error_code szEc;
                const auto fsz = fs::file_size(ownerPath, szEc);
                if (!szEc && fsz > 0 && fsz <= 1024ULL * 1024ULL * 1024ULL) {
                    ownerIfs.clear();
                    ownerIfs.seekg(0, std::ios::beg);
                    std::string data(static_cast<size_t>(fsz), '\0');
                    ownerIfs.read(data.data(), static_cast<std::streamsize>(data.size()));
                    const size_t dn = static_cast<size_t>(ownerIfs.gcount());
                    const bool isBin = head.find("binary") != std::string::npos && head.find("ascii") == std::string::npos;
                    size_t pos = data.find("FoamFile");
                    if (pos != std::string::npos) {
                        size_t ob = data.find('{', pos);
                        if (ob != std::string::npos) {
                            int d = 1;
                            size_t j = ob + 1;
                            while (j < dn && d > 0) {
                                if (data[j] == '{') ++d;
                                else if (data[j] == '}') --d;
                                ++j;
                            }
                            pos = j;
                        }
                    } else {
                        pos = 0;
                    }
                    while (pos < dn) {
                        if (std::isspace(static_cast<unsigned char>(data[pos]))) {
                            ++pos;
                        } else if (pos + 1 < dn && data[pos] == '/' && data[pos + 1] == '/') {
                            pos += 2;
                            while (pos < dn && data[pos] != '\n') ++pos;
                        } else if (pos + 1 < dn && data[pos] == '/' && data[pos + 1] == '*') {
                            pos += 2;
                            while (pos + 1 < dn && !(data[pos] == '*' && data[pos + 1] == '/')) ++pos;
                            pos = (pos + 1 < dn) ? (pos + 2) : dn;
                        } else {
                            break;
                        }
                    }
                    uint64_t listCnt = 0;
                    bool hasCnt = false;
                    while (pos < dn && std::isdigit(static_cast<unsigned char>(data[pos]))) {
                        listCnt = listCnt * 10ULL + static_cast<uint64_t>(data[pos] - '0');
                        hasCnt = true;
                        ++pos;
                    }
                    while (pos < dn && std::isspace(static_cast<unsigned char>(data[pos]))) ++pos;
                    if (pos < dn && data[pos] == '(') {
                        ++pos;
                        if (hasCnt && pdFaces == 0) pdFaces = listCnt;
                        int64_t maxC = -1;
                        if (isBin && hasCnt) {
                            const size_t avail = dn - pos;
                            if (head.find("label=64") != std::string::npos && avail >= static_cast<size_t>(listCnt) * 8ULL) {
                                const int64_t* arr = reinterpret_cast<const int64_t*>(data.data() + pos);
                                for (uint64_t k = 0; k < listCnt; ++k) if (arr[k] > maxC) maxC = arr[k];
                            } else if (avail >= static_cast<size_t>(listCnt) * 4ULL) {
                                const int32_t* arr = reinterpret_cast<const int32_t*>(data.data() + pos);
                                for (uint64_t k = 0; k < listCnt; ++k) if (static_cast<int64_t>(arr[k]) > maxC) maxC = arr[k];
                            }
                        } else {
                            uint64_t parsed = 0;
                            while (pos < dn) {
                                const unsigned char ch = static_cast<unsigned char>(data[pos]);
                                if (ch == ')') break;
                                if (ch >= '0' && ch <= '9') {
                                    int64_t v = 0;
                                    while (pos < dn && data[pos] >= '0' && data[pos] <= '9') {
                                        v = v * 10 + (data[pos] - '0');
                                        ++pos;
                                    }
                                    if (v > maxC) maxC = v;
                                    ++parsed;
                                } else {
                                    ++pos;
                                }
                            }
                            if (pdFaces == 0 && parsed > 0) pdFaces = parsed;
                        }
                        if (maxC >= 0) pdCells = static_cast<uint64_t>(maxC + 1);
                    }
                }
            }
            snap.nCells += pdCells;
            snap.nPoints += pdPoints;
            snap.nFaces += pdFaces;
            snap.nInternalFaces += pdIntFaces;
        }
        std::ifstream bIfs(pd / "boundary");
        if (!bIfs) continue;
        std::ostringstream bss;
        bss << bIfs.rdbuf();
        const std::string raw = bss.str();
        size_t pos = raw.find("FoamFile");
        if (pos != std::string::npos) {
            size_t ob = raw.find('{', pos);
            if (ob != std::string::npos) {
                int d = 1;
                size_t j = ob + 1;
                while (j < raw.size() && d > 0) {
                    if (raw[j] == '{') ++d;
                    else if (raw[j] == '}') --d;
                    ++j;
                }
                pos = j;
            }
        } else {
            pos = 0;
        }
        size_t op = raw.find('(', pos);
        if (op == std::string::npos) continue;
        size_t i = op + 1;
        while (i < raw.size()) {
            while (i < raw.size() && std::isspace(static_cast<unsigned char>(raw[i]))) ++i;
            if (i >= raw.size() || raw[i] == ')') break;
            if (raw[i] == '/' && i + 1 < raw.size() && raw[i + 1] == '/') {
                while (i < raw.size() && raw[i] != '\n') ++i;
                continue;
            }
            const size_t ns = i;
            while (i < raw.size() && !std::isspace(static_cast<unsigned char>(raw[i])) && raw[i] != '{' && raw[i] != ')') ++i;
            const std::string pname = raw.substr(ns, i - ns);
            const size_t ob = raw.find('{', i);
            if (ob == std::string::npos) break;
            int d = 1;
            size_t j = ob + 1;
            while (j < raw.size() && d > 0) {
                if (raw[j] == '{') ++d;
                else if (raw[j] == '}') --d;
                ++j;
            }
            const std::string body = raw.substr(ob + 1, (j > ob + 1) ? (j - ob - 2) : 0);
            i = j;
            if (isExcludedPatchName(pname)) continue;

            std::string ptype = "patch";
            uint64_t nf = 0;
            std::istringstream iss(body);
            std::string tok;
            while (iss >> tok) {
                if (tok == "type" && (iss >> tok)) {
                    if (!tok.empty() && tok.back() == ';') tok.pop_back();
                    ptype = tok;
                } else if (tok == "nFaces" && (iss >> tok)) {
                    if (!tok.empty() && tok.back() == ';') tok.pop_back();
                    nf = std::strtoull(tok.c_str(), nullptr, 10);
                }
            }
            auto& agg = patchAgg[pname];
            if (agg.first.empty()) agg.first = ptype;
            agg.second += nf;
        }
    }

    for (const auto& kv : patchAgg) {
        auto mp = std::make_unique<CaseMeshPatchFbT>();
        mp->name = kv.first;
        mp->patchType = kv.second.first;
        mp->nFaces = kv.second.second;
        snap.patches.push_back(std::move(mp));
    }
}

double parseFirstScalar(const std::string& raw, double fallback, bool* outOk = nullptr) {
    size_t i = 0;
    while (i < raw.size() && !std::isdigit(static_cast<unsigned char>(raw[i])) && raw[i] != '-' && raw[i] != '+' && raw[i] != '.') {
        ++i;
    }
    if (i >= raw.size()) {
        if (outOk) *outOk = false;
        return fallback;
    }
    char* endp = nullptr;
    const double v = std::strtod(raw.c_str() + i, &endp);
    if (endp == raw.c_str() + i) {
        if (outOk) *outOk = false;
        return fallback;
    }
    if (outOk) *outOk = true;
    return v;
}

std::vector<double> parseVec3Doubles(const std::string& raw) {
    const size_t op = raw.find('(');
    const size_t cl = raw.find(')', op == std::string::npos ? 0 : op);
    if (op == std::string::npos || cl == std::string::npos) return {};
    const std::string inner = raw.substr(op + 1, cl - op - 1);
    std::istringstream iss(inner);
    double x = 0.0, y = 0.0, z = 0.0;
    if (iss >> x >> y >> z) return {x, y, z};
    return {};
}

const std::pair<std::string, FlatDictNode>* resolveBoundaryEntry(
    const FlatDictNode& bf,
    const std::string& patchName
) {
    for (auto it = bf.ordered.rbegin(); it != bf.ordered.rend(); ++it) {
        if (stripQuotes(it->first) == patchName) return &(*it);
    }
    const std::pair<std::string, FlatDictNode>* lastRegexMatch = nullptr;
    for (const auto& kv : bf.ordered) {
        if (matchOpenfoamPatchPattern(kv.first, patchName)) {
            lastRegexMatch = &kv;
        }
    }
    return lastRegexMatch;
}

std::string normalizeRtsToken(const std::string& kind, const std::string& raw) {
    if (kind == "solver") {
        if (raw == "GAMGSolver") return "GAMG";
        if (raw == "diagonalSolver") return "diagonal";
        return raw;
    }
    if (kind == "preconditioner") {
        if (raw == "noPreconditioner") return "none";
        const std::string suf = "Preconditioner";
        if (raw.size() > suf.size() && raw.compare(raw.size() - suf.size(), suf.size(), suf) == 0) {
            return raw.substr(0, raw.size() - suf.size());
        }
        return raw;
    }
    if (kind == "smoother") {
        const std::string suf = "Smoother";
        if (raw.size() > suf.size() && raw.compare(raw.size() - suf.size(), suf.size(), suf) == 0) {
            return raw.substr(0, raw.size() - suf.size());
        }
        return raw;
    }
    return raw;
}

std::string parseRtsClassFromSymbol(const std::string& line, const std::string& marker) {
    const size_t pos = line.find(marker);
    if (pos == std::string::npos) return {};
    size_t start = pos + marker.size();
    if (line.compare(start, 6, "Foam::") == 0) start += 6;
    const size_t end = line.find('>', start);
    if (end == std::string::npos) return {};
    const std::string tok = trimStr(line.substr(start, end - start));
    if (tok.empty() || tok.find(' ') != std::string::npos) return {};
    return tok;
}

void pushUniqueStr(std::vector<std::string>& vec, const std::string& val) {
    if (val.empty()) return;
    if (std::find(vec.begin(), vec.end(), val) == vec.end()) vec.push_back(val);
}

}

bool matchOpenfoamPatchPattern(const std::string& patternRaw, const std::string& patchName) {
    const std::string pat = stripQuotes(trimStr(patternRaw));
    if (pat.empty()) return false;
    if (pat == patchName) return true;
    const bool hasMeta = pat.find_first_of(".*+?()|[]^$\\") != std::string::npos;
    if (!hasMeta) return false;
    return matchAtomSeq(pat, 0, patchName, 0);
}

bool buildCaseSnapshot(
    const std::string& caseDir,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    CaseSnapshotFbT& outSnap,
    std::string& err
) {
    const fs::path root(caseDir);
    std::error_code ec;
    if (!fs::is_directory(root, ec)) {
        err = "Case directory does not exist: " + caseDir;
        return false;
    }

    parsePolyMeshHeaderAndPatches(root, outSnap);

    std::vector<std::string> relFiles;
    auto addIfFile = [&](const std::string& rel) {
        if (fs::is_regular_file(root / rel, ec)) relFiles.push_back(rel);
    };
    for (const char* sf : {
             "system/controlDict",
             "system/fvSchemes",
             "system/fvSolution",
             "system/decomposeParDict",
             "system/meshDict",
             "system/snappyHexMeshDict",
             "system/blockMeshDict",
             "system/extrudeMeshDict",
             "system/setFieldsDict",
             "system/fvOptions"
         }) {
        addIfFile(sf);
    }
    for (const char* cf : {
             "constant/thermophysicalProperties",
             "constant/transportProperties",
             "constant/turbulenceProperties",
             "constant/momentumTransport",
             "constant/physicalProperties",
             "constant/radiationProperties",
             "constant/g"
         }) {
        addIfFile(cf);
    }
    const std::string zeroSub = fs::is_directory(root / "0", ec) ? "0" : (fs::is_directory(root / "0.orig", ec) ? "0.orig" : "");
    std::vector<std::string> fieldFiles;
    if (!zeroSub.empty()) {
        for (const auto& entry : fs::directory_iterator(root / zeroSub, ec)) {
            if (!entry.is_regular_file(ec)) continue;
            const std::string fn = entry.path().filename().string();
            if (fn.empty() || fn[0] == '.') continue;
            const std::string rel = zeroSub + "/" + fn;
            relFiles.push_back(rel);
            fieldFiles.push_back(rel);
        }
        std::sort(fieldFiles.begin(), fieldFiles.end());
    }

    std::map<std::string, std::string> expandedByRel;
    if (!relFiles.empty() && (isWslAvailable() || !sshTarget.empty())) {
        std::ostringstream batch;
        batch << "TMPD=$(mktemp -d); trap 'rm -rf \"$TMPD\"' EXIT; "
              << "printf '%s\\0' ";
        for (const auto& rf : relFiles) batch << shSingleQuote(rf) << " ";
        batch << "| xargs -0 -P 8 -I{} bash -c 'f=\"$1\"; out=\"$2/$(echo \"$f\" | tr \"/\" \"_\")\"; "
              << "foamDictionary -expand \"$f\" > \"$out\" 2>/dev/null || cp \"$f\" \"$out\"' _ {} \"$TMPD\"; ";
        for (const auto& rf : relFiles) {
            std::string safe = rf;
            std::replace(safe.begin(), safe.end(), '/', '_');
            batch << "echo \"__FF_FILE_BEGIN__:" << rf << "\"; "
                  << "cat \"$TMPD/" << safe << "\" 2>/dev/null; "
                  << "echo \"\"; echo \"__FF_FILE_END__:" << rf << "\"; ";
        }
        const ProcessOutput po = runWslBash(batch.str(), distro, sshTarget, caseDir, bashrc);
        if (po.exitCode == 0 && !po.stdoutText.empty()) {
            const std::string& txt = po.stdoutText;
            size_t pos = 0;
            while (true) {
                const size_t b = txt.find("__FF_FILE_BEGIN__:", pos);
                if (b == std::string::npos) break;
                const size_t bNl = txt.find('\n', b);
                if (bNl == std::string::npos) break;
                const std::string rel = trimStr(txt.substr(b + 18, bNl - (b + 18)));
                const std::string endMarker = "__FF_FILE_END__:" + rel;
                const size_t e = txt.find(endMarker, bNl + 1);
                if (e == std::string::npos) break;
                expandedByRel[rel] = txt.substr(bNl + 1, e - (bNl + 1));
                pos = e + endMarker.size();
            }
        }
    }

    for (const auto& rf : relFiles) {
        if (expandedByRel.find(rf) == expandedByRel.end()) {
            std::ifstream ifs(root / rf, std::ios::binary);
            if (ifs) {
                std::ostringstream oss;
                oss << ifs.rdbuf();
                expandedByRel[rf] = oss.str();
            }
        }
    }

    auto parseRel = [&](const std::string& rel) -> FlatDictNode {
        auto it = expandedByRel.find(rel);
        if (it == expandedByRel.end()) return FlatDictNode{};
        return parseExpandedDict(it->second);
    };

    const FlatDictNode ctrl = parseRel("system/controlDict");
    if (const auto* n = ctrl.find("application")) outSnap.solverId = trimStr(n->rawValue);
    if (const auto* n = ctrl.find("endTime")) outSnap.endTime = parseFirstScalar(n->rawValue, outSnap.endTime);
    if (const auto* n = ctrl.find("deltaT")) outSnap.deltaT = parseFirstScalar(n->rawValue, outSnap.deltaT);
    if (const auto* n = ctrl.find("writeInterval")) outSnap.writeInterval = parseFirstScalar(n->rawValue, outSnap.writeInterval);
    if (const auto* n = ctrl.find("startFrom")) outSnap.startFrom = trimStr(n->rawValue);
    if (const auto* n = ctrl.find("startTime")) outSnap.startTime = parseFirstScalar(n->rawValue, outSnap.startTime);
    if (const auto* n = ctrl.find("stopAt")) outSnap.stopAt = trimStr(n->rawValue);
    if (const auto* n = ctrl.find("writeControl")) outSnap.writeControl = trimStr(n->rawValue);
    if (const auto* n = ctrl.find("writeFormat")) outSnap.writeFormat = trimStr(n->rawValue);
    if (const auto* n = ctrl.find("writePrecision")) outSnap.writePrecision = static_cast<uint32_t>(parseFirstScalar(n->rawValue, 6.0));
    if (const auto* n = ctrl.find("writeCompression")) {
        std::string lo = trimStr(n->rawValue);
        for (char& c : lo) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        outSnap.writeCompression = (lo == "on" || lo == "yes" || lo == "true" || lo == "compressed");
    }
    if (const auto* n = ctrl.find("timeFormat")) outSnap.timeFormat = trimStr(n->rawValue);

    const FlatDictNode decomp = parseRel("system/decomposeParDict");
    if (const auto* n = decomp.find("numberOfSubdomains")) {
        outSnap.nProcs = std::max<uint32_t>(1u, static_cast<uint32_t>(parseFirstScalar(n->rawValue, 1.0)));
    } else if (outSnap.processorCount > 0) {
        outSnap.nProcs = outSnap.processorCount;
    }

    const FlatDictNode turb = expandedByRel.count("constant/turbulenceProperties")
        ? parseRel("constant/turbulenceProperties")
        : parseRel("constant/momentumTransport");
    if (const auto* simType = turb.find("simulationType")) {
        const std::string st = trimStr(simType->rawValue);
        if (st == "laminar") {
            outSnap.turbulenceId = "laminar";
        } else if (const auto* ras = turb.find("RAS")) {
            if (const auto* m = ras->find("RASModel")) outSnap.turbulenceId = trimStr(m->rawValue);
            else if (const auto* m2 = ras->find("model")) outSnap.turbulenceId = trimStr(m2->rawValue);
        } else if (const auto* les = turb.find("LES")) {
            if (const auto* m = les->find("LESModel")) outSnap.turbulenceId = trimStr(m->rawValue);
            else if (const auto* m2 = les->find("model")) outSnap.turbulenceId = trimStr(m2->rawValue);
        }
    }

    const FlatDictNode gDict = parseRel("constant/g");
    if (const auto* gv = gDict.find("value")) {
        outSnap.gravity = parseVec3Doubles(gv->rawValue);
    }

    const FlatDictNode thermo = parseRel("constant/thermophysicalProperties");
    for (const auto& kv : thermo.ordered) {
        if (!kv.second.isSubDict && kv.first != "FoamFile") {
            auto e = std::make_unique<KeyValueFbT>();
            e->key = "thermophysicalProperties/" + kv.first;
            e->value = kv.second.rawValue;
            outSnap.constantEntries.push_back(std::move(e));
        }
    }
    if (const auto* tt = thermo.find("thermoType")) {
        for (const auto& leaf : tt->ordered) {
            if (!leaf.second.isSubDict) {
                auto e = std::make_unique<KeyValueFbT>();
                e->key = "thermophysicalProperties/thermoType/" + leaf.first;
                e->value = leaf.second.rawValue;
                outSnap.constantEntries.push_back(std::move(e));
            }
        }
    }
    if (const auto* mix = thermo.find("mixture")) {
        for (const auto& sub : mix->ordered) {
            if (sub.second.isSubDict) {
                for (const auto& leaf : sub.second.ordered) {
                    auto e = std::make_unique<KeyValueFbT>();
                    e->key = "thermophysicalProperties/mixture/" + sub.first + "/" + leaf.first;
                    e->value = leaf.second.rawValue;
                    outSnap.constantEntries.push_back(std::move(e));
                }
            }
        }
    }
    auto emitFlatConstantDict = [&](const std::string& relPath, const std::string& prefix) {
        const FlatDictNode d = parseRel(relPath);
        for (const auto& kv : d.ordered) {
            if (kv.first == "FoamFile") continue;
            if (!kv.second.isSubDict) {
                auto e = std::make_unique<KeyValueFbT>();
                e->key = prefix + "/" + kv.first;
                e->value = kv.second.rawValue;
                outSnap.constantEntries.push_back(std::move(e));
            } else {
                for (const auto& leaf : kv.second.ordered) {
                    if (!leaf.second.isSubDict) {
                        auto e = std::make_unique<KeyValueFbT>();
                        e->key = prefix + "/" + kv.first + "/" + leaf.first;
                        e->value = leaf.second.rawValue;
                        outSnap.constantEntries.push_back(std::move(e));
                    }
                }
            }
        }
    };
    emitFlatConstantDict("constant/transportProperties", "transportProperties");
    emitFlatConstantDict("constant/physicalProperties", "physicalProperties");
    emitFlatConstantDict("constant/radiationProperties", "radiationProperties");

    auto emitDictTree = [](
        const FlatDictNode& node,
        const std::string& prefix,
        std::vector<std::unique_ptr<KeyValueFbT>>& dst,
        int maxDepth
    ) {
        auto walk = [&](auto&& self, const FlatDictNode& cur, const std::string& pfx, int depth) -> void {
            if (depth > maxDepth) return;
            for (const auto& kv : cur.ordered) {
                const std::string cleanKey = stripQuotes(kv.first);
                if (cleanKey.empty() || cleanKey == "FoamFile") continue;
                const std::string fullKey = pfx + "/" + cleanKey;
                if (!kv.second.isSubDict) {
                    if (!kv.second.isNonUniform && kv.second.rawValue.size() <= 512) {
                        auto e = std::make_unique<KeyValueFbT>();
                        e->key = fullKey;
                        e->value = kv.second.rawValue;
                        dst.push_back(std::move(e));
                    }
                } else {
                    self(self, kv.second, fullKey, depth + 1);
                }
            }
        };
        walk(walk, node, prefix, 0);
    };

    emitDictTree(ctrl, "controlDict", outSnap.systemEntries, 2);
    emitDictTree(decomp, "decomposeParDict", outSnap.systemEntries, 3);
    emitDictTree(parseRel("system/fvSchemes"), "fvSchemes", outSnap.systemEntries, 3);
    emitDictTree(parseRel("system/fvSolution"), "fvSolution", outSnap.systemEntries, 4);
    emitDictTree(parseRel("system/meshDict"), "meshDict", outSnap.systemEntries, 5);
    emitDictTree(parseRel("system/snappyHexMeshDict"), "snappyHexMeshDict", outSnap.systemEntries, 5);
    emitDictTree(parseRel("system/extrudeMeshDict"), "extrudeMeshDict", outSnap.systemEntries, 3);
    emitDictTree(parseRel("system/setFieldsDict"), "setFieldsDict", outSnap.systemEntries, 3);
    emitDictTree(parseRel("system/fvOptions"), "fvOptions", outSnap.systemEntries, 3);

    if (auto bmIt = expandedByRel.find("system/blockMeshDict"); bmIt != expandedByRel.end()) {
        const std::string& bmTxt = bmIt->second;
        double scale = 1.0;
        const FlatDictNode bmNode = parseExpandedDict(bmTxt);
        if (const auto* sc = bmNode.find("scale")) scale = parseFirstScalar(sc->rawValue, 1.0);
        else if (const auto* ctm = bmNode.find("convertToMeters")) scale = parseFirstScalar(ctm->rawValue, 1.0);
        auto pushSys = [&](const std::string& k, const std::string& v) {
            auto e = std::make_unique<KeyValueFbT>();
            e->key = k;
            e->value = v;
            outSnap.systemEntries.push_back(std::move(e));
        };
        const size_t vPos = bmTxt.find("vertices");
        if (vPos != std::string::npos) {
            const size_t vOpen = bmTxt.find('(', vPos);
            if (vOpen != std::string::npos) {
                int dep = 0;
                size_t vEnd = bmTxt.size();
                for (size_t i = vOpen; i < bmTxt.size(); ++i) {
                    if (bmTxt[i] == '(') ++dep;
                    else if (bmTxt[i] == ')') { --dep; if (dep == 0) { vEnd = i; break; } }
                }
                double mn[3] = {1e30, 1e30, 1e30};
                double mx[3] = {-1e30, -1e30, -1e30};
                int vCount = 0;
                for (size_t i = vOpen + 1; i < vEnd; ++i) {
                    if (bmTxt[i] == '(') {
                        const size_t cl = bmTxt.find(')', i + 1);
                        if (cl == std::string::npos || cl > vEnd) break;
                        const auto pts = parseVec3Doubles(bmTxt.substr(i, cl - i + 1));
                        if (pts.size() == 3) {
                            for (int a = 0; a < 3; ++a) {
                                mn[a] = std::min(mn[a], pts[a] * scale);
                                mx[a] = std::max(mx[a], pts[a] * scale);
                            }
                            ++vCount;
                        }
                        i = cl;
                    }
                }
                if (vCount >= 4) {
                    std::ostringstream smin, smax;
                    smin << std::setprecision(9) << mn[0] << " " << mn[1] << " " << mn[2];
                    smax << std::setprecision(9) << mx[0] << " " << mx[1] << " " << mx[2];
                    pushSys("blockMeshDict/bboxMin", smin.str());
                    pushSys("blockMeshDict/bboxMax", smax.str());
                }
            }
        }
        const size_t hPos = bmTxt.find("hex");
        if (hPos != std::string::npos) {
            const size_t p1 = bmTxt.find(')', hPos);
            if (p1 != std::string::npos) {
                const size_t cOpen = bmTxt.find('(', p1 + 1);
                const size_t cClose = (cOpen != std::string::npos) ? bmTxt.find(')', cOpen + 1) : std::string::npos;
                if (cOpen != std::string::npos && cClose != std::string::npos) {
                    const auto dims = parseVec3Doubles(bmTxt.substr(cOpen, cClose - cOpen + 1));
                    if (dims.size() == 3) {
                        std::ostringstream scells;
                        scells << static_cast<uint32_t>(std::max(1.0, std::round(dims[0]))) << " "
                               << static_cast<uint32_t>(std::max(1.0, std::round(dims[1]))) << " "
                               << static_cast<uint32_t>(std::max(1.0, std::round(dims[2])));
                        pushSys("blockMeshDict/cells", scells.str());
                    }
                }
            }
        }
    }

    std::vector<std::string> patchOrder;
    for (const auto& mp : outSnap.patches) patchOrder.push_back(mp->name);

    for (const auto& rf : fieldFiles) {
        const std::string fname = fs::path(rf).filename().string();
        const FlatDictNode fd = parseRel(rf);
        auto fe = std::make_unique<CaseFieldEntryFbT>();
        fe->name = fname;
        if (const auto* ff = fd.find("FoamFile")) {
            if (const auto* cls = ff->find("class")) fe->fieldClass = trimStr(cls->rawValue);
        }
        if (const auto* dims = fd.find("dimensions")) fe->dimensions = trimStr(dims->rawValue);
        if (const auto* inf = fd.find("internalField")) {
            fe->internalFieldRaw = inf->rawValue;
            fe->isNonUniform = inf->isNonUniform;
            fe->nonUniformCount = inf->nonUniformCount;
            if (fname == "T" && !inf->isNonUniform) {
                bool ok = false;
                const double tVal = parseFirstScalar(inf->rawValue, 293.15, &ok);
                if (ok && tVal >= 100.0 && tVal <= 5000.0) {
                    outSnap.operatingTempK = tVal;
                    outSnap.hasOperatingTemp = true;
                }
            }
        }
        if (const auto* bf = fd.find("boundaryField")) {
            std::vector<std::string> targetPatches = patchOrder;
            if (targetPatches.empty()) {
                for (const auto& kv : bf->ordered) {
                    const std::string k = stripQuotes(kv.first);
                    if (!isExcludedPatchName(k)) targetPatches.push_back(k);
                }
            }
            for (const auto& pname : targetPatches) {
                const auto* resolved = resolveBoundaryEntry(*bf, pname);
                if (!resolved || !resolved->second.isSubDict) continue;
                auto pbc = std::make_unique<CasePatchFieldBcFbT>();
                pbc->patchName = pname;
                pbc->matchedKey = resolved->first;
                for (const auto& item : resolved->second.ordered) {
                    if (item.first == "type") {
                        pbc->bcType = trimStr(item.second.rawValue);
                    } else {
                        if (item.second.isNonUniform) {
                            pbc->isNonUniform = true;
                            pbc->nonUniformCount = std::max(pbc->nonUniformCount, item.second.nonUniformCount);
                        }
                        auto kv = std::make_unique<KeyValueFbT>();
                        kv->key = item.first;
                        kv->value = item.second.rawValue;
                        pbc->params.push_back(std::move(kv));
                    }
                }
                fe->patchBcs.push_back(std::move(pbc));
            }
        }
        outSnap.fields.push_back(std::move(fe));
    }

    outSnap.dictsHash = computeCaseDictsHashCpp(caseDir);
    outSnap.polyMeshHash = computeFastPolyMeshHashCpp(caseDir);
    outSnap.stlFiles = listCaseStlFilesCpp(caseDir);
    return true;
}

void discoverOpenfoamEnv(
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    bool includeSolvers,
    std::vector<std::string>& outSolvers,
    std::vector<std::unique_ptr<OpenFoamInstallFbT>>& outInstalls,
    OpenFoamCapabilitiesFbT& outCaps
) {
    const std::string probe =
        "echo __FF_INSTALLS__; "
        "for d in /usr/lib/openfoam/openfoam* /opt/openfoam* /usr/share/openfoam* $HOME/OpenFOAM/OpenFOAM-*; do "
        "[ -f \"$d/etc/bashrc\" ] && echo \"$d/etc/bashrc\"; done | sort -u; "
        "echo __FF_SOLVERS__; ls -1 $FOAM_APPBIN $FOAM_USER_APPBIN 2>/dev/null | grep -i foam | sort -u; "
        "echo __FF_RTS__; nm -DC $FOAM_LIBBIN/libOpenFOAM.so 2>/dev/null | grep lduMatrix:: | grep MatrixConstructorToTable | grep '::New('; "
        "echo __FF_FV__; nm -DC $FOAM_LIBBIN/libfiniteVolume.so 2>/dev/null | grep -E 'ddtScheme<double>|gradScheme<double>|snGradScheme<double>|patchDistMethod::adddictionaryConstructorToTable' | grep '::New('; "
        "echo __FF_DECOMP__; nm -DC $FOAM_LIBBIN/libdecompositionMethods.so $FOAM_LIBBIN/libscotchDecomp.so $FOAM_LIBBIN/libmetisDecomp.so 2>/dev/null | grep decompositionMethod::adddictionaryConstructorToTable | grep '::New('";

    const ProcessOutput po = runWslBash(probe, distro, sshTarget, "", bashrc);
    if (po.exitCode != 0 && po.stdoutText.empty()) return;

    std::string sec;
    std::istringstream iss(po.stdoutText);
    std::string line;
    while (std::getline(iss, line)) {
        const std::string l = trimStr(line);
        if (l.empty()) continue;
        if (l == "__FF_INSTALLS__" || l == "__FF_SOLVERS__" || l == "__FF_RTS__" || l == "__FF_FV__" || l == "__FF_DECOMP__") {
            sec = l;
            continue;
        }
        if (sec == "__FF_INSTALLS__") {
            auto inst = std::make_unique<OpenFoamInstallFbT>();
            inst->bashrc = l;
            std::string dir = l;
            const size_t p = dir.rfind("/etc/bashrc");
            if (p != std::string::npos) dir.resize(p);
            const size_t sl = dir.rfind('/');
            const std::string base = (sl != std::string::npos) ? dir.substr(sl + 1) : dir;
            inst->id = base;
            inst->label = base;
            inst->flavor = (base.find("openfoam2") != std::string::npos || base.find("v2") != std::string::npos) ? "openfoam.com" : "openfoam.org";
            outInstalls.push_back(std::move(inst));
        } else if (sec == "__FF_SOLVERS__" && includeSolvers) {
            pushUniqueStr(outSolvers, l);
        } else if (sec == "__FF_RTS__") {
            if (l.find("symMatrixConstructorToTable") != std::string::npos || l.find("asymMatrixConstructorToTable") != std::string::npos) {
                const std::string m = l.find("symMatrixConstructorToTable<") != std::string::npos ? "symMatrixConstructorToTable<" : "asymMatrixConstructorToTable<";
                const std::string tok = parseRtsClassFromSymbol(l, m);
                if (l.find("lduMatrix::solver::") != std::string::npos) pushUniqueStr(outCaps.lduSolvers, normalizeRtsToken("solver", tok));
                else if (l.find("lduMatrix::preconditioner::") != std::string::npos) pushUniqueStr(outCaps.preconditioners, normalizeRtsToken("preconditioner", tok));
                else if (l.find("lduMatrix::smoother::") != std::string::npos) pushUniqueStr(outCaps.smoothers, normalizeRtsToken("smoother", tok));
            }
        } else if (sec == "__FF_FV__") {
            const std::string tok = parseRtsClassFromSymbol(l, "addIstreamConstructorToTable<");
            if (!tok.empty()) {
                if (l.find("ddtScheme") != std::string::npos) pushUniqueStr(outCaps.ddtSchemes, tok);
                else if (l.find("gradScheme") != std::string::npos) pushUniqueStr(outCaps.gradSchemes, tok);
                else if (l.find("snGradScheme") != std::string::npos) pushUniqueStr(outCaps.snGradSchemes, tok);
            }
            const std::string wt = parseRtsClassFromSymbol(l, "patchDistMethod::adddictionaryConstructorToTable<");
            if (!wt.empty()) pushUniqueStr(outCaps.wallDistMethods, wt);
        } else if (sec == "__FF_DECOMP__") {
            const std::string dt = parseRtsClassFromSymbol(l, "decompositionMethod::adddictionaryConstructorToTable<");
            if (!dt.empty()) pushUniqueStr(outCaps.decompMethods, dt);
        }
    }
}

}
