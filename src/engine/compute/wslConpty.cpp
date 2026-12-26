#include "wslConpty.hpp"

#include <algorithm>
#include <cctype>
#include <cstring>
#include <filesystem>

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

namespace fs = std::filesystem;

namespace {

#ifdef _WIN32
std::wstring utf8ToWide(const std::string& s) {
    if (s.empty()) return {};
    const int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
    if (n <= 0) return {};
    std::wstring out(static_cast<size_t>(n), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), out.data(), n);
    return out;
}

std::string wideToUtf8(const std::wstring& s) {
    if (s.empty()) return {};
    const int n = WideCharToMultiByte(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0, nullptr, nullptr);
    if (n <= 0) return {};
    std::string out(static_cast<size_t>(n), '\0');
    WideCharToMultiByte(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), out.data(), n, nullptr, nullptr);
    return out;
}

struct HandleCloser {
    void operator()(HANDLE h) const {
        if (h && h != INVALID_HANDLE_VALUE) CloseHandle(h);
    }
};
using UniqueHandle = std::unique_ptr<void, HandleCloser>;

std::string decodeWslOutputText(const std::string& raw) {
    if (raw.size() >= 2 && raw[1] == '\0') {
        std::wstring ws;
        ws.reserve(raw.size() / 2);
        for (size_t i = 0; i + 1 < raw.size(); i += 2) {
            const wchar_t ch = static_cast<wchar_t>(
                static_cast<unsigned char>(raw[i]) | (static_cast<unsigned char>(raw[i + 1]) << 8)
            );
            if (ch != 0) ws.push_back(ch);
        }
        return wideToUtf8(ws);
    }
    std::string out;
    out.reserve(raw.size());
    for (char c : raw) {
        if (c != '\0') out.push_back(c);
    }
    return out;
}
#endif

}

std::string base64Encode(const uint8_t* data, size_t len) {
    static constexpr char kTab[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    std::string out;
    out.reserve(((len + 2) / 3) * 4);
    for (size_t i = 0; i < len; i += 3) {
        const uint32_t a = data[i];
        const uint32_t b = (i + 1 < len) ? data[i + 1] : 0;
        const uint32_t c = (i + 2 < len) ? data[i + 2] : 0;
        const uint32_t triple = (a << 16) | (b << 8) | c;
        out.push_back(kTab[(triple >> 18) & 0x3F]);
        out.push_back(kTab[(triple >> 12) & 0x3F]);
        out.push_back((i + 1 < len) ? kTab[(triple >> 6) & 0x3F] : '=');
        out.push_back((i + 2 < len) ? kTab[triple & 0x3F] : '=');
    }
    return out;
}

std::string shSingleQuote(const std::string& s) {
    std::string out;
    out.reserve(s.size() + 4);
    out.push_back('\'');
    for (char c : s) {
        if (c == '\'') out += "'\\''";
        else out.push_back(c);
    }
    out.push_back('\'');
    return out;
}

std::string winToWslPath(const std::string& raw) {
    size_t a = 0;
    size_t b = raw.size();
    while (a < b && std::isspace(static_cast<unsigned char>(raw[a]))) ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(raw[b - 1]))) --b;
    std::string s = raw.substr(a, b - a);
    if (s.empty() || s[0] == '/' || s[0] == '~') return s;
    std::replace(s.begin(), s.end(), '\\', '/');
    if (s.size() >= 2 && std::isalpha(static_cast<unsigned char>(s[0])) && s[1] == ':') {
        const char drive = static_cast<char>(std::tolower(static_cast<unsigned char>(s[0])));
        const std::string rest = s.substr(2);
        if (rest.empty()) return std::string("/mnt/") + drive;
        if (rest[0] == '/') return std::string("/mnt/") + drive + rest;
        return std::string("/mnt/") + drive + "/" + rest;
    }
    return s;
}

