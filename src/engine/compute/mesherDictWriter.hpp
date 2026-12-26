#pragma once

#include "computeRpcGenerated.h"

#include <Eigen/Dense>
#include <filesystem>
#include <string>
#include <vector>

namespace ff::compute {

std::string makeFoamHeader(const std::string& cls, const std::string& obj, const std::string& loc = "");

void normalizeFreeFoamHeader(const std::string& relPath, std::string& content);

std::string makeDecomposeParDictText(uint32_t nProcs, const std::string& method, const std::vector<uint32_t>& divs);

std::string makeBlockMeshDictText(
    const Eigen::Vector3d& bmin,
    const Eigen::Vector3d& bmax,
    double cellSize,
    const std::vector<std::unique_ptr<KeyValueFbT>>& extraEntries
);

bool writeMesherDictSuite(
    const std::filesystem::path& root,
    const CaseMesherSpecFbT& spec,
    const Eigen::Vector3d& bmin,
    const Eigen::Vector3d& bmax,
    std::vector<std::string>& outFilesWritten,
    std::string& err
);

bool writeLfFile(const std::filesystem::path& full, const std::string& content, std::string& err);

}
