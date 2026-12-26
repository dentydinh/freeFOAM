#pragma once

#include "computeRpcGenerated.h"

#include <string>
#include <vector>

namespace ff::compute {

bool matchOpenfoamPatchPattern(const std::string& patternRaw, const std::string& patchName);

bool buildCaseSnapshot(
    const std::string& caseDir,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    CaseSnapshotFbT& outSnap,
    std::string& err
);

void discoverOpenfoamEnv(
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    bool includeSolvers,
    std::vector<std::string>& outSolvers,
    std::vector<std::unique_ptr<OpenFoamInstallFbT>>& outInstalls,
    OpenFoamCapabilitiesFbT& outCaps
);

}
