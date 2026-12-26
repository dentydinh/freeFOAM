#include "cadRpcCodec.hpp"
#include "caseMesher.hpp"
#include "caseOpsExtra.hpp"
#include "dictSpanPatcher.hpp"
#include "ffExport.hpp"
#include "foamDictAgent.hpp"
#include "jobRunner.hpp"
#include "wslConpty.hpp"

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstdint>
#include <cstring>
#include <map>
#include <memory>
#include <mutex>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <winsock2.h>
#include <ws2tcpip.h>
#include <bcrypt.h>
#include <tlhelp32.h>
#include <psapi.h>
using SocketFd = SOCKET;
static constexpr SocketFd kInvalidSock = INVALID_SOCKET;
static inline void closeSock(SocketFd s) { if (s != INVALID_SOCKET) closesocket(s); }
#else
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
using SocketFd = int;
static constexpr SocketFd kInvalidSock = -1;
static inline void closeSock(SocketFd s) { if (s >= 0) close(s); }
#endif

namespace {

using namespace ff::compute;

struct ComputeState {
    JobRunner jobs;
    std::atomic<uint64_t> activePtys{0};
};

bool sendAll(SocketFd fd, const uint8_t* data, size_t len) {
    size_t sent = 0;
    while (sent < len) {
        const int n = send(fd, reinterpret_cast<const char*>(data + sent), static_cast<int>(len - sent), 0);
        if (n <= 0) return false;
        sent += static_cast<size_t>(n);
    }
    return true;
}

bool recvExact(SocketFd fd, uint8_t* dst, size_t len) {
    size_t got = 0;
    while (got < len) {
        const int n = recv(fd, reinterpret_cast<char*>(dst + got), static_cast<int>(len - got), 0);
        if (n <= 0) return false;
        got += static_cast<size_t>(n);
    }
    return true;
}

std::string urlDecode(const std::string& in) {
    std::string out;
    out.reserve(in.size());
    for (size_t i = 0; i < in.size(); ++i) {
        if (in[i] == '+') {
            out.push_back(' ');
        } else if (in[i] == '%' && i + 2 < in.size()) {
            const char hex[3] = {in[i + 1], in[i + 2], '\0'};
            out.push_back(static_cast<char>(std::strtoul(hex, nullptr, 16)));
            i += 2;
        } else {
            out.push_back(in[i]);
        }
    }
    return out;
}

std::map<std::string, std::string> parseQueryString(const std::string& qs) {
    std::map<std::string, std::string> m;
    size_t pos = 0;
    while (pos < qs.size()) {
        size_t amp = qs.find('&', pos);
        if (amp == std::string::npos) amp = qs.size();
        const std::string part = qs.substr(pos, amp - pos);
        const size_t eq = part.find('=');
        if (eq != std::string::npos) {
            m[urlDecode(part.substr(0, eq))] = urlDecode(part.substr(eq + 1));
        }
        pos = amp + 1;
    }
    return m;
}

bool sha1Digest(const std::string& input, uint8_t out20[20]) {
#ifdef _WIN32
    BCRYPT_ALG_HANDLE alg = nullptr;
    if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA1_ALGORITHM, nullptr, 0) != 0) return false;
    BCRYPT_HASH_HANDLE hash = nullptr;
    bool ok = false;
    if (BCryptCreateHash(alg, &hash, nullptr, 0, nullptr, 0, 0) == 0) {
        if (BCryptHashData(hash, reinterpret_cast<PUCHAR>(const_cast<char*>(input.data())), static_cast<ULONG>(input.size()), 0) == 0 &&
            BCryptFinishHash(hash, out20, 20, 0) == 0) {
            ok = true;
        }
        BCryptDestroyHash(hash);
    }
    BCryptCloseAlgorithmProvider(alg, 0);
    return ok;
#else
    (void)input; (void)out20;
    return false;
#endif
}

bool wsSendFrame(SocketFd fd, std::mutex& sendMu, uint8_t opcode, const uint8_t* payload, size_t len) {
    std::vector<uint8_t> frame;
    frame.reserve(len + 10);
    frame.push_back(static_cast<uint8_t>(0x80u | (opcode & 0x0Fu)));
    if (len < 126) {
        frame.push_back(static_cast<uint8_t>(len));
    } else if (len <= 0xFFFFu) {
        frame.push_back(126);
        frame.push_back(static_cast<uint8_t>((len >> 8) & 0xFF));
        frame.push_back(static_cast<uint8_t>(len & 0xFF));
    } else {
        frame.push_back(127);
        for (int shift = 56; shift >= 0; shift -= 8) {
            frame.push_back(static_cast<uint8_t>((static_cast<uint64_t>(len) >> shift) & 0xFF));
        }
    }
    if (payload && len > 0) frame.insert(frame.end(), payload, payload + len);
    std::lock_guard<std::mutex> lk(sendMu);
    return sendAll(fd, frame.data(), frame.size());
}

