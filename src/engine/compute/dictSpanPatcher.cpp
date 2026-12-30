#include "dictSpanPatcher.hpp"
#include "mesherDictWriter.hpp"
#include "wslConpty.hpp"

#include <algorithm>
#include <cctype>
#include <filesystem>
#include <fstream>
#include <map>
#include <set>
#include <sstream>

namespace ff::compute {

namespace fs = std::filesystem;

namespace {

struct EntrySpan {
    std::string rawKey;
    std::string unquotedKey;
    size_t stmtStart = 0;
    size_t rhsStart = 0;
    size_t rhsEnd = 0;
    size_t stmtEnd = 0;
    bool isSubDict = false;
    size_t openBrace = 0;
    size_t closeBrace = 0;
    std::vector<EntrySpan> children;
};

struct SpanScanner {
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

    void scanBlock(std::vector<EntrySpan>& out, bool stopAtBrace) {
        while (pos < src.size()) {
            skipWsAndComments();
            if (pos >= src.size()) break;
            if (stopAtBrace && src[pos] == '}') {
                ++pos;
                break;
            }
            if (src[pos] == ';') { ++pos; continue; }
            if (src[pos] == '#') {
                const size_t lineEnd = src.find('\n', pos);
                const size_t codeStart = src.find("#{", pos);
                if (codeStart != std::string::npos && (lineEnd == std::string::npos || codeStart < lineEnd)) {
                    const size_t codeEnd = src.find("#}", codeStart + 2);
                    pos = (codeEnd != std::string::npos) ? (codeEnd + 2) : src.size();
                } else {
                    pos = (lineEnd != std::string::npos) ? (lineEnd + 1) : src.size();
                }
                continue;
            }

            EntrySpan entry;
            entry.stmtStart = pos;
            if (src[pos] == '"') {
                const size_t ks = pos++;
                while (pos < src.size()) {
                    if (src[pos] == '\\' && pos + 1 < src.size()) { pos += 2; continue; }
                    if (src[pos] == '"') { ++pos; break; }
                    ++pos;
                }
                entry.rawKey = src.substr(ks, pos - ks);
                entry.unquotedKey = (entry.rawKey.size() >= 2) ? entry.rawKey.substr(1, entry.rawKey.size() - 2) : entry.rawKey;
            } else {
                const size_t ks = pos;
                while (pos < src.size() && !std::isspace(static_cast<unsigned char>(src[pos])) &&
                       src[pos] != '{' && src[pos] != '}' && src[pos] != ';') {
                    ++pos;
                }
                entry.rawKey = src.substr(ks, pos - ks);
                entry.unquotedKey = entry.rawKey;
            }
            if (entry.rawKey.empty()) { ++pos; continue; }

            skipWsAndComments();
            if (pos < src.size() && src[pos] == '{') {
                entry.isSubDict = true;
                entry.openBrace = pos;
                ++pos;
                scanBlock(entry.children, true);
                entry.closeBrace = (pos > 0 && src[pos - 1] == '}') ? (pos - 1) : pos;
                entry.stmtEnd = pos;
                out.push_back(std::move(entry));
                continue;
            }

            entry.rhsStart = pos;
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
                if (c == '/' && pos + 1 < src.size() && src[pos + 1] == '/') {
                    while (pos < src.size() && src[pos] != '\n') ++pos;
                    continue;
                }
                if (c == '"') { inStr = true; ++pos; continue; }
                if (c == '(') { ++parenDepth; ++pos; continue; }
                if (c == ')') { if (parenDepth > 0) --parenDepth; ++pos; continue; }
                if (c == ';' && parenDepth == 0) break;
                if (c == '}' && parenDepth == 0) break;
                ++pos;
            }
            entry.rhsEnd = pos;
            while (entry.rhsEnd > entry.rhsStart && std::isspace(static_cast<unsigned char>(src[entry.rhsEnd - 1]))) {
                --entry.rhsEnd;
            }
            if (pos < src.size() && src[pos] == ';') ++pos;
            entry.stmtEnd = pos;
            out.push_back(std::move(entry));
        }
    }
};

const EntrySpan* findByKeyPath(const std::vector<EntrySpan>& list, const std::vector<std::string>& path, size_t idx = 0) {
    if (idx >= path.size()) return nullptr;
    const std::string& target = path[idx];
    const EntrySpan* match = nullptr;
    for (const auto& e : list) {
        if (e.rawKey == target || e.unquotedKey == target) {
            match = &e;
        }
    }
    if (!match) return nullptr;
    if (idx + 1 == path.size()) return match;
    if (!match->isSubDict) return nullptr;
    return findByKeyPath(match->children, path, idx + 1);
}

fs::path findTemplateFile(const std::string& relPath) {
    std::error_code ec;
    std::vector<fs::path> roots = {
        fs::current_path(ec) / "assets" / "templates",
        fs::current_path(ec).parent_path() / "assets" / "templates",
        fs::current_path(ec).parent_path().parent_path() / "assets" / "templates",
    };
    for (const auto& base : roots) {
        const fs::path cand = base / relPath;
        if (fs::is_regular_file(cand, ec)) return cand;
    }
    return {};
}

uint64_t parseNonUniformListCount(const std::string& rhs) {
    if (rhs.find("nonuniform") == std::string::npos) return 0;
    const size_t gt = rhs.find('>');
    if (gt == std::string::npos) return 0;
    size_t i = gt + 1;
    while (i < rhs.size() && !std::isdigit(static_cast<unsigned char>(rhs[i]))) ++i;
    if (i >= rhs.size()) return 0;
    uint64_t count = 0;
    while (i < rhs.size() && std::isdigit(static_cast<unsigned char>(rhs[i]))) {
        count = count * 10 + static_cast<uint64_t>(rhs[i] - '0');
        ++i;
    }
    return count;
}

void normalizeBoundaryFieldWhitespace(std::string& text) {
    std::vector<EntrySpan> tree;
    SpanScanner sc{text, 0};
    sc.scanBlock(tree, false);
    const EntrySpan* bf = findByKeyPath(tree, {"boundaryField"});
    if (!bf || !bf->isSubDict || bf->closeBrace <= bf->openBrace) {
        return;
    }
    const std::string inner = text.substr(bf->openBrace + 1, bf->closeBrace - bf->openBrace - 1);
    std::vector<std::string> lines;
    size_t start = 0;
    while (start <= inner.size()) {
        const size_t nl = inner.find('\n', start);
        std::string line = (nl == std::string::npos)
            ? inner.substr(start)
            : inner.substr(start, nl - start);
        if (!line.empty() && line.back() == '\r') {
            line.pop_back();
        }
        bool isBlank = true;
        for (char c : line) {
            if (c != ' ' && c != '\t') {
                isBlank = false;
                break;
            }
        }
        if (isBlank) {
            if (!lines.empty() && !lines.back().empty()) {
                lines.emplace_back();
            }
        } else {
            lines.push_back(std::move(line));
        }
        if (nl == std::string::npos) {
            break;
        }
        start = nl + 1;
    }
    while (!lines.empty() && lines.back().empty()) {
        lines.pop_back();
    }
    std::string cleaned = "\n";
    for (const auto& l : lines) {
        cleaned += l;
        cleaned.push_back('\n');
    }
    text.replace(bf->openBrace + 1, bf->closeBrace - bf->openBrace - 1, cleaned);
}

bool applySingleEditInMemory(std::string& text, const CaseDictEditFbT& edit, std::string& err) {
    if (edit.bcType == "__cleanInit0__") {
        uint64_t meshCells = 0;
        std::set<std::string> validPatches;
        for (const auto& kv : edit.extraParams) {
            if (!kv) continue;
            if (kv->key == "nCells" && !kv->value.empty()) {
                meshCells = std::strtoull(kv->value.c_str(), nullptr, 10);
            } else if (kv->key == "validPatches" && !kv->value.empty()) {
                size_t pos = 0;
                while (pos <= kv->value.size()) {
                    const size_t comma = kv->value.find(',', pos);
                    const std::string item = (comma == std::string::npos)
                        ? kv->value.substr(pos)
                        : kv->value.substr(pos, comma - pos);
                    if (!item.empty()) validPatches.insert(item);
                    if (comma == std::string::npos) break;
                    pos = comma + 1;
                }
            }
        }

        std::vector<EntrySpan> initTree;
        SpanScanner isc{text, 0};
        isc.scanBlock(initTree, false);
        const EntrySpan* inf = findByKeyPath(initTree, {"internalField"});
        const EntrySpan* bf = findByKeyPath(initTree, {"boundaryField"});

        bool needsRebuild = (!bf || !bf->isSubDict);
        if (!needsRebuild && inf && !inf->isSubDict && meshCells > 0) {
            const std::string rhs = text.substr(inf->rhsStart, inf->rhsEnd - inf->rhsStart);
            const uint64_t nuCount = parseNonUniformListCount(rhs);
            if (nuCount > 0 && nuCount != meshCells) {
                needsRebuild = true;
            }
        }

        if (needsRebuild) {
            const fs::path tpl = findTemplateFile(edit.relPath);
            if (!tpl.empty()) {
                std::ifstream ifs(tpl, std::ios::binary);
                if (ifs) {
                    std::ostringstream oss;
                    oss << ifs.rdbuf();
                    text = oss.str();
                }
            }
            std::vector<EntrySpan> tplTree;
            SpanScanner tsc{text, 0};
            tsc.scanBlock(tplTree, false);
            if (const EntrySpan* tbf = findByKeyPath(tplTree, {"boundaryField"}); tbf && tbf->isSubDict) {
                text.replace(tbf->openBrace + 1, tbf->closeBrace - tbf->openBrace - 1, "\n");
            }
            std::vector<EntrySpan> tplTree2;
            SpanScanner tsc2{text, 0};
            tsc2.scanBlock(tplTree2, false);
            if (const EntrySpan* tinf = findByKeyPath(tplTree2, {"internalField"}); tinf && !tinf->isSubDict && !edit.value.empty()) {
                text.replace(tinf->rhsStart, tinf->rhsEnd - tinf->rhsStart, edit.value);
            }
            return true;
        }

        if (bf && bf->isSubDict && bf->closeBrace < text.size()) {
            const size_t afterBf = bf->closeBrace + 1;
            bool hasStrayToken = false;
            size_t k = afterBf;
            while (k < text.size()) {
                while (k < text.size() && std::isspace(static_cast<unsigned char>(text[k]))) ++k;
                if (k >= text.size()) break;
                if (k + 1 < text.size() && text[k] == '/' && text[k + 1] == '/') {
                    while (k < text.size() && text[k] != '\n') ++k;
                    continue;
                }
                hasStrayToken = true;
                break;
            }
            if (hasStrayToken) {
                text.erase(afterBf);
                text += "\n\n// ************************************************************************* //\n";
            }
        }

        if (!validPatches.empty() && bf && bf->isSubDict) {
            auto isRegexPatchKey = [](const std::string& raw, const std::string& unquoted) -> bool {
                const bool quoted = raw.size() >= 2 && (raw.front() == '"' || raw.front() == '\'');
                if (!quoted) return false;
                return unquoted.find_first_of(".*+?()|[]^$") != std::string::npos;
            };
            std::vector<std::pair<size_t, size_t>> removeRanges;
            for (const auto& child : bf->children) {
                if (!child.isSubDict) continue;
                if (isRegexPatchKey(child.rawKey, child.unquotedKey)) continue;
                if (validPatches.find(child.unquotedKey) == validPatches.end() &&
                    validPatches.find(child.rawKey) == validPatches.end()) {
                    removeRanges.emplace_back(child.stmtStart, child.stmtEnd);
                }
            }
            for (auto it = removeRanges.rbegin(); it != removeRanges.rend(); ++it) {
                if (it->second <= text.size() && it->second > it->first) {
                    text.erase(it->first, it->second - it->first);
                }
            }
        }
        return true;
    }

    std::vector<EntrySpan> tree;
    SpanScanner sc{text, 0};
    sc.scanBlock(tree, false);

    if (edit.bcType == "__syncControlDictResiduals__") {
        std::vector<std::string> activeList;
        std::set<std::string> activeSet;
        {
            std::istringstream iss(edit.value);
            std::string tok;
            while (iss >> tok) {
                if (activeSet.insert(tok).second) {
                    activeList.push_back(tok);
                }
            }
        }
        const std::set<std::string> turbFields = {"k", "epsilon", "omega", "nuTilda", "nut"};
        const EntrySpan* functionsDict = findByKeyPath(tree, {"functions"});
        if (!functionsDict || !functionsDict->isSubDict) {
            return true;
        }
        auto toLowerTrimmed = [](const std::string& raw) -> std::string {
            size_t a = 0;
            while (a < raw.size() && std::isspace(static_cast<unsigned char>(raw[a]))) ++a;
            size_t b = raw.size();
            while (b > a && std::isspace(static_cast<unsigned char>(raw[b - 1]))) --b;
            std::string out = raw.substr(a, b - a);
            std::transform(out.begin(), out.end(), out.begin(), [](unsigned char c) {
                return static_cast<char>(std::tolower(c));
            });
            return out;
        };
        auto unquoteToken = [](const std::string& raw) -> std::string {
            if (raw.size() >= 2 && ((raw.front() == '"' && raw.back() == '"') || (raw.front() == '\'' && raw.back() == '\''))) {
                return raw.substr(1, raw.size() - 2);
            }
            return raw;
        };
        struct RhsReplacement {
            size_t rhsStart;
            size_t rhsEnd;
            std::string newRhs;
        };
        std::vector<RhsReplacement> replacements;
        for (const auto& child : functionsDict->children) {
            if (!child.isSubDict) continue;
            const std::string keyLower = toLowerTrimmed(child.unquotedKey);
            bool isResidualDict = (keyLower == "residuals" || keyLower == "solverinfo");
            if (!isResidualDict) {
                for (const auto& entry : child.children) {
                    if (!entry.isSubDict && entry.unquotedKey == "type") {
                        const std::string typeVal = toLowerTrimmed(text.substr(entry.rhsStart, entry.rhsEnd - entry.rhsStart));
                        if (typeVal == "residuals" || typeVal == "solverinfo") {
                            isResidualDict = true;
                            break;
                        }
                    }
                }
            }
            if (!isResidualDict) continue;
            const EntrySpan* fieldsEntry = nullptr;
            for (const auto& entry : child.children) {
                if (!entry.isSubDict && entry.unquotedKey == "fields") {
                    fieldsEntry = &entry;
                    break;
                }
            }
            if (!fieldsEntry) continue;
            const std::string existingRhs = text.substr(fieldsEntry->rhsStart, fieldsEntry->rhsEnd - fieldsEntry->rhsStart);
            const size_t openParen = existingRhs.find('(');
            const size_t closeParen = existingRhs.rfind(')');
            if (openParen == std::string::npos || closeParen == std::string::npos || closeParen <= openParen) {
                continue;
            }
            const std::string inner = existingRhs.substr(openParen + 1, closeParen - openParen - 1);
            std::vector<std::string> existingTokens;
            bool hasWildcard = false;
            std::istringstream tiss(inner);
            std::string tok;
            while (tiss >> tok) {
                const std::string clean = unquoteToken(tok);
                if (clean == ".*" || clean == ".+" || clean.find(".*") != std::string::npos || clean.find(".+") != std::string::npos) {
                    hasWildcard = true;
                    break;
                }
                existingTokens.push_back(tok);
            }
            if (existingTokens.empty() || hasWildcard) continue;
            std::vector<std::string> merged;
            std::set<std::string> seen;
            for (const auto& rawTok : existingTokens) {
                const std::string clean = unquoteToken(rawTok);
                if (turbFields.count(clean) > 0 && activeSet.count(clean) == 0) {
                    continue;
                }
                if (seen.insert(clean).second) {
                    merged.push_back(rawTok);
                }
            }
            for (const auto& field : activeList) {
                if (turbFields.count(field) == 0 || field == "nut") continue;
                if (seen.insert(field).second) {
                    merged.push_back(field);
                }
            }
            std::string newRhs = "(";
            for (size_t i = 0; i < merged.size(); ++i) {
                if (i > 0) newRhs.push_back(' ');
                newRhs += merged[i];
            }
            newRhs.push_back(')');
            if (newRhs != existingRhs) {
                replacements.push_back({fieldsEntry->rhsStart, fieldsEntry->rhsEnd, std::move(newRhs)});
            }
        }
        std::sort(replacements.begin(), replacements.end(), [](const RhsReplacement& a, const RhsReplacement& b) {
            return a.rhsStart > b.rhsStart;
        });
        for (const auto& rep : replacements) {
            text.replace(rep.rhsStart, rep.rhsEnd - rep.rhsStart, rep.newRhs);
        }
        return true;
    }

    if (edit.bcType == "__polyPatchType__" && !edit.patchName.empty()) {
        size_t searchStart = 0;
        for (const auto& e : tree) {
            if (e.isSubDict && (e.rawKey == "FoamFile" || e.unquotedKey == "FoamFile")) {
                searchStart = e.stmtEnd;
                break;
            }
        }
        size_t openParen = std::string::npos;
        {
            size_t p = searchStart;
            while (p < text.size()) {
                if (p + 1 < text.size() && text[p] == '/' && text[p + 1] == '/') {
                    p += 2;
                    while (p < text.size() && text[p] != '\n') ++p;
                    continue;
                }
                if (p + 1 < text.size() && text[p] == '/' && text[p + 1] == '*') {
                    p += 2;
                    while (p + 1 < text.size() && !(text[p] == '*' && text[p + 1] == '/')) ++p;
                    if (p + 1 < text.size()) p += 2;
                    continue;
                }
                if (text[p] == '(') {
                    openParen = p;
                    break;
                }
                ++p;
            }
        }
        const size_t closeParen = text.rfind(')');
        if (openParen == std::string::npos || closeParen == std::string::npos || closeParen <= openParen) {
            return true;
        }
        std::vector<EntrySpan> patchTree;
        SpanScanner psc{text, openParen + 1};
        psc.scanBlock(patchTree, false);
        const EntrySpan* pEntry = nullptr;
        for (const auto& e : patchTree) {
            if (e.isSubDict && (e.rawKey == edit.patchName || e.unquotedKey == edit.patchName)) {
                pEntry = &e;
                break;
            }
        }
        if (!pEntry) {
            return true;
        }
        const EntrySpan* typeSpan = nullptr;
        const EntrySpan* inGroupsSpan = nullptr;
        for (const auto& c : pEntry->children) {
            if (!c.isSubDict && (c.rawKey == "type" || c.unquotedKey == "type")) {
                typeSpan = &c;
            } else if (!c.isSubDict && (c.rawKey == "inGroups" || c.unquotedKey == "inGroups")) {
                inGroupsSpan = &c;
            }
        }
        if (inGroupsSpan && edit.value != "wall") {
            const std::string igVal = text.substr(inGroupsSpan->rhsStart, inGroupsSpan->rhsEnd - inGroupsSpan->rhsStart);
            if (igVal.find("wall") != std::string::npos) {
                std::string nextIg = "List<word> 1(" + edit.value + ")";
                if (edit.value == "patch") {
                    nextIg = "List<word> 0()";
                }
                if (typeSpan && typeSpan->rhsStart > inGroupsSpan->rhsStart) {
                    const size_t tStart = typeSpan->rhsStart;
                    const size_t tEnd = typeSpan->rhsEnd;
                    text.replace(tStart, tEnd - tStart, edit.value);
                    text.replace(inGroupsSpan->rhsStart, inGroupsSpan->rhsEnd - inGroupsSpan->rhsStart, nextIg);
                    return true;
                }
                text.replace(inGroupsSpan->rhsStart, inGroupsSpan->rhsEnd - inGroupsSpan->rhsStart, nextIg);
                if (typeSpan) {
                    text.replace(typeSpan->rhsStart, typeSpan->rhsEnd - typeSpan->rhsStart, edit.value);
                }
                return true;
            }
        }
        if (typeSpan) {
            text.replace(typeSpan->rhsStart, typeSpan->rhsEnd - typeSpan->rhsStart, edit.value);
        }
        return true;
    }

    if (edit.isRegexOverride && !edit.patchName.empty()) {
        const std::vector<std::string> bfPath = {"boundaryField"};
        const EntrySpan* bf = findByKeyPath(tree, bfPath);
        if (!bf || !bf->isSubDict) {
            err = "Missing boundaryField block for literal patch override";
            return false;
        }
        auto buildInnerBody = [&]() -> std::string {
            std::ostringstream blk;
            if (edit.bcType == "__raw__") {
                std::string raw = edit.value;
                size_t a = 0;
                while (a < raw.size() && std::isspace(static_cast<unsigned char>(raw[a]))) ++a;
                size_t b = raw.size();
                while (b > a && std::isspace(static_cast<unsigned char>(raw[b - 1]))) --b;
                if (b > a + 1 && raw[a] == '{' && raw[b - 1] == '}') {
                    ++a;
                    --b;
                }
                std::istringstream iss(raw.substr(a, b - a));
                std::string line;
                blk << "\n";
                while (std::getline(iss, line)) {
                    size_t ls = 0;
                    while (ls < line.size() && (line[ls] == ' ' || line[ls] == '\t')) ++ls;
                    size_t le = line.size();
                    while (le > ls && (line[le - 1] == '\r' || line[le - 1] == ' ' || line[le - 1] == '\t')) --le;
                    if (le > ls) {
                        blk << "        " << line.substr(ls, le - ls) << "\n";
                    }
                }
                blk << "    ";
                return blk.str();
            }
            blk << "\n        type            " << edit.bcType << ";\n";
            for (const auto& kv : edit.extraParams) {
                blk << "        " << kv->key << "    " << kv->value << ";\n";
            }
            if (!edit.value.empty()) blk << "        value           " << edit.value << ";\n";
            blk << "    ";
            return blk.str();
        };
        const std::string innerBody = buildInnerBody();
        const std::vector<std::string> pPath = {"boundaryField", edit.patchName};
        if (const EntrySpan* existing = findByKeyPath(tree, pPath)) {
            text.replace(existing->openBrace + 1, existing->closeBrace - existing->openBrace - 1, innerBody);
            return true;
        }
        std::ostringstream blk;
        blk << "\n    " << edit.patchName << "\n    {" << innerBody << "}\n";
        text.insert(bf->closeBrace, blk.str());
        return true;
    }

    if (edit.keyPath.empty()) {
        err = "Empty keyPath in CaseDictEdit";
        return false;
    }

    if (const EntrySpan* hit = findByKeyPath(tree, edit.keyPath)) {
        if (hit->isSubDict) {
            err = "Cannot assign scalar value to subdict key: " + edit.keyPath.back();
            return false;
        }
        if (edit.bcType == "__fieldInitIfUniform__") {
            const std::string curRhs = text.substr(hit->rhsStart, hit->rhsEnd - hit->rhsStart);
            if (curRhs.find("nonuniform") != std::string::npos) {
                return true;
            }
        }
        text.replace(hit->rhsStart, hit->rhsEnd - hit->rhsStart, edit.value);
        return true;
    }

    if (edit.keyPath.size() >= 2) {
        std::vector<std::string> parentPath(edit.keyPath.begin(), edit.keyPath.end() - 1);
        if (const EntrySpan* parent = findByKeyPath(tree, parentPath); parent && parent->isSubDict) {
            const std::string indent(parentPath.size() * 4, ' ');
            const std::string line = indent + edit.keyPath.back() + "    " + edit.value + ";\n";
            text.insert(parent->closeBrace, line);
            return true;
        }
        size_t matchedDepth = 0;
        const EntrySpan* ancestor = nullptr;
        for (size_t d = parentPath.size(); d > 0; --d) {
            std::vector<std::string> sub(parentPath.begin(), parentPath.begin() + static_cast<std::ptrdiff_t>(d));
            if (const EntrySpan* found = findByKeyPath(tree, sub); found && found->isSubDict) {
                matchedDepth = d;
                ancestor = found;
                break;
            }
        }
        std::ostringstream blk;
        for (size_t d = matchedDepth; d < parentPath.size(); ++d) {
            const std::string ind(d * 4, ' ');
            blk << "\n" << ind << parentPath[d] << "\n" << ind << "{\n";
        }
        blk << std::string(parentPath.size() * 4, ' ') << edit.keyPath.back() << "    " << edit.value << ";\n";
        for (size_t d = parentPath.size(); d > matchedDepth; --d) {
            blk << std::string((d - 1) * 4, ' ') << "}\n";
        }
        if (ancestor) {
            text.insert(ancestor->closeBrace, blk.str());
        } else {
            size_t insertPos = text.rfind("// ****");
            if (insertPos == std::string::npos) insertPos = text.size();
            text.insert(insertPos, blk.str());
        }
        return true;
    }

    size_t insertPos = text.rfind("// ****");
    if (insertPos == std::string::npos) insertPos = text.size();
    const std::string line = edit.keyPath.back() + "    " + edit.value + ";\n";
    text.insert(insertPos, line);
    return true;
}

}

