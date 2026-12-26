#include "jobRunner.hpp"
#include "residualWatcher.hpp"
#include "wslConpty.hpp"

#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstdlib>
#include <map>
#include <mutex>
#include <thread>
#include <vector>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace ff::compute {

namespace {

#ifdef _WIN32
std::wstring utf8ToWideJob(const std::string& s) {
    if (s.empty()) return {};
    const int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
    if (n <= 0) return {};
    std::wstring out(static_cast<size_t>(n), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), out.data(), n);
    return out;
}

struct JobHandleCloser {
    void operator()(HANDLE h) const {
        if (h && h != INVALID_HANDLE_VALUE) CloseHandle(h);
    }
};
using UniqueJobHandle = std::unique_ptr<void, JobHandleCloser>;
#endif

int64_t steadyNowMs() {
    return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

}

struct JobRunner::Impl {
    mutable std::mutex stateMu;
    bool running = false;
    bool cancelled = false;
    uint32_t pid = 0;
    std::string command;
    std::string distro;
    std::string sshTarget;
    std::string pgidFile;
    std::atomic<uint64_t> jobSeq{1};
#ifdef _WIN32
    HANDLE activeProc = nullptr;
#endif
    std::mutex subMu;
    uint64_t nextSubId = 1;
    std::map<uint64_t, SubscriberFn> subs;
    std::mutex ptyMu;
    std::string ptyLineBuf;
    ResidualParser ptyParser;
    CheckMeshParser ptyCheckMesh;
    std::atomic<int64_t> lastLiveSampleMs{0};
    std::mutex watchMu;
    std::condition_variable watchCv;
    bool watchStop = false;
    ResidualFileWatcher watcher;
    std::thread watchThread;

    void startWatcherThread() {
        watchThread = std::thread([this]() {
            while (true) {
                std::vector<TelemetryWireFbT> batch;
                {
                    std::unique_lock<std::mutex> lk(watchMu);
                    watchCv.wait_for(lk, std::chrono::milliseconds(1000), [this]() { return watchStop; });
                    if (watchStop) break;
                    bool jobActive = false;
                    {
                        std::lock_guard<std::mutex> slk(stateMu);
                        jobActive = running;
                    }
                    const int64_t nowMs = steadyNowMs();
                    const bool liveRecent = (nowMs - lastLiveSampleMs.load(std::memory_order_relaxed)) < 3000;
                    if (jobActive || liveRecent) {
                        watcher.syncToDiskHeadWithoutEmit();
                    } else {
                        batch = watcher.pollSamples();
                    }
                }
                for (const auto& ev : batch) {
                    broadcast(ev);
                }
            }
        });
    }

    void broadcast(const TelemetryWireFbT& ev) {
        std::lock_guard<std::mutex> lk(subMu);
        for (auto it = subs.begin(); it != subs.end();) {
            if (!it->second || !it->second(ev)) {
                it = subs.erase(it);
            } else {
                ++it;
            }
        }
    }
};

JobRunner::JobRunner() : impl_(std::make_unique<Impl>()) {
    impl_->startWatcherThread();
}

JobRunner::~JobRunner() {
    {
        std::lock_guard<std::mutex> lk(impl_->watchMu);
        impl_->watchStop = true;
    }
    impl_->watchCv.notify_all();
    if (impl_->watchThread.joinable()) {
        impl_->watchThread.join();
    }
    bool dummy = false;
    stopJob(dummy);
}

uint64_t JobRunner::subscribe(SubscriberFn fn) {
    std::lock_guard<std::mutex> lk(impl_->subMu);
    const uint64_t id = impl_->nextSubId++;
    impl_->subs[id] = std::move(fn);
    return id;
}

void JobRunner::unsubscribe(uint64_t id) {
    std::lock_guard<std::mutex> lk(impl_->subMu);
    impl_->subs.erase(id);
}