bool wsReadFrame(SocketFd fd, uint8_t& outOpcode, std::vector<uint8_t>& outPayload) {
    uint8_t hdr[2];
    if (!recvExact(fd, hdr, 2)) return false;
    outOpcode = hdr[0] & 0x0Fu;
    const bool masked = (hdr[1] & 0x80u) != 0;
    uint64_t len = hdr[1] & 0x7Fu;
    if (len == 126) {
        uint8_t ext[2];
        if (!recvExact(fd, ext, 2)) return false;
        len = (static_cast<uint64_t>(ext[0]) << 8) | ext[1];
    } else if (len == 127) {
        uint8_t ext[8];
        if (!recvExact(fd, ext, 8)) return false;
        len = 0;
        for (int i = 0; i < 8; ++i) len = (len << 8) | ext[i];
    }
    if (len > 32ULL * 1024ULL * 1024ULL) return false;
    uint8_t maskKey[4] = {0, 0, 0, 0};
    if (masked && !recvExact(fd, maskKey, 4)) return false;
    outPayload.resize(static_cast<size_t>(len));
    if (len > 0 && !recvExact(fd, outPayload.data(), static_cast<size_t>(len))) return false;
    if (masked) {
        for (size_t i = 0; i < outPayload.size(); ++i) {
            outPayload[i] ^= maskKey[i & 3];
        }
    }
    return true;
}

bool sendHttpBin(SocketFd fd, uint16_t status, const std::vector<uint8_t>& body, bool keepAlive) {
    const char* reason = (status == 200) ? "OK" : (status == 400 ? "Bad Request" : (status == 404 ? "Not Found" : "Error"));
    std::ostringstream oss;
    oss << "HTTP/1.1 " << status << " " << reason << "\r\n"
        << "Content-Type: application/octet-stream\r\n"
        << "Content-Length: " << body.size() << "\r\n"
        << "Access-Control-Allow-Origin: *\r\n"
        << "Connection: " << (keepAlive ? "keep-alive" : "close") << "\r\n\r\n";
    const std::string hdr = oss.str();
    if (body.size() <= 262144) {
        std::string combined;
        combined.reserve(hdr.size() + body.size());
        combined.append(hdr);
        if (!body.empty()) {
            combined.append(reinterpret_cast<const char*>(body.data()), body.size());
        }
        return sendAll(fd, reinterpret_cast<const uint8_t*>(combined.data()), combined.size());
    }
    if (!sendAll(fd, reinterpret_cast<const uint8_t*>(hdr.data()), hdr.size())) return false;
    return body.empty() || sendAll(fd, body.data(), body.size());
}

ComputeRpcResponseT makeErrReply(uint16_t status, const std::string& msg) {
    ComputeRpcResponseT r;
    r.ok = false;
    r.httpStatus = status;
    r.errorMsg = msg;
    return r;
}

ComputeRpcResponseT buildHealthResp(ComputeState& st) {
    ComputeRpcResponseT r;
    const JobStatusInfo js = st.jobs.status();
    r.ok = true;
    r.httpStatus = 200;
    r.wslAvailable = isWslAvailable();
    r.activePtys = st.activePtys.load();
    r.jobRunning = js.running;
    r.jobPid = js.pid;
    return r;
}


std::string toLowerAscii(std::string s) {
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
}

std::string extractExeBasename(const std::string& args, const std::string& fallbackComm) {
    size_t a = 0;
    while (a < args.size() && std::isspace(static_cast<unsigned char>(args[a]))) ++a;
    if (a >= args.size()) return fallbackComm;
    size_t b = a;
    while (b < args.size() && !std::isspace(static_cast<unsigned char>(args[b]))) ++b;
    std::string tok = args.substr(a, b - a);
    const size_t sl = tok.find_last_of("/\\");
    if (sl != std::string::npos && sl + 1 < tok.size()) tok = tok.substr(sl + 1);
    return tok.empty() ? fallbackComm : tok;
}

bool isIgnoredWrapperProc(const std::string& lowExe, const std::string& lowComm) {
    for (const char* ig : {
             "ps", "bash", "sh", "dash", "zsh", "grep", "awk", "gawk", "mawk",
             "tail", "cat", "sed", "sleep", "tee", "xargs", "ssh", "sshd",
             "less", "more", "head", "vim", "vi", "nano", "watch"
         }) {
        if (lowExe == ig || lowComm == ig) return true;
    }
    if (lowExe.rfind("python", 0) == 0 || lowComm.rfind("python", 0) == 0) return true;
    return false;
}

bool isOpenfoamProcessName(const std::string& comm, const std::string& exeName, const std::string& args) {
    (void)args;
    const std::string lc = toLowerAscii(comm);
    const std::string le = toLowerAscii(exeName);
    if (isIgnoredWrapperProc(le, lc)) return false;
    if (lc.find("foam") != std::string::npos || le.find("foam") != std::string::npos) return true;
    for (const char* k : {
             "cartesianmesh", "tetmesh", "pmesh", "snappyhexmesh", "blockmesh", "checkmesh",
             "renumbermesh", "decomposepar", "reconstructpar", "createpatch", "toposet",
             "surfacefeature", "mpirun", "orterun", "prterun", "improvemeshquality",
             "extrudemesh", "setfields", "potentialfoam"
         }) {
        if (lc.find(k) != std::string::npos || le.find(k) != std::string::npos) return true;
    }
    return false;
}

