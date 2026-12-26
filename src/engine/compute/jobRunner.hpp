#pragma once

#include "computeRpcGenerated.h"

#include <cstdint>
#include <functional>
#include <memory>
#include <string>

namespace ff::compute {

struct JobRunParams {
    std::string command;
    std::string caseDir;
    std::string distro;
    std::string bashrc;
    std::string sshTarget;
    bool hasUseWsl = false;
    bool useWsl = true;
};

struct JobStatusInfo {
    bool running = false;
    uint32_t pid = 0;
    std::string command;
};

class JobRunner {
public:
    using SubscriberFn = std::function<bool(const TelemetryWireFbT&)>;

    JobRunner();
    ~JobRunner();

    JobRunner(const JobRunner&) = delete;
    JobRunner& operator=(const JobRunner&) = delete;

    uint64_t subscribe(SubscriberFn fn);
    void unsubscribe(uint64_t id);

    bool startJob(const JobRunParams& params, uint32_t& outPid, std::string& err);
    bool stopJob(bool& outStopped);
    JobStatusInfo status() const;
    void feedPtyOutputBytes(const uint8_t* data, size_t len);
    void watchCaseResiduals(const std::string& caseDir, const std::string& solverId, bool anchorToEnd);

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

}
