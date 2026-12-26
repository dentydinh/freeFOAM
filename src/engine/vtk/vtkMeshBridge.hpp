#pragma once

#include "ffExport.hpp"

#include <array>
#include <atomic>
#include <chrono>
#include <cstdint>
#include <memory>
#include <shared_mutex>
#include <string>
#include <thread>
#include <vector>

namespace ff {

struct MeshPatchStats {
    std::string name;
    std::string patchType;
    uint64_t nFaces = 0;
    double areaM2 = 0.0;
};

struct MeshLoadStats {
    bool loaded = false;
    bool decomposed = false;
    int processorCount = 0;
    uint64_t numCells = 0;
    uint64_t numPoints = 0;
    uint64_t numFaces = 0;
    std::string format;
    std::string sourcePath;
    std::vector<std::string> patches;
    std::vector<MeshPatchStats> patchDetails;
    std::array<float, 3> bboxMin = {0.0f, 0.0f, 0.0f};
    std::array<float, 3> bboxMax = {0.0f, 0.0f, 0.0f};
};

struct QualityStats {
    std::string metric;
    double minVal = 0.0;
    double maxVal = 0.0;
    double avgVal = 0.0;
    uint64_t badCells = 0;
    uint64_t totalCells = 0;
    std::array<uint64_t, 10> histogram = {};
};

struct SectionPlaneInput {
    std::array<double, 3> origin = {0.0, 0.0, 0.0};
    std::array<double, 3> normal = {0.0, 0.0, 1.0};
    bool flip = false;
};

class VtkMeshSession {
public:
    FF_VTK_API VtkMeshSession(int initialThreads, int maxThreads, int idleUnloadMinutes);
    FF_VTK_API ~VtkMeshSession();

    VtkMeshSession(const VtkMeshSession&) = delete;
    VtkMeshSession& operator=(const VtkMeshSession&) = delete;

    FF_VTK_API static bool isVtkEnabled();
    FF_VTK_API static bool hasParallelOpenfoam();

    FF_VTK_API int setThreads(int requested);
    FF_VTK_API int currentThreads() const;
    FF_VTK_API int maxThreads() const;
    FF_VTK_API void setIdleUnloadMinutes(int minutes);
    FF_VTK_API int idleUnloadMinutes() const;

    FF_VTK_API MeshLoadStats stats() const;

    FF_VTK_API bool loadMesh(
        const std::string& path,
        const std::string& caseType,
        std::vector<uint8_t>& outCadm,
        MeshLoadStats& outStats,
        std::string& err
    );

    FF_VTK_API bool planarSlice(
        const std::vector<SectionPlaneInput>& planes,
        uint64_t gen,
        bool lod,
        const std::string& scalarName,
        std::vector<uint8_t>& outCadm,
        bool& skippedStale,
        std::string& err
    );

    FF_VTK_API bool crinkleSlice(
        const std::vector<SectionPlaneInput>& planes,
        uint64_t gen,
        std::vector<uint8_t>& outCadm,
        bool& skippedStale,
        std::string& err
    );

    FF_VTK_API bool computeQuality(
        const std::string& metric,
        double threshold,
        std::vector<uint8_t>& outCadm,
        QualityStats& outQstats,
        std::string& err
    );


    FF_VTK_API void unload();

private:
    struct Impl;
    std::unique_ptr<Impl> impl_;
    mutable std::shared_mutex mu_;
    std::atomic<int> threads_{4};
    int maxThreads_{0};
    std::atomic<int> idleUnloadMinutes_{30};
    std::atomic<uint64_t> latestSliceGen_{0};
    std::atomic<int64_t> lastAccessEpoch_{0};
    std::atomic<bool> stopWatchdog_{false};
    std::thread watchdog_;

    void touchAccess();
    void watchdogLoop();
};

}