std::string buildSourceGuardPrefix(const std::string& explicitBashrc) {
    if (!explicitBashrc.empty()) {
        std::string targetDir = explicitBashrc;
        const size_t etcPos = targetDir.rfind("/etc/bashrc");
        if (etcPos != std::string::npos) targetDir.resize(etcPos);
        return "if [ \"$WM_PROJECT_DIR\" != " + shSingleQuote(targetDir) +
            " ]; then source " + shSingleQuote(explicitBashrc) + " >/dev/null 2>&1; fi; ";
    }
    return "if [ -z \"$FOAM_APPBIN\" ]; then for d in /usr/lib/openfoam/openfoam* /opt/openfoam* /usr/share/openfoam*; do "
           "if [ -f \"$d/etc/bashrc\" ]; then source \"$d/etc/bashrc\" >/dev/null 2>&1; break; fi; done; fi; ";
}

ProcessOutput runHiddenProcess(
    const std::wstring& cmdLine,
    const std::wstring& workDir,
    const std::vector<std::pair<std::wstring, std::wstring>>& extraEnv
) {
    ProcessOutput res;
#ifdef _WIN32
    SECURITY_ATTRIBUTES sa{};
    sa.nLength = sizeof(sa);
    sa.bInheritHandle = TRUE;

    HANDLE outReadRaw = nullptr;
    HANDLE outWriteRaw = nullptr;
    HANDLE errReadRaw = nullptr;
    HANDLE errWriteRaw = nullptr;
    if (!CreatePipe(&outReadRaw, &outWriteRaw, &sa, 0)) return res;
    UniqueHandle outRead(outReadRaw);
    UniqueHandle outWrite(outWriteRaw);
    if (!CreatePipe(&errReadRaw, &errWriteRaw, &sa, 0)) return res;
    UniqueHandle errRead(errReadRaw);
    UniqueHandle errWrite(errWriteRaw);

    SetHandleInformation(outRead.get(), HANDLE_FLAG_INHERIT, 0);
    SetHandleInformation(errRead.get(), HANDLE_FLAG_INHERIT, 0);

    STARTUPINFOW si{};
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdInput = INVALID_HANDLE_VALUE;
    si.hStdOutput = outWrite.get();
    si.hStdError = errWrite.get();

    std::wstring cmdMut = cmdLine;
    std::wstring envBlock;
    LPVOID envPtr = nullptr;
    DWORD flags = CREATE_NO_WINDOW;
    if (!extraEnv.empty()) {
        LPWCH cur = GetEnvironmentStringsW();
        if (cur) {
            const wchar_t* p = cur;
            while (*p) {
                const size_t len = wcslen(p);
                envBlock.append(p, len + 1);
                p += len + 1;
            }
            FreeEnvironmentStringsW(cur);
        }
        for (const auto& kv : extraEnv) {
            envBlock += kv.first + L"=" + kv.second;
            envBlock.push_back(L'\0');
        }
        envBlock.push_back(L'\0');
        envPtr = envBlock.data();
        flags |= CREATE_UNICODE_ENVIRONMENT;
    }

    PROCESS_INFORMATION pi{};
    const BOOL ok = CreateProcessW(
        nullptr,
        cmdMut.data(),
        nullptr,
        nullptr,
        TRUE,
        flags,
        envPtr,
        workDir.empty() ? nullptr : workDir.c_str(),
        &si,
        &pi
    );
    outWrite.reset();
    errWrite.reset();
    if (!ok) return res;

    UniqueHandle proc(pi.hProcess);
    UniqueHandle thr(pi.hThread);

    auto readPipe = [](HANDLE h, std::string& dst) {
        char buf[8192];
        DWORD got = 0;
        while (ReadFile(h, buf, sizeof(buf), &got, nullptr) && got > 0) {
            dst.append(buf, got);
        }
    };

    std::thread tErr([&]() { readPipe(errRead.get(), res.stderrText); });
    readPipe(outRead.get(), res.stdoutText);
    tErr.join();

    WaitForSingleObject(proc.get(), INFINITE);
    DWORD code = 1;
    GetExitCodeProcess(proc.get(), &code);
    res.exitCode = static_cast<int>(code);
#else
    (void)cmdLine; (void)workDir; (void)extraEnv;
#endif
    return res;
}