ComputeRpcResponseT handleListActiveProcesses(const ComputeRpcRequestT& req) {
    ComputeRpcResponseT r;
    r.ok = true;
    r.httpStatus = 200;
#ifdef _WIN32
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap != INVALID_HANDLE_VALUE) {
        PROCESSENTRY32W pe{};
        pe.dwSize = sizeof(pe);
        if (Process32FirstW(snap, &pe)) {
            do {
                int len = WideCharToMultiByte(CP_UTF8, 0, pe.szExeFile, -1, nullptr, 0, nullptr, nullptr);
                std::string exeName;
                if (len > 1) {
                    exeName.resize(static_cast<size_t>(len - 1));
                    WideCharToMultiByte(CP_UTF8, 0, pe.szExeFile, -1, exeName.data(), len, nullptr, nullptr);
                }
                const std::string low = toLowerAscii(exeName);
                const bool isHost =
                    low == "freefoamstudio.exe" || low == "freefoamengine.exe" ||
                    low == "freefoamcompute.exe" || low == "vmmem" || low == "vmmemwsl" ||
                    low == "vmmem.exe" || low == "vmmemwsl.exe";
                if (!isHost) continue;
                double ramMb = 0.0;
                HANDLE hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, FALSE, pe.th32ProcessID);
                if (!hp) hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pe.th32ProcessID);
                if (hp) {
                    PROCESS_MEMORY_COUNTERS_EX pmc{};
                    if (K32GetProcessMemoryInfo(hp, reinterpret_cast<PROCESS_MEMORY_COUNTERS*>(&pmc), sizeof(pmc))) {
                        ramMb = static_cast<double>(pmc.WorkingSetSize) / (1024.0 * 1024.0);
                    }
                    CloseHandle(hp);
                }
                auto item = std::make_unique<ActiveProcessFbT>();
                item->pid = static_cast<uint32_t>(pe.th32ProcessID);
                item->pgid = 0;
                item->source = (low.find("vmmem") != std::string::npos) ? "wsl2_vm" : "windows";
                item->name = exeName;
                item->command = exeName;
                item->ramMb = ramMb;
                item->ranks = 1;
                if (low.find("vmmem") != std::string::npos) {
                    r.totalWslRamMb += ramMb;
                } else {
                    r.totalHostRamMb += ramMb;
                }
                r.processes.push_back(std::move(item));
            } while (Process32NextW(snap, &pe));
        }
        CloseHandle(snap);
    }
