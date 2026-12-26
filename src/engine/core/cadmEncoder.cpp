#include "cadmEncoder.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>
#include <memory>
#include <thread>

#ifdef FREEFOAM_WITH_ZSTD
#include <zstd.h>
#endif

namespace ff {

void CadmMeshData::recomputeBbox() {
    if (positions.size() < 3) {
        bboxMin = {0.0f, 0.0f, 0.0f};
        bboxMax = {0.0f, 0.0f, 0.0f};
        return;
    }
    bboxMin = {
        std::numeric_limits<float>::infinity(),
        std::numeric_limits<float>::infinity(),
        std::numeric_limits<float>::infinity(),
    };
    bboxMax = {
        -std::numeric_limits<float>::infinity(),
        -std::numeric_limits<float>::infinity(),
        -std::numeric_limits<float>::infinity(),
    };
    for (size_t i = 0; i + 2 < positions.size(); i += 3) {
        for (int k = 0; k < 3; ++k) {
            bboxMin[k] = std::min(bboxMin[k], positions[i + k]);
            bboxMax[k] = std::max(bboxMax[k], positions[i + k]);
        }
    }
}

std::vector<uint8_t> CadmMeshData::encodeCadmV1(bool compress) const {
    const uint32_t nv = numVerts();
    const uint32_t nt = numTris();
    const uint32_t ne = numEdges();

    uint32_t flags = 0;
    const bool hasNormals = (normals.size() == positions.size() && nv > 0);
    const bool hasFaceIds = (triFaceIds.size() == nt && nt > 0);
    const bool hasEdges = (ne > 0);
    const bool hasScalars = (scalars.size() == nv && nv > 0);
    const bool hasFaceTags = (faceTags.size() == numFaces && numFaces > 0);
    const bool hasEdgeIds = (hasEdges && edgeIds.size() == ne);

    if (hasNormals) flags |= CADM_FLAG_NORMALS;
    if (hasFaceIds) flags |= CADM_FLAG_FACE_IDS;
    if (hasEdges) flags |= CADM_FLAG_EDGES;
    if (hasScalars) flags |= CADM_FLAG_SCALARS;
    if (isLodProxy) flags |= CADM_FLAG_IS_LOD_PROXY;
    if (hasFaceTags) flags |= CADM_FLAG_FACE_TAGS;
    if (hasEdgeIds) flags |= CADM_FLAG_EDGE_IDS;

    const size_t bodyBytes =
        positions.size() * 4 +
        (hasNormals ? normals.size() * 4 : 0) +
        indices.size() * 4 +
        (hasFaceIds ? triFaceIds.size() * 4 : 0) +
        (hasEdges ? edgeIndices.size() * 4 : 0) +
        (hasScalars ? scalars.size() * 4 : 0) +
        (hasFaceTags ? faceTags.size() * 8 : 0) +
        (hasEdgeIds ? edgeIds.size() * 4 : 0);

    std::vector<uint8_t> rawBody;
    rawBody.reserve(bodyBytes);
    auto appendRaw = [](std::vector<uint8_t>& dst, const void* ptr, size_t nbytes) {
        if (nbytes == 0) return;
        const uint8_t* p = reinterpret_cast<const uint8_t*>(ptr);
        dst.insert(dst.end(), p, p + nbytes);
    };

    appendRaw(rawBody, positions.data(), positions.size() * sizeof(float));
    if (hasNormals) appendRaw(rawBody, normals.data(), normals.size() * sizeof(float));
    appendRaw(rawBody, indices.data(), indices.size() * sizeof(uint32_t));
    if (hasFaceIds) appendRaw(rawBody, triFaceIds.data(), triFaceIds.size() * sizeof(uint32_t));
    if (hasEdges) appendRaw(rawBody, edgeIndices.data(), edgeIndices.size() * sizeof(uint32_t));
    if (hasScalars) appendRaw(rawBody, scalars.data(), scalars.size() * sizeof(float));
    if (hasFaceTags) appendRaw(rawBody, faceTags.data(), faceTags.size() * sizeof(uint64_t));
    if (hasEdgeIds) appendRaw(rawBody, edgeIds.data(), edgeIds.size() * sizeof(uint32_t));

    std::vector<uint8_t> finalBody;
#ifdef FREEFOAM_WITH_ZSTD
    if (compress && rawBody.size() >= 65536) {
        const size_t bound = ZSTD_compressBound(rawBody.size());
        finalBody.resize(bound);
        size_t csz = 0;
        if (rawBody.size() > 1024 * 1024) {
            auto cctxDeleter = [](ZSTD_CCtx* c) { if (c) ZSTD_freeCCtx(c); };
            std::unique_ptr<ZSTD_CCtx, decltype(cctxDeleter)> cctx(ZSTD_createCCtx(), cctxDeleter);
            if (cctx) {
                const unsigned workers = std::clamp(std::thread::hardware_concurrency(), 2u, 8u);
                ZSTD_CCtx_setParameter(cctx.get(), ZSTD_c_compressionLevel, 3);
                ZSTD_CCtx_setParameter(cctx.get(), ZSTD_c_nbWorkers, static_cast<int>(workers));
                csz = ZSTD_compress2(cctx.get(), finalBody.data(), bound, rawBody.data(), rawBody.size());
            } else {
                csz = ZSTD_compress(finalBody.data(), bound, rawBody.data(), rawBody.size(), 3);
            }
        } else {
            csz = ZSTD_compress(finalBody.data(), bound, rawBody.data(), rawBody.size(), 1);
        }
        if (!ZSTD_isError(csz) && csz < rawBody.size()) {
            finalBody.resize(csz);
            flags |= CADM_FLAG_ZSTD_BODY;
        } else {
            finalBody = std::move(rawBody);
        }
    } else {
        finalBody = std::move(rawBody);
    }
#else
    (void)compress;
    finalBody = std::move(rawBody);
#endif

    std::vector<uint8_t> out;
    out.reserve(56 + finalBody.size());
    auto pushU32 = [&](uint32_t v) { appendRaw(out, &v, 4); };
    auto pushF32 = [&](float v) { appendRaw(out, &v, 4); };

    out.push_back('C');
    out.push_back('A');
    out.push_back('D');
    out.push_back('M');
    pushU32(CADM_VERSION);
    pushU32(flags);
    pushU32(chunkId);
    pushU32(nv);
    pushU32(nt);
    pushU32(ne);
    pushU32(numFaces);
    for (float v : bboxMin) pushF32(v);
    for (float v : bboxMax) pushF32(v);
    out.insert(out.end(), finalBody.begin(), finalBody.end());
    return out;
}

}
