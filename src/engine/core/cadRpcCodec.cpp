#include "cadRpcCodec.hpp"

namespace ff {

bool decodeCadRpcRequest(
    const uint8_t* data,
    size_t len,
    ff::cad::CadRpcRequestT& outReq,
    std::string& err
) {
    if (!data || len < 8) {
        err = "Empty or truncated FlatBuffers CadRpcRequest payload";
        return false;
    }
    flatbuffers::Verifier verifier(data, len);
    if (!verifier.VerifyBuffer<ff::cad::CadRpcRequest>(nullptr)) {
        err = "FlatBuffers CadRpcRequest verification failed";
        return false;
    }
    const auto* root = flatbuffers::GetRoot<ff::cad::CadRpcRequest>(data);
    if (!root) {
        err = "Null FlatBuffers CadRpcRequest root";
        return false;
    }
    root->UnPackTo(&outReq);
    return true;
}

std::vector<uint8_t> encodeCadRpcResponse(const ff::cad::CadRpcResponseT& resp) {
    flatbuffers::FlatBufferBuilder fbb(1024 + resp.cadmBytes.size());
    auto offset = ff::cad::CadRpcResponse::Pack(fbb, &resp);
    fbb.Finish(offset);
    const uint8_t* ptr = fbb.GetBufferPointer();
    return std::vector<uint8_t>(ptr, ptr + fbb.GetSize());
}

bool decodeEngineRpcRequest(
    const uint8_t* data,
    size_t len,
    ff::engine::EngineRpcRequestT& outReq,
    std::string& err
) {
    if (!data || len < 8) {
        err = "Empty or truncated FlatBuffers EngineRpcRequest payload";
        return false;
    }
    flatbuffers::Verifier verifier(data, len);
    if (!verifier.VerifyBuffer<ff::engine::EngineRpcRequest>(nullptr)) {
        err = "FlatBuffers EngineRpcRequest verification failed";
        return false;
    }
    const auto* root = flatbuffers::GetRoot<ff::engine::EngineRpcRequest>(data);
    if (!root) {
        err = "Null FlatBuffers EngineRpcRequest root";
        return false;
    }
    root->UnPackTo(&outReq);
    return true;
}

std::vector<uint8_t> encodeEngineRpcResponse(const ff::engine::EngineRpcResponseT& resp) {
    flatbuffers::FlatBufferBuilder fbb(1024 + resp.cadmBytes.size());
    auto offset = ff::engine::EngineRpcResponse::Pack(fbb, &resp);
    fbb.Finish(offset);
    const uint8_t* ptr = fbb.GetBufferPointer();
    return std::vector<uint8_t>(ptr, ptr + fbb.GetSize());
}

bool decodeComputeRpcRequest(
    const uint8_t* data,
    size_t len,
    ff::compute::ComputeRpcRequestT& outReq,
    std::string& err
) {
    if (!data || len < 8) {
        err = "Empty or truncated FlatBuffers ComputeRpcRequest payload";
        return false;
    }
    flatbuffers::Verifier verifier(data, len);
    if (!verifier.VerifyBuffer<ff::compute::ComputeRpcRequest>(nullptr)) {
        err = "FlatBuffers ComputeRpcRequest verification failed";
        return false;
    }
    const auto* root = flatbuffers::GetRoot<ff::compute::ComputeRpcRequest>(data);
    if (!root) {
        err = "Null FlatBuffers ComputeRpcRequest root";
        return false;
    }
    root->UnPackTo(&outReq);
    return true;
}

std::vector<uint8_t> encodeComputeRpcResponse(const ff::compute::ComputeRpcResponseT& resp) {
    flatbuffers::FlatBufferBuilder fbb(2048 + resp.payloadBytes.size());
    auto offset = ff::compute::ComputeRpcResponse::Pack(fbb, &resp);
    fbb.Finish(offset);
    const uint8_t* ptr = fbb.GetBufferPointer();
    return std::vector<uint8_t>(ptr, ptr + fbb.GetSize());
}

bool decodePtyClientFrame(
    const uint8_t* data,
    size_t len,
    ff::compute::PtyClientWireFbT& outFrame,
    std::string& err
) {
    if (!data || len < 8) {
        err = "Empty or truncated FlatBuffers PtyClientWireFb payload";
        return false;
    }
    flatbuffers::Verifier verifier(data, len);
    if (!verifier.VerifyBuffer<ff::compute::PtyClientWireFb>(nullptr)) {
        err = "FlatBuffers PtyClientWireFb verification failed";
        return false;
    }
    const auto* root = flatbuffers::GetRoot<ff::compute::PtyClientWireFb>(data);
    if (!root) {
        err = "Null FlatBuffers PtyClientWireFb root";
        return false;
    }
    root->UnPackTo(&outFrame);
    return true;
}

std::vector<uint8_t> encodePtyServerFrame(const ff::compute::PtyServerWireFbT& frame) {
    flatbuffers::FlatBufferBuilder fbb(256 + frame.bytes.size());
    auto offset = ff::compute::PtyServerWireFb::Pack(fbb, &frame);
    fbb.Finish(offset);
    const uint8_t* ptr = fbb.GetBufferPointer();
    return std::vector<uint8_t>(ptr, ptr + fbb.GetSize());
}

std::vector<uint8_t> encodeTelemetryFrame(const ff::compute::TelemetryWireFbT& frame) {
    flatbuffers::FlatBufferBuilder fbb(256);
    auto offset = ff::compute::TelemetryWireFb::Pack(fbb, &frame);
    fbb.Finish(offset);
    const uint8_t* ptr = fbb.GetBufferPointer();
    return std::vector<uint8_t>(ptr, ptr + fbb.GetSize());
}

}