#endif
    if (isWslAvailable() || !req.sshTarget.empty()) {
        const ProcessOutput po = runWslBash(
            "(ps -eo pid=,ppid=,pgid=,pcpu=,rss=,etime=,comm=,args= --no-headers 2>/dev/null || ps -eo pid=,ppid=,pgid=,pcpu=,rss=,etime=,comm=,args= 2>/dev/null); echo __FF_MEM__; awk '/^(MemTotal|MemAvailable):/{print $1,$2}' /proc/meminfo 2>/dev/null",
            req.distro,
            req.sshTarget,
            "",
            ""
        );
        struct RawWslProc {
            uint32_t pid = 0;
            uint32_t ppid = 0;
            uint32_t pgid = 0;
            double cpuPct = 0.0;
            double ramMb = 0.0;
            std::string elapsed;
            std::string comm;
            std::string args;
            std::string exeName;
            bool isLauncher = false;
            bool isFoam = false;
        };
        auto isMpiLauncher = [](const std::string& lowExe, const std::string& lowComm) -> bool {
            for (const char* k : {"mpirun", "orterun", "prterun", "mpiexec", "mpiexec.openmpi", "srun"}) {
                if (lowExe == k || lowComm == k || lowExe.rfind(k, 0) == 0) return true;
            }
            return false;
        };
        std::map<uint32_t, RawWslProc> allProcs;
        std::istringstream iss(po.stdoutText);
        std::string line;
        bool inMem = false;
        double memTotalKb = 0.0;
        double memAvailKb = 0.0;
        while (std::getline(iss, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            if (line == "__FF_MEM__") {
                inMem = true;
                continue;
            }
            if (inMem) {
                std::istringstream ms(line);
                std::string key;
                double kb = 0.0;
                if (ms >> key >> kb) {
                    if (key == "MemTotal:") memTotalKb = kb;
                    else if (key == "MemAvailable:") memAvailKb = kb;
                }
                continue;
            }
            std::istringstream ls(line);
            RawWslProc p;
            double rssKb = 0.0;
            if (!(ls >> p.pid >> p.ppid >> p.pgid >> p.cpuPct >> rssKb >> p.elapsed >> p.comm)) continue;
            p.ramMb = rssKb / 1024.0;
            std::getline(ls, p.args);
            size_t s = 0;
            while (s < p.args.size() && p.args[s] == ' ') ++s;
            p.args = p.args.substr(s);
            p.exeName = extractExeBasename(p.args, p.comm);
            const std::string le = toLowerAscii(p.exeName);
            const std::string lc = toLowerAscii(p.comm);
            p.isLauncher = isMpiLauncher(le, lc);
            p.isFoam = isOpenfoamProcessName(p.comm, p.exeName, p.args);
            allProcs[p.pid] = std::move(p);
        }
        auto findRootLauncher = [&](uint32_t startPid) -> uint32_t {
            uint32_t cur = startPid;
            uint32_t rootLauncher = 0;
            for (int depth = 0; depth < 16; ++depth) {
                auto it = allProcs.find(cur);
                if (it == allProcs.end()) break;
                if (it->second.isLauncher) rootLauncher = it->second.pid;
                if (it->second.ppid == 0 || it->second.ppid == cur) break;
                cur = it->second.ppid;
            }
            return rootLauncher;
        };
        struct RankRec {
            uint32_t pid = 0;
            double cpuPct = 0.0;
            double ramMb = 0.0;
        };
        struct WslGroup {
            uint32_t pid = 0;
            uint32_t pgid = 0;
            std::string name;
            std::string command;
            double cpuPct = 0.0;
            double ramMb = 0.0;
            std::string elapsed;
            uint32_t ranks = 0;
            bool isMpi = false;
            std::vector<RankRec> childRanks;
        };
        std::map<uint32_t, WslGroup> mpiGroups;
        std::map<std::pair<uint32_t, std::string>, WslGroup> serialGroups;
        for (const auto& kv : allProcs) {
            const auto& p = kv.second;
            if (!p.isFoam && !p.isLauncher) continue;
            const uint32_t rootL = findRootLauncher(p.pid);
            if (rootL != 0) {
                auto& g = mpiGroups[rootL];
                const auto lit = allProcs.find(rootL);
                if (g.pid == 0 && lit != allProcs.end()) {
                    g.pid = lit->second.pid;
                    g.pgid = lit->second.pgid;
                    g.name = lit->second.exeName;
                    g.command = lit->second.args.size() > 140 ? lit->second.args.substr(0, 140) : lit->second.args;
                    g.elapsed = lit->second.elapsed;
                    g.isMpi = true;
                }
                g.cpuPct += p.cpuPct;
                g.ramMb += p.ramMb;
                if (!p.isLauncher) {
                    g.name = p.exeName;
                    g.ranks += 1;
                    g.childRanks.push_back(RankRec{p.pid, p.cpuPct, p.ramMb});
                }
            } else if (p.isFoam) {
                const auto key = std::make_pair(p.pgid, p.exeName);
                auto& g = serialGroups[key];
                if (g.ranks == 0) {
                    g.pid = p.pid;
                    g.pgid = p.pgid;
                    g.name = p.exeName;
                    g.command = p.args.size() > 140 ? p.args.substr(0, 140) : p.args;
                    g.elapsed = p.elapsed;
                }
                g.cpuPct += p.cpuPct;
                g.ramMb += p.ramMb;
                g.ranks += 1;
            }
        }
        double wslProcRam = 0.0;
        auto emitGroup = [&](WslGroup& g) {
            auto item = std::make_unique<ActiveProcessFbT>();
            item->pid = g.pid;
            item->pgid = g.pgid;
            item->source = "wsl2";
            item->name = g.name;
            item->command = g.command;
            item->cpuPct = g.cpuPct;
            item->ramMb = g.ramMb;
            item->elapsed = g.elapsed;
            item->ranks = std::max<uint32_t>(1, g.ranks);
            std::sort(g.childRanks.begin(), g.childRanks.end(), [](const RankRec& a, const RankRec& b) { return a.pid < b.pid; });
            for (size_t ri = 0; ri < g.childRanks.size(); ++ri) {
                auto rf = std::make_unique<ActiveProcessRankFbT>();
                rf->pid = g.childRanks[ri].pid;
                rf->rankIdx = static_cast<uint32_t>(ri);
                rf->cpuPct = g.childRanks[ri].cpuPct;
                rf->ramMb = g.childRanks[ri].ramMb;
                item->childRanks.push_back(std::move(rf));
            }
            wslProcRam += g.ramMb;
            r.totalWslCpuPct += g.cpuPct;
            r.processes.push_back(std::move(item));
        };
        for (auto& kv : mpiGroups) emitGroup(kv.second);
        for (auto& kv : serialGroups) emitGroup(kv.second);
        const double wslMemUsedMb = (memTotalKb > memAvailKb && memTotalKb > 0.0)
            ? ((memTotalKb - memAvailKb) / 1024.0)
            : 0.0;
        if (wslMemUsedMb > 0.0) {
            if (r.totalWslRamMb <= 0.0 || wslMemUsedMb > r.totalWslRamMb) {
                r.totalWslRamMb = wslMemUsedMb;
            }
            for (auto& proc : r.processes) {
                if (proc->source == "wsl2_vm" && proc->ramMb <= 0.0) {
                    proc->ramMb = wslMemUsedMb;
                }
            }
        }
        if (r.totalWslRamMb <= 0.0) r.totalWslRamMb = wslProcRam;
    }
    return r;
}