bool isWslAvailable() {
    static std::atomic<int> cached{-1};
    int v = cached.load();
    if (v >= 0) return v == 1;
    const ProcessOutput out = runHiddenProcess(L"wsl.exe --status");
    const bool ok = (out.exitCode == 0);
    cached.store(ok ? 1 : 0);
    return ok;
}

std::vector<std::string> listWslDistros() {
    std::vector<std::string> out;
#ifdef _WIN32
    const ProcessOutput res = runHiddenProcess(L"wsl.exe --list --quiet");
    if (res.exitCode != 0) return out;
    const std::string text = decodeWslOutputText(res.stdoutText);
    size_t pos = 0;
    while (pos < text.size()) {
        size_t nl = text.find('\n', pos);
        if (nl == std::string::npos) nl = text.size();
        std::string line = text.substr(pos, nl - pos);
        while (!line.empty() && (line.back() == '\r' || line.back() == ' ' || line.back() == '\t')) line.pop_back();
        size_t a = 0;
        while (a < line.size() && (line[a] == ' ' || line[a] == '\t')) ++a;
        line = line.substr(a);
        if (!line.empty()) out.push_back(std::move(line));
        pos = nl + 1;
    }
#endif
    return out;
}

std::string defaultWslDistro() {
#ifdef _WIN32
    const ProcessOutput res = runHiddenProcess(L"wsl.exe --list --verbose");
    if (res.exitCode == 0) {
        const std::string text = decodeWslOutputText(res.stdoutText);
        size_t pos = 0;
        while (pos < text.size()) {
            size_t nl = text.find('\n', pos);
            if (nl == std::string::npos) nl = text.size();
            std::string line = text.substr(pos, nl - pos);
            size_t a = 0;
            while (a < line.size() && std::isspace(static_cast<unsigned char>(line[a]))) ++a;
            if (a < line.size() && line[a] == '*') {
                ++a;
                while (a < line.size() && std::isspace(static_cast<unsigned char>(line[a]))) ++a;
                size_t b = a;
                while (b < line.size() && !std::isspace(static_cast<unsigned char>(line[b]))) ++b;
                if (b > a) return line.substr(a, b - a);
            }
            pos = nl + 1;
        }
    }
#endif
    const auto list = listWslDistros();
    return list.empty() ? std::string() : list.front();
}

ProcessOutput runWslBash(
    const std::string& bashScript,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& caseDir,
    const std::string& explicitBashrc
) {
    std::string fullScript;
    if (!caseDir.empty()) {
        fullScript += "cd " + shSingleQuote(winToWslPath(caseDir)) + " && ";
    }
    fullScript += buildSourceGuardPrefix(explicitBashrc);
    fullScript += bashScript;

    const std::string b64 = base64Encode(
        reinterpret_cast<const uint8_t*>(fullScript.data()),
        fullScript.size()
    );
    const std::string runner = "echo " + b64 + " | base64 -d | bash";

#ifdef _WIN32
    if (!sshTarget.empty()) {
        std::string wslCmd = "wsl.exe";
        if (!distro.empty()) wslCmd += " -d " + distro;
        wslCmd += " bash -c " + shSingleQuote(runner);
        const std::string sshCmd =
            "ssh -o BatchMode=yes -o ServerAliveInterval=15 -o ConnectTimeout=10 " +
            sshTarget + " \"" + wslCmd + "\"";
        return runHiddenProcess(utf8ToWide(sshCmd));
    }
    std::wstring cmd = L"wsl.exe";
    if (!distro.empty()) {
        cmd += L" -d " + utf8ToWide(distro);
    }
    cmd += L" -- bash -c \"" + utf8ToWide(runner) + L"\"";
    return runHiddenProcess(cmd);
#else
    (void)distro; (void)sshTarget;
    return {};
#endif
}

struct LiveConPtySession::Impl {
#ifdef _WIN32
    HPCON hpc = nullptr;
    UniqueHandle inWrite;
    UniqueHandle outRead;
    UniqueHandle proc;
    UniqueHandle thr;
#endif
    std::mutex writeMu;
    std::atomic<bool> stopping{false};
    std::thread readerThread;
    std::string label;
};