JobStatusInfo JobRunner::status() const {
    std::lock_guard<std::mutex> lk(impl_->stateMu);
    JobStatusInfo s;
    s.running = impl_->running;
    s.pid = impl_->pid;
    s.command = impl_->command;
    return s;
}

bool JobRunner::startJob(const JobRunParams& params, uint32_t& outPid, std::string& err) {
    if (params.command.empty()) {
        err = "command must not be empty";
        return false;
    }
    {
        std::lock_guard<std::mutex> lk(impl_->stateMu);
        if (impl_->running) {
            err = "a compute job is already running";
            return false;
        }
    }

#ifdef _WIN32
    const bool useWsl = params.hasUseWsl ? params.useWsl : isWslAvailable();
    std::wstring cmdLine;
    std::string pgidFile;
    if (!params.sshTarget.empty() || (useWsl && isWslAvailable())) {
        const uint64_t seq = impl_->jobSeq.fetch_add(1);
        pgidFile = "/tmp/ff_job_" + std::to_string(GetCurrentProcessId()) + "_" + std::to_string(seq) + ".pgid";
        std::string innerScript;
        innerScript += "echo $$ > " + shSingleQuote(pgidFile) + "; ";
        innerScript += "trap 'rm -f " + pgidFile + "' EXIT; ";
        if (!params.caseDir.empty()) innerScript += "cd " + shSingleQuote(winToWslPath(params.caseDir)) + " && ";
        innerScript += buildSourceGuardPrefix(params.bashrc) + params.command;
        const std::string b64 = base64Encode(reinterpret_cast<const uint8_t*>(innerScript.data()), innerScript.size());
        const std::string runner = "echo " + b64 + " | base64 -d | setsid bash";
        if (!params.sshTarget.empty()) {
            std::string wsl = "wsl.exe";
            if (!params.distro.empty()) wsl += " -d " + params.distro;
            wsl += " bash -c " + shSingleQuote(runner);
            cmdLine = utf8ToWideJob("ssh -o BatchMode=yes -o ServerAliveInterval=15 " + params.sshTarget + " \"" + wsl + "\"");
        } else {
            cmdLine = L"wsl.exe";
            if (!params.distro.empty()) cmdLine += L" -d " + utf8ToWideJob(params.distro);
            cmdLine += L" -- bash -c \"" + utf8ToWideJob(runner) + L"\"";
        }
    } else {
        cmdLine = L"powershell.exe -NoLogo -NoProfile -Command " + utf8ToWideJob(params.command);
    }

    SECURITY_ATTRIBUTES sa{};
    sa.nLength = sizeof(sa);
    sa.bInheritHandle = TRUE;
    HANDLE outReadRaw = nullptr;
    HANDLE outWriteRaw = nullptr;
    if (!CreatePipe(&outReadRaw, &outWriteRaw, &sa, 0)) {
        err = "CreatePipe failed";
        return false;
    }
    UniqueJobHandle outRead(outReadRaw);
    UniqueJobHandle outWrite(outWriteRaw);
    SetHandleInformation(outRead.get(), HANDLE_FLAG_INHERIT, 0);

    STARTUPINFOW si{};
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = INVALID_HANDLE_VALUE;
    si.hStdOutput = outWrite.get();
    si.hStdError = outWrite.get();

    PROCESS_INFORMATION pi{};
    std::wstring cmdMut = cmdLine;
    const BOOL ok = CreateProcessW(
        nullptr,
        cmdMut.data(),
        nullptr,
        nullptr,
        TRUE,
        CREATE_NO_WINDOW,
        nullptr,
        nullptr,
        &si,
        &pi
    );
    outWrite.reset();
    if (!ok) {
        err = "CreateProcessW failed for job";
        return false;
    }
    CloseHandle(pi.hThread);
    outPid = static_cast<uint32_t>(pi.dwProcessId);

    {
        std::lock_guard<std::mutex> lk(impl_->stateMu);
        impl_->running = true;
        impl_->cancelled = false;
        impl_->pid = outPid;
        impl_->command = params.command;
        impl_->distro = params.distro;
        impl_->sshTarget = params.sshTarget;
        impl_->pgidFile = pgidFile;
        impl_->activeProc = pi.hProcess;
    }

    TelemetryWireFbT started;
    started.kind = TelemetryKind::Started;
    started.command = params.command;
    started.pid = outPid;
    impl_->broadcast(started);

    Impl* rawImpl = impl_.get();
    HANDLE rawProc = pi.hProcess;
    HANDLE rawRead = outRead.release();
    std::thread([rawImpl, rawProc, rawRead]() {
        UniqueJobHandle procGuard(rawProc);
        UniqueJobHandle readGuard(rawRead);
        ResidualParser parser;
        CheckMeshParser checkParser;
        std::string pending;
        char buf[4096];
        DWORD got = 0;
        while (ReadFile(readGuard.get(), buf, sizeof(buf), &got, nullptr) && got > 0) {
            pending.append(buf, got);
            size_t nl = 0;
            while ((nl = pending.find('\n')) != std::string::npos) {
                std::string line = pending.substr(0, nl);
                if (!line.empty() && line.back() == '\r') line.pop_back();
                pending.erase(0, nl + 1);
                TelemetryWireFbT logEv;
                logEv.kind = TelemetryKind::Log;
                logEv.line = line;
                rawImpl->broadcast(logEv);
                TelemetryWireFbT sampleEv;
                if (parser.feedLine(line, sampleEv)) {
                    rawImpl->lastLiveSampleMs.store(steadyNowMs(), std::memory_order_relaxed);
                    rawImpl->broadcast(sampleEv);
                }
                TelemetryWireFbT cmEv;
                if (checkParser.feedLine(line, cmEv)) {
                    rawImpl->broadcast(cmEv);
                }
            }
        }
        if (!pending.empty()) {
            TelemetryWireFbT logEv;
            logEv.kind = TelemetryKind::Log;
            logEv.line = pending;
            rawImpl->broadcast(logEv);
            TelemetryWireFbT sampleEv;
            if (parser.feedLine(pending, sampleEv)) {
                rawImpl->broadcast(sampleEv);
            }
        }
        TelemetryWireFbT tailSample;
        if (parser.flush(tailSample)) {
            rawImpl->broadcast(tailSample);
        }
        WaitForSingleObject(procGuard.get(), INFINITE);
        DWORD exitCode = 0;
        GetExitCodeProcess(procGuard.get(), &exitCode);
        bool wasCancelled = false;
        {
            std::lock_guard<std::mutex> lk(rawImpl->stateMu);
            wasCancelled = rawImpl->cancelled;
            rawImpl->running = false;
            rawImpl->pid = 0;
            rawImpl->pgidFile.clear();
            rawImpl->activeProc = nullptr;
        }
        TelemetryWireFbT fin;
        fin.kind = TelemetryKind::Finished;
        fin.exitCode = static_cast<int32_t>(exitCode);
        fin.cancelled = wasCancelled;
        rawImpl->broadcast(fin);
    }).detach();
    return true;
#else
    (void)outPid;
    err = "JobRunner requires Windows";
    return false;
#endif
}