bool applyCaseDictPatches(
    const std::string& caseDir,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    const std::vector<std::unique_ptr<CaseDictEditFbT>>& edits,
    std::vector<std::string>& outFilesWritten,
    std::string& outValidatedRaw,
    std::string& err
) {
    if (edits.empty()) return true;
    const fs::path root(caseDir);
    std::error_code ec;
    if (!fs::is_directory(root, ec)) {
        err = "Case directory does not exist: " + caseDir;
        return false;
    }

    std::map<std::string, std::vector<const CaseDictEditFbT*>> grouped;
    for (const auto& ed : edits) {
        if (!ed || ed->relPath.empty()) continue;
        if (ed->relPath.find("..") != std::string::npos) {
            err = "Unsafe relative path in CasePatchReq: " + ed->relPath;
            return false;
        }
        grouped[ed->relPath].push_back(ed.get());
    }

    std::vector<std::string> touched;
    for (const auto& kv : grouped) {
        const std::string& rel = kv.first;
        const fs::path target = root / rel;
        if (!kv.second.empty() && kv.second[0]->bcType == "__archiveUnusedField__") {
            if (fs::is_regular_file(target, ec)) {
                const fs::path backupDir = root / "freeFOAM" / "backup" / "unusedFields";
                fs::create_directories(backupDir, ec);
                const fs::path dst = backupDir / target.filename();
                if (fs::exists(dst, ec)) {
                    fs::remove(dst, ec);
                }
                ec.clear();
                fs::rename(target, dst, ec);
                if (ec) {
                    ec.clear();
                    fs::copy_file(target, dst, fs::copy_options::overwrite_existing, ec);
                    if (!ec) {
                        fs::remove(target, ec);
                    }
                }
            }
            continue;
        }
        if (!kv.second.empty() && kv.second[0]->bcType == "__foamDictWrite__") {
            const std::string& rawDict = kv.second[0]->value;
            fs::create_directories(target.parent_path(), ec);
            const std::string tmpRel = rel + ".fftmp";
            const fs::path tmpPath = root / tmpRel;
            {
                std::ofstream tofs(tmpPath, std::ios::binary | std::ios::trunc);
                if (!tofs) {
                    err = "Failed writing staging file: " + tmpRel;
                    return false;
                }
                tofs.write(rawDict.data(), static_cast<std::streamsize>(rawDict.size()));
                if (!tofs.good()) {
                    err = "Write error on staging file: " + tmpRel;
                    return false;
                }
            }
            if (isWslAvailable() || !sshTarget.empty()) {
                const std::string okRel = rel + ".ffok";
                const fs::path okPath = root / okRel;
                std::ostringstream fcmd;
                fcmd << "foamDictionary -expand " << shSingleQuote(tmpRel) << " > " << shSingleQuote(okRel) << " 2>&1";
                const ProcessOutput po = runWslBash(fcmd.str(), distro, sshTarget, caseDir, bashrc);
                if (po.exitCode != 0) {
                    std::string detail = po.stdoutText;
                    if (fs::is_regular_file(okPath, ec)) {
                        std::ifstream eifs(okPath, std::ios::binary);
                        std::ostringstream eoss;
                        eoss << eifs.rdbuf();
                        detail = eoss.str();
                    }
                    fs::remove(tmpPath, ec);
                    fs::remove(okPath, ec);
                    err = "OpenFOAM foamDictionary rejected '" + rel + "': " + detail;
                    return false;
                }
                fs::remove(tmpPath, ec);
                std::string expandedText;
                {
                    std::ifstream okIfs(okPath, std::ios::binary);
                    std::ostringstream okOss;
                    okOss << okIfs.rdbuf();
                    expandedText = okOss.str();
                }
                fs::remove(okPath, ec);
                normalizeFreeFoamHeader(rel, expandedText);
                if (!writeLfFile(target, expandedText, err)) {
                    return false;
                }
                outValidatedRaw = "VALID_OK";
            } else {
                std::string stagedText = rawDict;
                fs::remove(tmpPath, ec);
                normalizeFreeFoamHeader(rel, stagedText);
                if (!writeLfFile(target, stagedText, err)) {
                    return false;
                }
            }
            outFilesWritten.push_back(rel);
            continue;
        }
        std::string content;
        if (!fs::is_regular_file(target, ec) && !kv.second.empty() && kv.second[0]->bcType == "__polyPatchType__") {
            continue;
        }
        if (fs::is_regular_file(target, ec)) {
            std::ifstream ifs(target, std::ios::binary);
            if (!ifs) {
                err = "Failed reading existing case file: " + rel;
                return false;
            }
            std::ostringstream oss;
            oss << ifs.rdbuf();
            content = oss.str();
        } else {
            const fs::path tpl = findTemplateFile(rel);
            if (!tpl.empty()) {
                std::ifstream ifs(tpl, std::ios::binary);
                std::ostringstream oss;
                oss << ifs.rdbuf();
                content = oss.str();
            } else {
                content = "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    object      " +
                    fs::path(rel).filename().string() + ";\n}\n\n";
            }
        }

        for (const CaseDictEditFbT* ed : kv.second) {
            if (!applySingleEditInMemory(content, *ed, err)) {
                err = "Byte-span patch failed on '" + rel + "' (existing file untouched): " + err;
                return false;
            }
        }
        normalizeBoundaryFieldWhitespace(content);
        normalizeFreeFoamHeader(rel, content);

        fs::create_directories(target.parent_path(), ec);
        std::ofstream ofs(target, std::ios::binary | std::ios::trunc);
        if (!ofs) {
            err = "Failed writing patched file: " + rel;
            return false;
        }
        ofs.write(content.data(), static_cast<std::streamsize>(content.size()));
        if (!ofs.good()) {
            err = "Write error on patched file: " + rel;
            return false;
        }
        touched.push_back(rel);
        outFilesWritten.push_back(rel);
    }

    if (!touched.empty() && (isWslAvailable() || !sshTarget.empty())) {
        std::ostringstream vcmd;
        int checkedCount = 0;
        for (const auto& rf : touched) {
            if (rf == "constant/polyMesh/boundary") continue;
            ++checkedCount;
            vcmd << "foamDictionary -expand " << shSingleQuote(rf) << " >/dev/null 2>&1 || { "
                 << "echo \"INVALID_DICT:" << rf << "\"; foamDictionary -expand " << shSingleQuote(rf) << " 2>&1 | tail -n 10; exit 2; }; ";
        }
        if (checkedCount == 0) return true;
        vcmd << "echo VALID_OK";
        const ProcessOutput po = runWslBash(vcmd.str(), distro, sshTarget, caseDir, bashrc);
        outValidatedRaw = po.stdoutText;
        if (po.exitCode != 0 && po.stdoutText.find("INVALID_DICT:") != std::string::npos) {
            err = "OpenFOAM foamDictionary validation failed: " + po.stdoutText;
            return false;
        }
    }
    return true;
}

}