LiveConPtySession::LiveConPtySession() : impl_(std::make_unique<Impl>()) {}

LiveConPtySession::~LiveConPtySession() {
    terminate();
}

std::string LiveConPtySession::shellLabel() const {
    return impl_->label;
}

bool LiveConPtySession::start(
    const PtySpawnConfig& cfg,
    DataCallback onData,
    ExitCallback onExit,
    std::string& err
) {
#ifdef _WIN32
    HANDLE ptyInReadRaw = nullptr;
    HANDLE ptyInWriteRaw = nullptr;
    HANDLE ptyOutReadRaw = nullptr;
    HANDLE ptyOutWriteRaw = nullptr;
    if (!CreatePipe(&ptyInReadRaw, &ptyInWriteRaw, nullptr, 0) ||
        !CreatePipe(&ptyOutReadRaw, &ptyOutWriteRaw, nullptr, 0)) {
        err = "CreatePipe failed for ConPTY";
        return false;
    }
    UniqueHandle ptyInRead(ptyInReadRaw);
    UniqueHandle ptyInWrite(ptyInWriteRaw);
    UniqueHandle ptyOutRead(ptyOutReadRaw);
    UniqueHandle ptyOutWrite(ptyOutWriteRaw);

    COORD sz{};
    sz.X = static_cast<SHORT>(std::clamp<uint16_t>(cfg.cols, 30, 320));
    sz.Y = static_cast<SHORT>(std::clamp<uint16_t>(cfg.rows, 8, 200));

    HPCON hpc = nullptr;
    const HRESULT hr = CreatePseudoConsole(sz, ptyInRead.get(), ptyOutWrite.get(), 0, &hpc);
    if (FAILED(hr) || !hpc) {
        err = "CreatePseudoConsole failed";
        return false;
    }

    SIZE_T attrSize = 0;
    InitializeProcThreadAttributeList(nullptr, 1, 0, &attrSize);
    std::vector<uint8_t> attrBuf(attrSize);
    auto* attrList = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(attrBuf.data());
    if (!InitializeProcThreadAttributeList(attrList, 1, 0, &attrSize)) {
        ClosePseudoConsole(hpc);
        err = "InitializeProcThreadAttributeList failed";
        return false;
    }
    if (!UpdateProcThreadAttribute(
            attrList, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, hpc, sizeof(hpc), nullptr, nullptr)) {
        DeleteProcThreadAttributeList(attrList);
        ClosePseudoConsole(hpc);
        err = "UpdateProcThreadAttribute failed";
        return false;
    }

    std::string initCmd;
    if (!cfg.cwd.empty()) {
        initCmd += "cd " + shSingleQuote(winToWslPath(cfg.cwd)) + " 2>/dev/null; ";
    }
    if (!cfg.bashrc.empty()) {
        initCmd += buildSourceGuardPrefix(cfg.bashrc);
    }
    initCmd += "export PROMPT_COMMAND='printf \"\\033]0;ffcwd|%s|%s|%s|%s\\007\" \"${USER:-user}\" \"${HOSTNAME:-wsl}\" \"$HOME\" \"$PWD\"'\n";

    const std::string initB64 = base64Encode(
        reinterpret_cast<const uint8_t*>(initCmd.data()),
        initCmd.size()
    );
    std::wstring cmdLine;
    if (!cfg.sshTarget.empty()) {
        impl_->label = "SSH:" + cfg.sshTarget;
        std::string remote = "wsl.exe";
        if (!cfg.distro.empty()) remote += " -d " + cfg.distro;
        remote += " -- bash -c 'source <(echo " + initB64 + " | base64 -d); exec bash -i'";
        cmdLine = utf8ToWide("ssh -tt -o BatchMode=yes -o ServerAliveInterval=15 " + cfg.sshTarget + " \"" + remote + "\"");
    } else if (isWslAvailable()) {
        const std::string d = cfg.distro.empty() ? defaultWslDistro() : cfg.distro;
        impl_->label = d.empty() ? "WSL" : ("WSL:" + d);
        cmdLine = L"wsl.exe";
        if (!d.empty()) cmdLine += L" -d " + utf8ToWide(d);
        cmdLine += L" -- bash -c \"source <(echo " + utf8ToWide(initB64) + L" | base64 -d); exec bash -i\"";
    } else {
        impl_->label = "PowerShell";
        cmdLine = L"powershell.exe -NoLogo";
    }

    STARTUPINFOEXW si{};
    si.StartupInfo.cb = sizeof(si);
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
    si.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
    si.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
    si.lpAttributeList = attrList;
    PROCESS_INFORMATION pi{};
    std::wstring cmdMut = cmdLine;
    const BOOL ok = CreateProcessW(
        nullptr,
        cmdMut.data(),
        nullptr,
        nullptr,
        FALSE,
        EXTENDED_STARTUPINFO_PRESENT,
        nullptr,
        nullptr,
        &si.StartupInfo,
        &pi
    );
    DeleteProcThreadAttributeList(attrList);
    ptyInRead.reset();
    ptyOutWrite.reset();

    if (!ok) {
        ClosePseudoConsole(hpc);
        err = "CreateProcessW failed for ConPTY shell";
        return false;
    }

    impl_->hpc = hpc;
    impl_->inWrite = std::move(ptyInWrite);
    impl_->outRead = std::move(ptyOutRead);
    impl_->proc.reset(pi.hProcess);
    impl_->thr.reset(pi.hThread);
    impl_->stopping.store(false);

    Impl* rawImpl = impl_.get();
    impl_->readerThread = std::thread([rawImpl, onData = std::move(onData), onExit = std::move(onExit)]() {
        std::vector<uint8_t> buf(4096);
        DWORD got = 0;
        while (!rawImpl->stopping.load()) {
            if (!ReadFile(rawImpl->outRead.get(), buf.data(), static_cast<DWORD>(buf.size()), &got, nullptr) || got == 0) {
                break;
            }
            if (onData) {
                std::vector<uint8_t> chunk(buf.begin(), buf.begin() + got);
                onData(chunk);
            }
        }
        if (onExit && !rawImpl->stopping.load()) {
            onExit("Shell exited (" + rawImpl->label + ")");
        }
    });
    return true;
#else
    (void)cfg; (void)onData; (void)onExit;
    err = "ConPTY only supported on Windows";
    return false;
#endif
}

