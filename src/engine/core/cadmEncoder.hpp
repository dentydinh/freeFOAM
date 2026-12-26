#pragma once

#include "ffExport.hpp"

#include <array>
#include <cstdint>
#include <string>
#include <vector>

namespace ff {

constexpr uint32_t CADM_VERSION = 1;
constexpr uint32_t CADM_FLAG_NORMALS = 1u << 0;
constexpr uint32_t CADM_FLAG_FACE_IDS = 1u << 1;
constexpr uint32_t CADM_FLAG_EDGES = 1u << 2;
constexpr uint32_t CADM_FLAG_SCALARS = 1u << 3;
constexpr uint32_t CADM_FLAG_IS_LOD_PROXY = 1u << 4;
constexpr uint32_t CADM_FLAG_ZSTD_BODY = 1u << 5;
constexpr uint32_t CADM_FLAG_FACE_TAGS = 1u << 6;
constexpr uint32_t CADM_FLAG_EDGE_IDS = 1u << 7;

struct CadmMeshData {
    uint32_t chunkId = 1;
    uint32_t numFaces = 0;
    bool isLodProxy = false;
    std::array<float, 3> bboxMin = {0.0f, 0.0f, 0.0f};
    std::array<float, 3> bboxMax = {0.0f, 0.0f, 0.0f};
    std::vector<float> positions;
    std::vector<float> normals;
    std::vector<uint32_t> indices;
    std::vector<uint32_t> triFaceIds;
    std::vector<uint32_t> edgeIndices;
    std::vector<float> scalars;
    std::vector<uint64_t> faceTags;
    std::vector<uint32_t> edgeIds;

    uint32_t numVerts() const { return static_cast<uint32_t>(positions.size() / 3); }
    uint32_t numTris() const { return static_cast<uint32_t>(indices.size() / 3); }
    uint32_t numEdges() const { return static_cast<uint32_t>(edgeIndices.size() / 2); }

    FF_CORE_API void recomputeBbox();
    FF_CORE_API std::vector<uint8_t> encodeCadmV1(bool compress = true) const;
};


}
