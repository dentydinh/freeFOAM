#pragma once

#include "computeRpcGenerated.h"

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace ff::compute {

std::filesystem::path defaultWorkspaceRoot();

bool executeCaseCreate(
    const CaseCreateSpecFbT& spec,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    std::string& outCaseDir,
    std::vector<std::string>& outFilesWritten,
    std::string& err
);

bool executeCaseMesher(
    const std::string& caseDir,
    const CaseMesherSpecFbT& spec,
    std::vector<std::string>& outFilesWritten,
    std::string& err
);

bool executeCaseValidate(
    const std::string& caseDir,
    std::vector<std::unique_ptr<ValidationIssueFbT>>& outIssues,
    std::string& err
);

void executeListCases(
    const std::filesystem::path& root,
    std::vector<std::unique_ptr<RemoteCaseSummaryFbT>>& outCases
);

bool executeListCaseTree(
    const std::string& caseDir,
    std::vector<std::unique_ptr<RemoteCaseEntryFbT>>& outEntries,
    std::string& err
);

bool executeReadCaseFile(
    const std::string& caseDir,
    const std::string& relPath,
    std::string& outContent,
    std::string& err
);

bool executeWriteCaseFile(
    const std::string& caseDir,
    const std::string& relPath,
    const std::string& content,
    uint64_t& outBytesWritten,
    std::string& err
);


bool packFfcaArchive(
    const std::filesystem::path& caseDir,
    bool includeSetup,
    bool includeMesh,
    bool includeProcessors,
    bool includeTimeDirs,
    std::vector<uint8_t>& outCompressed,
    std::string& err
);

bool unpackFfcaArchive(
    const std::vector<uint8_t>& compressed,
    const std::filesystem::path& destDir,
    uint64_t& outFilesUnpacked,
    std::string& err
);

}