bool LiveConPtySession::writeBytes(const uint8_t* data, size_t len) {
#ifdef _WIN32
    if (!data || len == 0) return true;
    std::lock_guard<std::mutex> lk(impl_->writeMu);
    if (!impl_->inWrite) return false;
    DWORD written = 0;
    return WriteFile(impl_->inWrite.get(), data, static_cast<DWORD>(len), &written, nullptr) == TRUE;
#else
    (void)data; (void)len;
    return false;
#endif
}

void LiveConPtySession::resize(uint16_t cols, uint16_t rows) {
#ifdef _WIN32
    if (!impl_->hpc) return;
    COORD sz{};
    sz.X = static_cast<SHORT>(std::clamp<uint16_t>(cols, 30, 320));
    sz.Y = static_cast<SHORT>(std::clamp<uint16_t>(rows, 8, 200));
    ResizePseudoConsole(impl_->hpc, sz);
#else
    (void)cols; (void)rows;
#endif
}

void LiveConPtySession::terminate() {
    if (!impl_) return;
    impl_->stopping.store(true);
#ifdef _WIN32
    if (impl_->proc) {
        TerminateProcess(impl_->proc.get(), 0);
    }
    if (impl_->hpc) {
        ClosePseudoConsole(impl_->hpc);
        impl_->hpc = nullptr;
    }
    impl_->inWrite.reset();
    impl_->outRead.reset();
#endif
    if (impl_->readerThread.joinable()) {
        impl_->readerThread.join();
    }
#ifdef _WIN32
    impl_->proc.reset();
    impl_->thr.reset();
#endif
}

}