ComputeRpcResponseT handleKillProcessGroup(ComputeState& st, const ComputeRpcRequestT& req) {
    ComputeRpcResponseT r;
    r.ok = true;
    r.httpStatus = 200;
    if (req.targetPgid > 0 && (isWslAvailable() || !req.sshTarget.empty())) {
        const std::string pg = std::to_string(req.targetPgid);
        const std::string cmd = req.forceKill
            ? ("pkill -KILL -P " + pg + " 2>/dev/null; kill -KILL -- -" + pg + " 2>/dev/null; kill -KILL " + pg + " 2>/dev/null; true")
            : ("pkill -TERM -P " + pg + " 2>/dev/null; kill -TERM -- -" + pg + " 2>/dev/null; kill -TERM " + pg + " 2>/dev/null; sleep 0.25; pkill -KILL -P " + pg + " 2>/dev/null; kill -KILL -- -" + pg + " 2>/dev/null; kill -KILL " + pg + " 2>/dev/null; true");
        runWslBash(cmd, req.distro, req.sshTarget, "", "");
        r.jobStopped = true;
    } else {
        bool stopped = false;
        st.jobs.stopJob(stopped);
        r.jobStopped = stopped;
    }
    return r;
}

ComputeRpcResponseT dispatchComputeRpc(ComputeState& st, const ComputeRpcRequestT& req) {
    switch (req.kind) {
        case ComputeRpcKind::Health:
            return buildHealthResp(st);
        case ComputeRpcKind::WslDistros: {
            ComputeRpcResponseT r;
            r.ok = true;
            r.httpStatus = 200;
            r.distros = listWslDistros();
            return r;
        }
        case ComputeRpcKind::WslSolvers: {
            ComputeRpcResponseT r;
            r.ok = true;
            r.httpStatus = 200;
            r.capabilities = std::make_unique<OpenFoamCapabilitiesFbT>();
            discoverOpenfoamEnv(
                req.distro,
                req.sshTarget,
                req.bashrc,
                true,
                r.solvers,
                r.installs,
                *r.capabilities
            );
            return r;
        }
        case ComputeRpcKind::JobRun: {
            JobRunParams jp;
            jp.command = req.command;
            jp.caseDir = req.caseDir;
            jp.distro = req.distro;
            jp.bashrc = req.bashrc;
            jp.sshTarget = req.sshTarget;
            jp.hasUseWsl = req.hasUseWsl;
            jp.useWsl = req.useWsl;
            uint32_t pid = 0;
            std::string err;
            if (!st.jobs.startJob(jp, pid, err)) return makeErrReply(409, err);
            ComputeRpcResponseT r;
            r.ok = true;
            r.httpStatus = 200;
            r.jobRunning = true;
            r.jobPid = pid;
            return r;
        }
        case ComputeRpcKind::JobStop: {
            bool stopped = false;
            st.jobs.stopJob(stopped);
            ComputeRpcResponseT r;
            r.ok = true;
            r.httpStatus = 200;
            r.jobStopped = stopped;
            return r;
        }
        case ComputeRpcKind::CaseCreate: {
            if (!req.createSpec) return makeErrReply(400, "Missing createSpec");
            ComputeRpcResponseT r;
            std::string err;
            if (!executeCaseCreate(*req.createSpec, req.distro, req.sshTarget, req.bashrc, r.caseDir, r.filesWritten, err)) {
                return makeErrReply(400, err);
            }
            r.ok = true;
            r.httpStatus = 200;
            return r;
        }
        case ComputeRpcKind::CaseList: {
            ComputeRpcResponseT r;
            const std::filesystem::path root = req.root.empty() ? defaultWorkspaceRoot() : std::filesystem::path(req.root);
            r.root = root.string();
            executeListCases(root, r.cases);
            r.ok = true;
            r.httpStatus = 200;
            return r;
        }
        case ComputeRpcKind::CaseTutorials: {
            ComputeRpcResponseT r;
            const ProcessOutput po = runWslBash(
                "if [ -d \"$FOAM_TUTORIALS\" ]; then find \"$FOAM_TUTORIALS\" -maxdepth 3 -name controlDict 2>/dev/null | sed \"s|^$FOAM_TUTORIALS/||;s|/system/controlDict$||\" | sort; fi",
                req.distro, req.sshTarget, "", req.bashrc
            );
            std::istringstream iss(po.stdoutText);
            std::string line;
            while (std::getline(iss, line)) {
                while (!line.empty() && (line.back() == '\r' || line.back() == ' ')) line.pop_back();
                if (!line.empty()) r.tutorials.push_back(line);
            }
            r.ok = true;
            r.httpStatus = 200;
            return r;
        }
        case ComputeRpcKind::CaseTree: {
            ComputeRpcResponseT r;
            std::string err;
            if (!executeListCaseTree(req.caseDir, r.treeEntries, err)) return makeErrReply(400, err);
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            return r;
        }
        case ComputeRpcKind::CaseReadFile: {
            ComputeRpcResponseT r;
            std::string err;
            if (!executeReadCaseFile(req.caseDir, req.relPath, r.content, err)) return makeErrReply(404, err);
            r.ok = true;
            r.httpStatus = 200;
            r.relPath = req.relPath;
            return r;
        }
        case ComputeRpcKind::CaseWriteFile: {
            ComputeRpcResponseT r;
            std::string err;
            if (!executeWriteCaseFile(req.caseDir, req.relPath, req.content, r.bytesWritten, err)) return makeErrReply(400, err);
            r.ok = true;
            r.httpStatus = 200;
            r.relPath = req.relPath;
            r.lfOnly = true;
            return r;
        }
        case ComputeRpcKind::CaseSnapshot: {
            ComputeRpcResponseT r;
            r.snapshot = std::make_unique<CaseSnapshotFbT>();
            std::string err;
            if (!buildCaseSnapshot(req.caseDir, req.distro, req.sshTarget, req.bashrc, *r.snapshot, err)) {
                return makeErrReply(400, err);
            }
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            return r;
        }
        case ComputeRpcKind::CasePatch: {
            ComputeRpcResponseT r;
            std::string err;
            if (!applyCaseDictPatches(req.caseDir, req.distro, req.sshTarget, req.bashrc, req.edits, r.filesWritten, r.validatedRaw, err)) {
                return makeErrReply(400, err);
            }
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            r.lfOnly = true;
            return r;
        }
        case ComputeRpcKind::CaseMesher: {
            if (!req.mesherSpec) return makeErrReply(400, "Missing mesherSpec");
            ComputeRpcResponseT r;
            std::string err;
            if (!executeCaseMesher(req.caseDir, *req.mesherSpec, r.filesWritten, err)) {
                return makeErrReply(400, err);
            }
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            return r;
        }
        case ComputeRpcKind::CaseValidate: {
            ComputeRpcResponseT r;
            std::string err;
            if (!executeCaseValidate(req.caseDir, r.issues, err)) return makeErrReply(400, err);
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            return r;
        }
        case ComputeRpcKind::ListActiveProcesses:
            return handleListActiveProcesses(req);
        case ComputeRpcKind::KillProcessGroup:
            return handleKillProcessGroup(st, req);
        case ComputeRpcKind::WatchCaseResiduals: {
            st.jobs.watchCaseResiduals(req.caseDir, req.command, req.anchorToEnd);
            ComputeRpcResponseT r;
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            return r;
        }
        case ComputeRpcKind::CaseMonitors: {
            ComputeRpcResponseT r;
            std::string err;
            if (!executeCaseMonitors(req.caseDir, r.monitors, err)) {
                return makeErrReply(400, err);
            }
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            return r;
        }
        case ComputeRpcKind::CaseFileOp: {
            ComputeRpcResponseT r;
            std::string err;
            if (!executeCaseFileOp(req.caseDir, req.fileOpKind, req.relPath, req.destRelPath, err)) {
                return makeErrReply(400, err);
            }
            r.ok = true;
            r.httpStatus = 200;
            r.caseDir = req.caseDir;
            r.relPath = req.relPath;
            return r;
        }
    }
    return makeErrReply(400, "Unknown ComputeRpcKind");
}

