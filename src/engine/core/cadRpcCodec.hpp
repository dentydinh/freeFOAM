#pragma once

#include "ffExport.hpp"
#include "cadRpcGenerated.h"
#include "computeRpcGenerated.h"
#include "engineRpcGenerated.h"

#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace ff {

FF_CORE_API bool decodeCadRpcRequest(
    const uint8_t* data,
    size_t len,
    ff::cad::CadRpcRequestT& outReq,
    std::string& err
);

FF_CORE_API std::vector<uint8_t> encodeCadRpcResponse(
    const ff::cad::CadRpcResponseT& resp
);

FF_CORE_API bool decodeEngineRpcRequest(
    const uint8_t* data,
    size_t len,
    ff::engine::EngineRpcRequestT& outReq,
    std::string& err
);

FF_CORE_API std::vector<uint8_t> encodeEngineRpcResponse(
    const ff::engine::EngineRpcResponseT& resp
);

FF_CORE_API bool decodeComputeRpcRequest(
    const uint8_t* data,
    size_t len,
    ff::compute::ComputeRpcRequestT& outReq,
    std::string& err
);

FF_CORE_API std::vector<uint8_t> encodeComputeRpcResponse(
    const ff::compute::ComputeRpcResponseT& resp
);

FF_CORE_API bool decodePtyClientFrame(
    const uint8_t* data,
    size_t len,
    ff::compute::PtyClientWireFbT& outFrame,
    std::string& err
);

FF_CORE_API std::vector<uint8_t> encodePtyServerFrame(
    const ff::compute::PtyServerWireFbT& frame
);

FF_CORE_API std::vector<uint8_t> encodeTelemetryFrame(
    const ff::compute::TelemetryWireFbT& frame
);

}