bool JobRunner::stopJob(bool& outStopped) {
    outStopped = false;
#ifdef _WIN32
    HANDLE procToKill = nullptr;
    std::string pgFile;
    std::string distro;
    std::string sshTarget;
    {
        std::lock_guard<std::mutex> lk(impl_->stateMu);
        if (impl_->running && impl_->activeProc) {
            impl_->cancelled = true;
            procToKill = impl_->activeProc;
            pgFile = impl_->pgidFile;
            distro = impl_->distro;
            sshTarget = impl_->sshTarget;
            outStopped = true;
        }
    }
    if (!pgFile.empty()) {
        const std::string killCmd =
            "if [ -f " + shSingleQuote(pgFile) + " ]; then pg=$(cat " + shSingleQuote(pgFile) +
            "); kill -TERM -$pg 2>/dev/null; sleep 0.2; kill -KILL -$pg 2>/dev/null; rm -f " +
            shSingleQuote(pgFile) + "; fi";
        runWslBash(killCmd, distro, sshTarget, "", "");
    }
    if (procToKill) {
        TerminateProcess(procToKill, 1);
    }
#endif
    return true;
}

void JobRunner::feedPtyOutputBytes(const uint8_t* data, size_t len) {
    if (!data || len == 0) return;
    auto stripAnsi = [](const std::string& in) -> std::string {
        std::string out;
        out.reserve(in.size());
        size_t i = 0;
        while (i < in.size()) {
            const unsigned char c = static_cast<unsigned char>(in[i]);
            if (c == 0x1B && i + 1 < in.size()) {
                const char next = in[i + 1];
                if (next == '[') {
                    i += 2;
                    while (i < in.size() && (static_cast<unsigned char>(in[i]) < 0x40 || static_cast<unsigned char>(in[i]) > 0x7E)) ++i;
                    if (i < in.size()) ++i;
                    continue;
                }
                if (next == ']') {
                    i += 2;
                    while (i < in.size() && in[i] != 0x07) {
                        if (in[i] == 0x1B && i + 1 < in.size() && in[i + 1] == '\\') { i += 2; break; }
                        ++i;
                    }
                    if (i < in.size() && in[i] == 0x07) ++i;
                    continue;
                }
                i += 2;
                continue;
            }
            if (c >= 0x20 || c == '\t') out.push_back(in[i]);
            ++i;
        }
        return out;
    };
    std::vector<TelemetryWireFbT> samples;
    {
        std::lock_guard<std::mutex> lk(impl_->ptyMu);
        impl_->ptyLineBuf.append(reinterpret_cast<const char*>(data), len);
        size_t nl = 0;
        while ((nl = impl_->ptyLineBuf.find('\n')) != std::string::npos) {
            std::string line = impl_->ptyLineBuf.substr(0, nl);
            impl_->ptyLineBuf.erase(0, nl + 1);
            if (!line.empty() && line.back() == '\r') line.pop_back();
            const std::string clean = stripAnsi(line);
            TelemetryWireFbT sample;
            if (impl_->ptyParser.feedLine(clean, sample)) {
                samples.push_back(std::move(sample));
            }
            TelemetryWireFbT cmEv;
            if (impl_->ptyCheckMesh.feedLine(clean, cmEv)) {
                samples.push_back(std::move(cmEv));
            }
        }
        if (impl_->ptyLineBuf.size() > 65536) {
            impl_->ptyLineBuf.erase(0, impl_->ptyLineBuf.size() - 4096);
        }
    }
    if (!samples.empty()) {
        impl_->lastLiveSampleMs.store(steadyNowMs(), std::memory_order_relaxed);
    }
    for (const auto& s : samples) {
        impl_->broadcast(s);
    }
}

void JobRunner::watchCaseResiduals(const std::string& caseDir, const std::string& solverId, bool anchorToEnd) {
    std::vector<TelemetryWireFbT> initialBatch;
    {
        std::lock_guard<std::mutex> lk(impl_->watchMu);
        impl_->watcher.configure(caseDir, solverId, anchorToEnd);
        if (!anchorToEnd && !caseDir.empty()) {
            bool jobActive = false;
            {
                std::lock_guard<std::mutex> slk(impl_->stateMu);
                jobActive = impl_->running;
            }
            const bool liveRecent = (steadyNowMs() - impl_->lastLiveSampleMs.load(std::memory_order_relaxed)) < 3000;
            if (!jobActive && !liveRecent) {
                initialBatch = impl_->watcher.pollSamples();
            }
        }
    }
    for (const auto& ev : initialBatch) {
        impl_->broadcast(ev);
    }
    impl_->watchCv.notify_all();
}

}