bool completeWsHandshake(SocketFd fd, const std::string& wsKey) {
    uint8_t digest[20];
    if (!sha1Digest(wsKey + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11", digest)) return false;
    const std::string accept = base64Encode(digest, 20);
    const std::string resp =
        "HTTP/1.1 101 Switching Protocols\r\n"
        "Upgrade: websocket\r\n"
        "Connection: Upgrade\r\n"
        "Sec-WebSocket-Accept: " + accept + "\r\n\r\n";
    return sendAll(fd, reinterpret_cast<const uint8_t*>(resp.data()), resp.size());
}

void handleWsPty(SocketFd fd, ComputeState& st, const std::map<std::string, std::string>& query, const std::string& wsKey) {
    if (!completeWsHandshake(fd, wsKey)) return;
    st.activePtys.fetch_add(1);
    std::mutex sendMu;

    PtySpawnConfig cfg;
    if (auto it = query.find("distro"); it != query.end()) cfg.distro = it->second;
    if (auto it = query.find("cwd"); it != query.end()) cfg.cwd = it->second;
    if (auto it = query.find("sshTarget"); it != query.end()) cfg.sshTarget = it->second;
    if (auto it = query.find("bashrc"); it != query.end()) cfg.bashrc = it->second;
    if (auto it = query.find("cols"); it != query.end()) cfg.cols = static_cast<uint16_t>(std::atoi(it->second.c_str()));
    if (auto it = query.find("rows"); it != query.end()) cfg.rows = static_cast<uint16_t>(std::atoi(it->second.c_str()));

    LiveConPtySession pty;
    std::string err;
    const bool started = pty.start(
        cfg,
        [&](const std::vector<uint8_t>& chunk) {
            st.jobs.feedPtyOutputBytes(chunk.data(), chunk.size());
            PtyServerWireFbT f;
            f.kind = PtyServerKind::Data;
            f.bytes = chunk;
            const auto encoded = ff::encodePtyServerFrame(f);
            wsSendFrame(fd, sendMu, 2, encoded.data(), encoded.size());
        },
        [&](const std::string& msg) {
            PtyServerWireFbT f;
            f.kind = PtyServerKind::Exit;
            f.message = msg;
            const auto encoded = ff::encodePtyServerFrame(f);
            wsSendFrame(fd, sendMu, 2, encoded.data(), encoded.size());
        },
        err
    );
    if (!started) {
        PtyServerWireFbT f;
        f.kind = PtyServerKind::Exit;
        f.message = err;
        const auto encoded = ff::encodePtyServerFrame(f);
        wsSendFrame(fd, sendMu, 2, encoded.data(), encoded.size());
        st.activePtys.fetch_sub(1);
        return;
    }
    {
        PtyServerWireFbT ready;
        ready.kind = PtyServerKind::Ready;
        ready.distro = pty.shellLabel();
        const auto encoded = ff::encodePtyServerFrame(ready);
        wsSendFrame(fd, sendMu, 2, encoded.data(), encoded.size());
    }

    uint8_t opcode = 0;
    std::vector<uint8_t> payload;
    while (wsReadFrame(fd, opcode, payload)) {
        if (opcode == 8) break;
        if (opcode == 9) {
            wsSendFrame(fd, sendMu, 10, payload.data(), payload.size());
            continue;
        }
        if (opcode == 2) {
            PtyClientWireFbT msg;
            std::string derr;
            if (ff::decodePtyClientFrame(payload.data(), payload.size(), msg, derr)) {
                if (msg.kind == PtyClientKind::Input) {
                    pty.writeBytes(reinterpret_cast<const uint8_t*>(msg.data.data()), msg.data.size());
                } else if (msg.kind == PtyClientKind::Line) {
                    std::string line = msg.command + "\r";
                    pty.writeBytes(reinterpret_cast<const uint8_t*>(line.data()), line.size());
                } else if (msg.kind == PtyClientKind::Resize) {
                    pty.resize(msg.cols, msg.rows);
                } else if (msg.kind == PtyClientKind::CtrlC) {
                    const uint8_t ctrlC = 0x03;
                    pty.writeBytes(&ctrlC, 1);
                }
            }
        }
    }
    pty.terminate();
    st.activePtys.fetch_sub(1);
}

void handleWsTelemetry(SocketFd fd, ComputeState& st, const std::string& wsKey) {
    if (!completeWsHandshake(fd, wsKey)) return;
    std::mutex sendMu;
    std::atomic<bool> alive{true};
    const uint64_t subId = st.jobs.subscribe([&](const TelemetryWireFbT& ev) -> bool {
        if (!alive.load()) return false;
        const auto bytes = ff::encodeTelemetryFrame(ev);
        if (!wsSendFrame(fd, sendMu, 2, bytes.data(), bytes.size())) {
            alive.store(false);
            return false;
        }
        return true;
    });
    uint8_t opcode = 0;
    std::vector<uint8_t> payload;
    while (alive.load() && wsReadFrame(fd, opcode, payload)) {
        if (opcode == 8) break;
        if (opcode == 9) wsSendFrame(fd, sendMu, 10, payload.data(), payload.size());
    }
    alive.store(false);
    st.jobs.unsubscribe(subId);
}

void handleClientSocket(SocketFd fd, std::shared_ptr<ComputeState> st) {
    std::string raw;
    raw.reserve(4096);
    char buf[4096];

    while (true) {
        size_t headerEnd = std::string::npos;
        while (headerEnd == std::string::npos && raw.size() < 65536) {
            headerEnd = raw.find("\r\n\r\n");
            if (headerEnd != std::string::npos) break;
            const int n = recv(fd, buf, sizeof(buf), 0);
            if (n <= 0) { closeSock(fd); return; }
            raw.append(buf, static_cast<size_t>(n));
        }
        if (headerEnd == std::string::npos) { closeSock(fd); return; }

        std::istringstream hss(raw.substr(0, headerEnd));
        std::string method, target, version;
        hss >> method >> target >> version;

        std::map<std::string, std::string> headers;
        std::string line;
        std::getline(hss, line);
        while (std::getline(hss, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            const size_t col = line.find(':');
            if (col == std::string::npos) continue;
            std::string k = line.substr(0, col);
            for (char& c : k) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
            std::string v = line.substr(col + 1);
            size_t a = 0;
            while (a < v.size() && v[a] == ' ') ++a;
            headers[k] = v.substr(a);
        }

        bool keepAlive = (toLowerAscii(version) != "http/1.0");
        if (auto cit = headers.find("connection"); cit != headers.end()) {
            const std::string cv = toLowerAscii(cit->second);
            if (cv.find("close") != std::string::npos) keepAlive = false;
            else if (cv.find("keep-alive") != std::string::npos) keepAlive = true;
        }

        std::string path = target;
        std::string qs;
        const size_t qpos = target.find('?');
        if (qpos != std::string::npos) {
            path = target.substr(0, qpos);
            qs = target.substr(qpos + 1);
        }
        const auto query = parseQueryString(qs);

        if (headers.count("sec-websocket-key")) {
            const std::string wsKey = headers["sec-websocket-key"];
            if (path == "/ws/pty") {
                handleWsPty(fd, *st, query, wsKey);
            } else if (path == "/ws/telemetry") {
                handleWsTelemetry(fd, *st, wsKey);
            }
            closeSock(fd);
            return;
        }

        size_t contentLen = 0;
        if (auto it = headers.find("content-length"); it != headers.end()) {
            contentLen = static_cast<size_t>(std::strtoull(it->second.c_str(), nullptr, 10));
        }
        const size_t bodyStart = headerEnd + 4;
        while (raw.size() < bodyStart + contentLen) {
            const size_t need = std::min<size_t>((bodyStart + contentLen) - raw.size(), sizeof(buf));
            const int n = recv(fd, buf, static_cast<int>(need), 0);
            if (n <= 0) { closeSock(fd); return; }
            raw.append(buf, static_cast<size_t>(n));
        }
        std::vector<uint8_t> body(
            raw.begin() + static_cast<std::ptrdiff_t>(bodyStart),
            raw.begin() + static_cast<std::ptrdiff_t>(bodyStart + contentLen)
        );
        raw.erase(0, bodyStart + contentLen);

        bool sentOk = false;
        if (method == "GET" && path == "/api/health") {
            const auto resp = buildHealthResp(*st);
            sentOk = sendHttpBin(fd, resp.httpStatus, ff::encodeComputeRpcResponse(resp), keepAlive);
        } else if (method == "POST" && path == "/api/compute/rpc") {
            ComputeRpcRequestT req;
            std::string err;
            if (!ff::decodeComputeRpcRequest(body.data(), body.size(), req, err)) {
                const auto resp = makeErrReply(400, err);
                sentOk = sendHttpBin(fd, resp.httpStatus, ff::encodeComputeRpcResponse(resp), keepAlive);
            } else {
                const auto resp = dispatchComputeRpc(*st, req);
                sentOk = sendHttpBin(fd, resp.httpStatus, ff::encodeComputeRpcResponse(resp), keepAlive);
            }
        } else if (method == "POST" && path == "/api/case/uploadArchive") {
            std::filesystem::path dest = defaultWorkspaceRoot();
            if (auto it = query.find("caseDir"); it != query.end() && !it->second.empty()) {
                dest = std::filesystem::path(it->second);
            } else if (auto it2 = query.find("caseName"); it2 != query.end() && !it2->second.empty()) {
                dest = defaultWorkspaceRoot() / it2->second;
            }
            uint64_t unpacked = 0;
            std::string err;
            if (!unpackFfcaArchive(body, dest, unpacked, err)) {
                const auto resp = makeErrReply(400, err);
                sentOk = sendHttpBin(fd, resp.httpStatus, ff::encodeComputeRpcResponse(resp), keepAlive);
            } else {
                ComputeRpcResponseT resp;
                resp.ok = true;
                resp.httpStatus = 200;
                resp.caseDir = dest.string();
                resp.filesUnpacked = unpacked;
                sentOk = sendHttpBin(fd, 200, ff::encodeComputeRpcResponse(resp), keepAlive);
            }
        } else if (method == "GET" && path == "/api/case/exportArchive") {
            const std::string cdir = query.count("caseDir") ? query.at("caseDir") : "";
            auto flagOn = [&](const char* k, bool def) {
                auto it = query.find(k);
                return (it == query.end()) ? def : (it->second == "true" || it->second == "1");
            };
            std::vector<uint8_t> archive;
            std::string err;
            if (!packFfcaArchive(
                    std::filesystem::path(cdir),
                    flagOn("includeSetup", true),
                    flagOn("includeMesh", true),
                    flagOn("includeProcessors", false),
                    flagOn("includeTimeDirs", false),
                    archive,
                    err)) {
                const auto resp = makeErrReply(400, err);
                sentOk = sendHttpBin(fd, resp.httpStatus, ff::encodeComputeRpcResponse(resp), keepAlive);
            } else {
                sentOk = sendHttpBin(fd, 200, archive, keepAlive);
            }
        } else {
            const auto resp = makeErrReply(404, "Not Found");
            sentOk = sendHttpBin(fd, 404, ff::encodeComputeRpcResponse(resp), keepAlive);
        }
        if (!sentOk || !keepAlive) break;
    }
    closeSock(fd);
}

}

extern "C" FF_COMPUTE_API int freeFOAMComputeStart(const char* host, uint16_t port) {
#ifdef _WIN32
    WSADATA wsa{};
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) return -1;
#endif
    const std::string bindHost = (host && *host) ? std::string(host) : std::string("127.0.0.1");
    SocketFd srv = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (srv == kInvalidSock) return -2;

    int opt = 1;
    setsockopt(srv, SOL_SOCKET, SO_REUSEADDR, reinterpret_cast<const char*>(&opt), sizeof(opt));

    sockaddr_in addr{};
    addr.sin_family = AF_INET;
    addr.sin_port = htons(port);
    if (inet_pton(AF_INET, bindHost.c_str(), &addr.sin_addr) != 1) {
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    }
    if (bind(srv, reinterpret_cast<sockaddr*>(&addr), sizeof(addr)) != 0 || listen(srv, 64) != 0) {
        closeSock(srv);
        return -3;
    }

    auto state = std::make_shared<ComputeState>();
    std::thread([srv, state]() {
        while (true) {
            SocketFd client = accept(srv, nullptr, nullptr);
            if (client == kInvalidSock) continue;
            int nodelay = 1;
            setsockopt(client, IPPROTO_TCP, TCP_NODELAY, reinterpret_cast<const char*>(&nodelay), sizeof(nodelay));
            std::thread(handleClientSocket, client, state).detach();
        }
    }).detach();
    return 0;
}
