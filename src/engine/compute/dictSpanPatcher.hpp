#pragma once

#include "computeRpcGenerated.h"

#include <string>
#include <vector>

namespace ff::compute {

bool applyCaseDictPatches(
    const std::string& caseDir,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    const std::vector<std::unique_ptr<CaseDictEditFbT>>& edits,
    std::vector<std::string>& outFilesWritten,
    std::string& outValidatedRaw,
    std::string& err
);

}
