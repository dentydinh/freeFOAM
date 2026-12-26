#pragma once

#include <atomic>
#include <cstdint>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace ff::compute {

struct ProcessOutput {
    int exitCode = -1;
    std::string stdoutText;
    std::string stderrText;
};

bool isWslAvailable();
std::string defaultWslDistro();
std::vector<std::string> listWslDistros();
std::string winToWslPath(const std::string& raw);
std::string shSingleQuote(const std::string& s);
std::string base64Encode(const uint8_t* data, size_t len);
std::string buildSourceGuardPrefix(const std::string& explicitBashrc);

ProcessOutput runHiddenProcess(
    const std::wstring& cmdLine,
    const std::wstring& workDir = L"",
    const std::vector<std::pair<std::wstring, std::wstring>>& extraEnv = {}
);

ProcessOutput runWslBash(
    const std::string& bashScript,
    const std::string& distro = "",
    const std::string& sshTarget = "",
    const std::string& caseDir = "",
    const std::string& explicitBashrc = ""
);

struct PtySpawnConfig {
    std::string distro;
    std::string cwd;
    std::string sshTarget;
    std::string bashrc;
    uint16_t cols = 120;
    uint16_t rows = 32;
};

class LiveConPtySession {
public:
    using DataCallback = std::function<void(const std::vector<uint8_t>&)>;
    using ExitCallback = std::function<void(const std::string&)>;

    LiveConPtySession();
    ~LiveConPtySession();

    LiveConPtySession(const LiveConPtySession&) = delete;
    LiveConPtySession& operator=(const LiveConPtySession&) = delete;

    bool start(const PtySpawnConfig& cfg, DataCallback onData, ExitCallback onExit, std::string& err);
    bool writeBytes(const uint8_t* data, size_t len);
    void resize(uint16_t cols, uint16_t rows);
    void terminate();
    std::string shellLabel() const;

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

}
