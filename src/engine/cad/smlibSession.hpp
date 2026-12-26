#pragma once

#include "cadRpcGenerated.h"
#include "ffExport.hpp"

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace ff {

class SmlibSession {
public:
    FF_CAD_API SmlibSession();
    FF_CAD_API ~SmlibSession();

    SmlibSession(const SmlibSession&) = delete;
    SmlibSession& operator=(const SmlibSession&) = delete;

    struct Summary {
        bool hasGeometry = false;
        std::string sourceName;
        std::string sourceHash;
        std::string chainHash;
        uint32_t numFaces = 0;
        uint32_t numTris = 0;
        uint32_t numEdges = 0;
    };

    FF_CAD_API Summary summary() const;
    FF_CAD_API std::vector<uint8_t> currentCadm() const;
    FF_CAD_API void clearMemoryCache();

    FF_CAD_API bool handleRpc(
        const ff::cad::CadRpcRequestT& req,
        const std::string& resolvedCacheDir,
        ff::cad::CadRpcResponseT& resp
    );

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

}
