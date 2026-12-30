#include "mesherDictWriter.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iomanip>
#include <map>
#include <sstream>
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace ff::compute {

namespace fs = std::filesystem;

namespace {

std::map<std::string, std::string> buildExtraMap(const std::vector<std::unique_ptr<KeyValueFbT>>& extra) {
    std::map<std::string, std::string> m;
    for (const auto& kv : extra) {
        if (kv && !kv->key.empty()) {
            m[kv->key] = kv->value;
        }
    }
    return m;
}

std::string getStr(const std::map<std::string, std::string>& m, const char* k, const std::string& def) {
    auto it = m.find(k);
    return (it != m.end() && !it->second.empty()) ? it->second : def;
}

bool getBool(const std::map<std::string, std::string>& m, const char* k, bool def) {
    auto it = m.find(k);
    if (it == m.end() || it->second.empty()) return def;
    const std::string& v = it->second;
    return v == "1" || v == "true" || v == "True" || v == "yes";
}

int getInt(const std::map<std::string, std::string>& m, const char* k, int def) {
    auto it = m.find(k);
    if (it == m.end() || it->second.empty()) return def;
    return std::atoi(it->second.c_str());
}

double getDbl(const std::map<std::string, std::string>& m, const char* k, double def) {
    auto it = m.find(k);
    if (it == m.end() || it->second.empty()) return def;
    return std::atof(it->second.c_str());
}

std::vector<std::string> splitChar(const std::string& s, char sep) {
    std::vector<std::string> out;
    size_t start = 0;
    while (start <= s.size()) {
        const size_t pos = s.find(sep, start);
        if (pos == std::string::npos) {
            out.push_back(s.substr(start));
            break;
        }
        out.push_back(s.substr(start, pos - start));
        start = pos + 1;
    }
    return out;
}

std::string stemOfFile(const std::string& fname) {
    const fs::path p(fname);
    const std::string s = p.stem().string();
    return s.empty() ? "geometry" : s;
}

std::string sanitizeIdent(const std::string& raw) {
    std::string out;
    out.reserve(raw.size());
    for (unsigned char c : raw) {
        if (std::isalnum(c) || c == '_' || c == '-') {
            out.push_back(static_cast<char>(c));
        } else if (out.empty() || out.back() != '_') {
            out.push_back('_');
        }
    }
    while (!out.empty() && out.front() == '_') out.erase(out.begin());
    while (!out.empty() && out.back() == '_') out.pop_back();
    return out.empty() ? "region" : out;
}

void autoFactorTriplet(uint32_t n, uint32_t& nx, uint32_t& ny, uint32_t& nz) {
    nx = n;
    ny = 1;
    nz = 1;
    uint32_t bestScore = n + 2;
    for (uint32_t a = 1; a * a * a <= n; ++a) {
        if (n % a != 0) continue;
        const uint32_t rem = n / a;
        for (uint32_t b = a; b * b <= rem; ++b) {
            if (rem % b != 0) continue;
            const uint32_t c = rem / b;
            const uint32_t score = a + b + c;
            if (score < bestScore) {
                bestScore = score;
                nx = c;
                ny = b;
                nz = a;
            }
        }
    }
}

std::string makeSurfaceFeatureExtractDict(
    const std::vector<std::string>& stlNames,
    double featureAngleDeg
) {
    std::ostringstream oss;
    oss << std::setprecision(6)
        << makeFoamHeader("dictionary", "surfaceFeatureExtractDict", "system");
    for (const auto& stl : stlNames) {
        if (stl.empty()) continue;
        oss << stl << "\n{\n"
            << "    extractionMethod    extractFromSurface;\n"
            << "    extractFromSurfaceCoeffs\n    {\n"
            << "        includedAngle   " << featureAngleDeg << ";\n"
            << "    }\n"
            << "    subsetFeatures\n    {\n"
            << "        nonManifoldEdges    no;\n"
            << "        openEdges           yes;\n"
            << "    }\n"
            << "    writeObj            yes;\n"
            << "}\n\n";
    }
    return oss.str();
}

std::string makeSurfaceFeaturesDict(
    const std::vector<std::string>& stlNames,
    double featureAngleDeg
) {
    std::ostringstream oss;
    oss << std::setprecision(6)
        << makeFoamHeader("dictionary", "surfaceFeaturesDict", "system")
        << "surfaces\n(\n";
    for (const auto& stl : stlNames) {
        if (!stl.empty()) oss << "    \"" << stl << "\"\n";
    }
    oss << ");\n\n"
        << "includedAngle   " << featureAngleDeg << ";\n"
        << "subsetFeatures\n{\n"
        << "    nonManifoldEdges    no;\n"
        << "    openEdges           yes;\n"
        << "}\n";
    return oss.str();
}

std::string makeSnappyHexMeshDict(
    const CaseMesherSpecFbT& spec,
    const std::map<std::string, std::string>& ex
) {
    const bool doCast = getBool(ex, "doCastellated", true);
    const bool doSnap = getBool(ex, "doSnap", true);
    const bool doLayers = getBool(ex, "doLayers", spec.nSurfaceLayers > 0);
    const bool extractFeat = getBool(ex, "extractFeatures", true);
    const int minLvl = std::max(0, getInt(ex, "minRefinementLevel", 1));
    const int maxLvl = std::max(minLvl, getInt(ex, "maxRefinementLevel", 2));
    const int maxLocal = std::max(10000, getInt(ex, "maxLocalCells", 1000000));
    const int maxGlobal = std::max(maxLocal, getInt(ex, "maxGlobalCells", 10000000));
    const int minRefCells = std::max(0, getInt(ex, "minRefinementCells", 10));
    const double maxUnbal = getDbl(ex, "maxLoadUnbalance", 0.10);
    const int nBetween = std::max(1, getInt(ex, "nCellsBetweenLevels", 3));
    const double resolveAng = getDbl(ex, "resolveFeatureAngleDeg", 30.0);
    const bool allowFree = getBool(ex, "allowFreeStandingZoneFaces", true);
    const std::string gapMode = getStr(ex, "gapMode", "none");
    const int gapCells = std::max(1, getInt(ex, "gapCells", 4));
    const int gapMaxLevel = std::max(maxLvl, getInt(ex, "gapMaxLevel", maxLvl + 2));

    const int nSmoothPatch = std::max(1, getInt(ex, "nSmoothPatch", 3));
    const double snapTol = getDbl(ex, "snapTolerance", 2.0);
    const int nSolveIter = std::max(1, getInt(ex, "nSolveIter", 30));
    const int nRelaxIter = std::max(1, getInt(ex, "nRelaxIter", 5));
    const int nFeatSnap = std::max(0, getInt(ex, "nFeatureSnapIter", 10));
    const bool implicitSnap = getBool(ex, "implicitFeatureSnap", false);
    const bool explicitSnap = getBool(ex, "explicitFeatureSnap", true);
    const bool multiRegSnap = getBool(ex, "multiRegionFeatureSnap", true);
    const bool avoidDiag = getBool(ex, "avoidDiagonal", true);
    const bool strictRegSnap = getBool(ex, "strictRegionSnap", true);
    const int explicitFeatLvl = std::max(0, getInt(ex, "featureEdgeLevel", 0));

    const bool relSizes = getBool(ex, "relativeSizes", true);
    const std::string thickModel = getStr(ex, "layerThicknessModel", "final");
    const double expRatio = getDbl(ex, "expansionRatio", 1.2);
    const double finalThick = getDbl(ex, "finalLayerThickness", 0.3);
    const double firstThick = getDbl(ex, "firstLayerThicknessM", 0.001);
    const double minThick = getDbl(ex, "minThickness", 0.1);
    const int nGrow = std::max(0, getInt(ex, "nGrow", 0));
    const double layFeatAng = getDbl(ex, "layerFeatureAngleDeg", 60.0);
    const double slipFeatAng = getDbl(ex, "slipFeatureAngleDeg", 30.0);
    const int nSmoothSurfN = std::max(0, getInt(ex, "nSmoothSurfaceNormals", 1));
    const int nSmoothN = std::max(0, getInt(ex, "nSmoothNormals", 3));
    const int nSmoothT = std::max(0, getInt(ex, "nSmoothThickness", 10));
    const double maxFaceT = getDbl(ex, "maxFaceThicknessRatio", 0.5);
    const double maxMedialT = getDbl(ex, "maxThicknessToMedialRatio", 0.3);
    const double minMedialAng = getDbl(ex, "minMedialAxisAngle", 90.0);
    const int nBufNoExt = std::max(0, getInt(ex, "nBufferCellsNoExtrude", 0));
    const int nLayerIter = std::max(1, getInt(ex, "nLayerIter", 50));
    const int nRelaxedIter = std::max(0, getInt(ex, "nRelaxedIter", 20));

    const double maxNonOrtho = getDbl(ex, "maxNonOrtho", 65.0);
    const double relaxedNonOrtho = getDbl(ex, "relaxedMaxNonOrtho", 75.0);
    const double maxBndSkew = getDbl(ex, "maxBoundarySkewness", 20.0);
    const double relaxedBndSkew = getDbl(ex, "relaxedBoundarySkewness", 8.0);
    const double maxIntSkew = getDbl(ex, "maxInternalSkewness", 4.0);
    const double maxConcave = getDbl(ex, "maxConcave", 80.0);
    const double minVol = getDbl(ex, "minVol", 1e-13);
    const double minDet = getDbl(ex, "minDeterminant", 0.001);
    const double minFaceW = getDbl(ex, "minFaceWeight", 0.05);

    const double lx = spec.locationInMesh.size() > 0 ? spec.locationInMesh[0] : 0.0;
    const double ly = spec.locationInMesh.size() > 1 ? spec.locationInMesh[1] : 0.0;
    const double lz = spec.locationInMesh.size() > 2 ? spec.locationInMesh[2] : 0.0;

    const std::string primaryStl = spec.stlNames.empty() ? "geometry.stl" : spec.stlNames.front();
    const std::string primaryStem = stemOfFile(primaryStl);

    struct PatchRefRow {
        std::string name;
        int minL = 1;
        int maxL = 2;
        bool layersOn = false;
        int nLayers = 0;
        std::string patchType = "wall";
        std::string surfRole = "boundary";
        std::string amiNbr;
    };
    std::vector<PatchRefRow> patchRows;
    int patchMaxLvl = -1;
    const int patchCount = std::max(0, getInt(ex, "patchRefCount", 0));
    for (int i = 0; i < patchCount; ++i) {
        const std::string raw = getStr(ex, ("patchRef_" + std::to_string(i)).c_str(), "");
        const auto parts = splitChar(raw, '|');
        if (parts.size() >= 6 && !parts[0].empty()) {
            PatchRefRow r;
            r.name = parts[0];
            r.minL = std::max(0, std::atoi(parts[1].c_str()));
            r.maxL = std::max(r.minL, std::atoi(parts[2].c_str()));
            r.layersOn = (parts[3] == "1");
            r.nLayers = std::max(0, std::atoi(parts[4].c_str()));
            r.patchType = parts[5].empty() ? "wall" : parts[5];
            if (parts.size() >= 8) r.surfRole = parts[7];
            if (parts.size() >= 9) r.amiNbr = parts[8];
            patchMaxLvl = std::max(patchMaxLvl, r.maxL);
            patchRows.push_back(std::move(r));
        }
    }
    const int featMaxLvl = (explicitFeatLvl > 0)
        ? explicitFeatLvl
        : ((patchMaxLvl >= 0) ? patchMaxLvl : maxLvl);

    struct BoxRow {
        std::string name;
        std::string shape;
        std::string mode;
        int level = 1;
        double minPt[3] = {0, 0, 0};
        double maxPt[3] = {1, 1, 1};
        double radius = 0.1;
        double dist = 0.05;
        std::string zoneRole = "refinement";
    };
    std::vector<BoxRow> boxes;
    const int boxCount = std::max(0, getInt(ex, "refBoxCount", 0));
    for (int i = 0; i < boxCount; ++i) {
        const std::string raw = getStr(ex, ("refBox_" + std::to_string(i)).c_str(), "");
        const auto parts = splitChar(raw, '|');
        if (parts.size() >= 12 && !parts[0].empty()) {
            BoxRow b;
            b.name = sanitizeIdent(parts[0]);
            b.shape = parts[1];
            b.mode = parts[2].empty() ? "inside" : parts[2];
            b.level = std::max(0, std::atoi(parts[3].c_str()));
            b.minPt[0] = std::atof(parts[4].c_str());
            b.minPt[1] = std::atof(parts[5].c_str());
            b.minPt[2] = std::atof(parts[6].c_str());
            b.maxPt[0] = std::atof(parts[7].c_str());
            b.maxPt[1] = std::atof(parts[8].c_str());
            b.maxPt[2] = std::atof(parts[9].c_str());
            b.radius = std::atof(parts[10].c_str());
            b.dist = std::atof(parts[11].c_str());
            if (parts.size() >= 13 && !parts[12].empty()) b.zoneRole = parts[12];
            boxes.push_back(std::move(b));
        }
    }

    struct ExtraRegionRow {
        std::string zoneName;
        double pt[3] = {0, 0, 0};
    };
    std::vector<ExtraRegionRow> extraRegions;
    const int regCount = std::max(0, getInt(ex, "extraRegionCount", 0));
    for (int i = 0; i < regCount; ++i) {
        const std::string raw = getStr(ex, ("extraRegion_" + std::to_string(i)).c_str(), "");
        const auto parts = splitChar(raw, '|');
        if (parts.size() >= 4 && !parts[0].empty()) {
            ExtraRegionRow r;
            r.zoneName = sanitizeIdent(parts[0]);
            r.pt[0] = std::atof(parts[1].c_str());
            r.pt[1] = std::atof(parts[2].c_str());
            r.pt[2] = std::atof(parts[3].c_str());
            extraRegions.push_back(std::move(r));
        }
    }

    std::ostringstream oss;
    oss << std::setprecision(8)
        << makeFoamHeader("dictionary", "snappyHexMeshDict", "system")
        << "castellatedMesh " << (doCast ? "true" : "false") << ";\n"
        << "snap            " << (doSnap ? "true" : "false") << ";\n"
        << "addLayers       " << (doLayers ? "true" : "false") << ";\n\n"
        << "geometry\n{\n";

    for (const auto& stl : spec.stlNames) {
        if (stl.empty()) continue;
        const std::string st = stemOfFile(stl);
        oss << "    " << stl << "\n    {\n"
            << "        type triSurfaceMesh;\n"
            << "        name " << st << ";\n";
        if (stl == primaryStl && !patchRows.empty()) {
            oss << "        regions\n        {\n";
            for (const auto& pr : patchRows) {
                oss << "            " << pr.name << " { name " << pr.name << "; }\n";
            }
            oss << "        }\n";
        }
        oss << "    }\n";
    }
    for (const auto& b : boxes) {
        oss << "    " << b.name << "\n    {\n";
        if (b.shape == "sphere") {
            oss << "        type searchableSphere;\n"
                << "        centre (" << b.minPt[0] << " " << b.minPt[1] << " " << b.minPt[2] << ");\n"
                << "        radius " << std::max(1e-5, b.radius) << ";\n";
        } else if (b.shape == "cylinder") {
            oss << "        type searchableCylinder;\n"
                << "        point1 (" << b.minPt[0] << " " << b.minPt[1] << " " << b.minPt[2] << ");\n"
                << "        point2 (" << b.maxPt[0] << " " << b.maxPt[1] << " " << b.maxPt[2] << ");\n"
                << "        radius " << std::max(1e-5, b.radius) << ";\n";
        } else {
            oss << "        type searchableBox;\n"
                << "        min (" << b.minPt[0] << " " << b.minPt[1] << " " << b.minPt[2] << ");\n"
                << "        max (" << b.maxPt[0] << " " << b.maxPt[1] << " " << b.maxPt[2] << ");\n";
        }
        oss << "    }\n";
    }
    oss << "};\n\n";

    oss << "castellatedMeshControls\n{\n"
        << "    maxLocalCells " << maxLocal << ";\n"
        << "    maxGlobalCells " << maxGlobal << ";\n"
        << "    minRefinementCells " << minRefCells << ";\n"
        << "    maxLoadUnbalance " << maxUnbal << ";\n"
        << "    nCellsBetweenLevels " << nBetween << ";\n\n"
        << "    features\n    (\n";
    if (extractFeat) {
        for (const auto& stl : spec.stlNames) {
            if (stl.empty()) continue;
            oss << "        {\n"
                << "            file \"" << stemOfFile(stl) << ".eMesh\";\n"
                << "            level " << featMaxLvl << ";\n"
                << "        }\n";
        }
    }
    oss << "    );\n\n"
        << "    refinementSurfaces\n    {\n";
    for (const auto& stl : spec.stlNames) {
        if (stl.empty()) continue;
        const std::string st = stemOfFile(stl);
        oss << "        " << st << "\n        {\n"
            << "            level (" << minLvl << " " << maxLvl << ");\n";
        if (gapMode != "none") {
            oss << "            gapLevel (" << gapCells << " " << maxLvl << " " << gapMaxLevel << ");\n"
                << "            gapMode " << gapMode << ";\n";
        }
        if (stl == primaryStl && !patchRows.empty()) {
            oss << "            regions\n            {\n";
            for (const auto& pr : patchRows) {
                oss << "                " << pr.name << "\n                {\n"
                    << "                    level (" << pr.minL << " " << pr.maxL << ");\n";
                if (pr.surfRole == "baffle") {
                    oss << "                    faceZone " << pr.name << "Faces;\n"
                        << "                    faceType baffle;\n"
                        << "                    patchInfo { type wall; }\n";
                } else if (pr.surfRole == "faceZone") {
                    oss << "                    faceZone " << pr.name << "Faces;\n"
                        << "                    faceType internal;\n";
                } else if (pr.surfRole == "cyclicAmi") {
                    oss << "                    faceZone " << pr.name << "Faces;\n"
                        << "                    faceType boundary;\n"
                        << "                    patchInfo { type cyclicAMI; neighbourPatch "
                        << (pr.amiNbr.empty() ? (pr.name + "_nbr") : pr.amiNbr) << "; }\n";
                } else {
                    const std::string snapPatchType =
                        (pr.patchType == "wall" || pr.patchType == "patch" ||
                         pr.patchType == "symmetry" || pr.patchType == "symmetryPlane" ||
                         pr.patchType == "empty" || pr.patchType == "wedge" ||
                         pr.patchType == "cyclic" || pr.patchType == "cyclicAMI")
                            ? pr.patchType
                            : "patch";
                    oss << "                    patchInfo { type " << snapPatchType << "; }\n";
                }
                oss << "                }\n";
            }
            oss << "            }\n";
        }
        oss << "        }\n";
    }
    oss << "    }\n\n"
        << "    resolveFeatureAngle " << resolveAng << ";\n\n"
        << "    refinementRegions\n    {\n";
    for (const auto& b : boxes) {
        oss << "        " << b.name << "\n        {\n"
            << "            mode " << b.mode << ";\n";
        if (b.mode == "distance") {
            oss << "            levels ((" << std::max(1e-5, b.dist) << " " << b.level << "));\n";
        } else {
            oss << "            levels ((1e15 " << b.level << "));\n";
        }
        if (b.zoneRole == "cellZone") {
            oss << "            cellZone " << b.name << ";\n"
                << "            cellZoneInside inside;\n";
        }
        oss << "        }\n";
    }
    oss << "    }\n\n";

    if (!extraRegions.empty()) {
        oss << "    locationsInMesh\n    (\n"
            << "        ((" << lx << " " << ly << " " << lz << ") fluid)\n";
        for (const auto& r : extraRegions) {
            oss << "        ((" << r.pt[0] << " " << r.pt[1] << " " << r.pt[2] << ") " << r.zoneName << ")\n";
        }
        oss << "    );\n";
    } else {
        oss << "    locationInMesh (" << lx << " " << ly << " " << lz << ");\n";
    }
    oss << "    allowFreeStandingZoneFaces " << (allowFree ? "true" : "false") << ";\n"
        << "}\n\n";

    oss << "snapControls\n{\n"
        << "    nSmoothPatch " << nSmoothPatch << ";\n"
        << "    tolerance " << snapTol << ";\n"
        << "    nSolveIter " << nSolveIter << ";\n"
        << "    nRelaxIter " << nRelaxIter << ";\n"
        << "    nFeatureSnapIter " << nFeatSnap << ";\n"
        << "    implicitFeatureSnap " << (implicitSnap ? "true" : "false") << ";\n"
        << "    explicitFeatureSnap " << ((explicitSnap && extractFeat) ? "true" : "false") << ";\n"
        << "    multiRegionFeatureSnap " << (multiRegSnap ? "true" : "false") << ";\n"
        << "    avoidDiagonal " << (avoidDiag ? "true" : "false") << ";\n"
        << "    strictRegionSnap " << (strictRegSnap ? "true" : "false") << ";\n"
        << "}\n\n";

    oss << "addLayersControls\n{\n"
        << "    relativeSizes " << (relSizes ? "true" : "false") << ";\n"
        << "    layers\n    {\n";
    bool anyExplicitLayer = false;
    for (const auto& pr : patchRows) {
        if (pr.layersOn && pr.nLayers > 0) {
            oss << "        \"" << pr.name << "\" { nSurfaceLayers " << pr.nLayers << "; }\n";
            anyExplicitLayer = true;
        }
    }
    if (!anyExplicitLayer && spec.nSurfaceLayers > 0) {
        oss << "        \"" << primaryStem << ".*\" { nSurfaceLayers " << spec.nSurfaceLayers << "; }\n";
    }
    oss << "    }\n"
        << "    expansionRatio " << expRatio << ";\n";
    if (thickModel == "first") {
        oss << "    firstLayerThickness " << firstThick << ";\n";
    } else {
        oss << "    finalLayerThickness " << finalThick << ";\n";
    }
    oss << "    minThickness " << minThick << ";\n"
        << "    nGrow " << nGrow << ";\n"
        << "    featureAngle " << layFeatAng << ";\n"
        << "    slipFeatureAngle " << slipFeatAng << ";\n"
        << "    nRelaxIter " << nRelaxIter << ";\n"
        << "    nSmoothSurfaceNormals " << nSmoothSurfN << ";\n"
        << "    nSmoothNormals " << nSmoothN << ";\n"
        << "    nSmoothThickness " << nSmoothT << ";\n"
        << "    maxFaceThicknessRatio " << maxFaceT << ";\n"
        << "    maxThicknessToMedialRatio " << maxMedialT << ";\n"
        << "    minMedialAxisAngle " << minMedialAng << ";\n"
        << "    nBufferCellsNoExtrude " << nBufNoExt << ";\n"
        << "    nLayerIter " << nLayerIter << ";\n"
        << "    nRelaxedIter " << nRelaxedIter << ";\n"
        << "}\n\n";

    oss << "meshQualityControls\n{\n"
        << "    maxNonOrtho " << maxNonOrtho << ";\n"
        << "    maxBoundarySkewness " << maxBndSkew << ";\n"
        << "    maxInternalSkewness " << maxIntSkew << ";\n"
        << "    maxConcave " << maxConcave << ";\n"
        << "    minVol " << std::scientific << minVol << std::defaultfloat << ";\n"
        << "    minTetQuality 1e-15;\n"
        << "    minArea -1;\n"
        << "    minTwist 0.02;\n"
        << "    minDeterminant " << minDet << ";\n"
        << "    minFaceWeight " << minFaceW << ";\n"
        << "    minVolRatio 0.01;\n"
        << "    minTriangleTwist -1;\n"
        << "    nSmoothScale 4;\n"
        << "    errorReduction 0.75;\n"
        << "    relaxed\n    {\n"
        << "        maxNonOrtho " << relaxedNonOrtho << ";\n"
        << ((relaxedBndSkew > maxBndSkew) ? ("        maxBoundarySkewness " + std::to_string(relaxedBndSkew) + ";\n") : std::string())
        << "    }\n"
        << "}\n\n"
        << "mergeTolerance 1e-6;\n";

    return oss.str();
}

std::string makeChangeDictionaryDict(const std::map<std::string, std::string>& ex) {
    std::vector<std::pair<std::string, std::string>> entries;
    const int patchCount = std::max(0, getInt(ex, "patchRefCount", 0));
    for (int i = 0; i < patchCount; ++i) {
        const std::string raw = getStr(ex, ("patchRef_" + std::to_string(i)).c_str(), "");
        const auto parts = splitChar(raw, '|');
        if (parts.size() >= 6 && !parts[0].empty()) {
            const std::string& ptype = parts[5];
            if (ptype == "symmetry" || ptype == "symmetryPlane" || ptype == "empty" || ptype == "wedge") {
                entries.emplace_back(parts[0], ptype);
            }
        }
    }
    if (entries.empty()) return {};
    std::ostringstream oss;
    oss << makeFoamHeader("dictionary", "changeDictionaryDict", "system")
        << "boundary\n{\n";
    for (const auto& kv : entries) {
        oss << "    " << kv.first << "\n    {\n"
            << "        type " << kv.second << ";\n"
            << "        inGroups 1(" << kv.second << ");\n"
            << "    }\n";
    }
    oss << "}\n";
    return oss.str();
}

std::string makeExtrudeMeshDict(const std::map<std::string, std::string>& ex) {
    const std::string mode = getStr(ex, "extrude2DMode", "none");
    const std::string srcPatch = getStr(ex, "extrudeSourcePatch", "zMin");
    const std::string expPatch = getStr(ex, "extrudeExposedPatch", "zMax");
    const double thick = std::max(1e-5, getDbl(ex, "extrudeThicknessM", 0.01));
    const double wedgeAng = std::max(0.1, getDbl(ex, "extrudeWedgeAngleDeg", 5.0));
    const double ax = getDbl(ex, "extrudeAxisPtX", 0.0);
    const double ay = getDbl(ex, "extrudeAxisPtY", 0.0);
    const double az = getDbl(ex, "extrudeAxisPtZ", 0.0);
    const double dx = getDbl(ex, "extrudeAxisDirX", 1.0);
    const double dy = getDbl(ex, "extrudeAxisDirY", 0.0);
    const double dz = getDbl(ex, "extrudeAxisDirZ", 0.0);

    std::ostringstream oss;
    oss << std::setprecision(8)
        << makeFoamHeader("dictionary", "extrudeMeshDict", "system")
        << "constructFrom patch;\n"
        << "sourceCase \".\";\n"
        << "sourcePatches (" << srcPatch << ");\n"
        << "exposedPatchName " << expPatch << ";\n"
        << "flipNormals false;\n";
    if (mode == "wedge") {
        oss << "extrudeModel wedge;\n"
            << "nLayers 1;\n"
            << "expansionRatio 1.0;\n"
            << "sectorCoeffs\n{\n"
            << "    point (" << ax << " " << ay << " " << az << ");\n"
            << "    axis (" << dx << " " << dy << " " << dz << ");\n"
            << "    angle " << wedgeAng << ";\n"
            << "}\n";
    } else {
        oss << "extrudeModel linearNormal;\n"
            << "nLayers 1;\n"
            << "expansionRatio 1.0;\n"
            << "linearNormalCoeffs\n{\n"
            << "    thickness " << thick << ";\n"
            << "}\n";
    }
    oss << "mergeFaces false;\n";
    return oss.str();
}

std::string makeCfMeshDict(
    const CaseMesherSpecFbT& spec,
    const std::map<std::string, std::string>& ex,
    std::string& outTopoSetDict
) {
    const std::string stl = spec.stlNames.empty() ? "geometry.stl" : spec.stlNames.front();
    const bool cfFeat = getBool(ex, "cfExtractFeatures", true);
    const bool extBox = getStr(ex, "cfDomainMode", "internal") == "externalBox";
    auto stripDoubleCadExt = [](std::string s) {
        for (const char* ext : {".igs", ".iges", ".stp", ".step", ".brep", ".obj", ".IGS", ".IGES", ".STP", ".STEP"}) {
            const size_t el = std::strlen(ext);
            if (s.size() > el && s.compare(s.size() - el, el, ext) == 0) {
                s.resize(s.size() - el);
                break;
            }
        }
        return s;
    };
    const std::string baseStem = stripDoubleCadExt(stemOfFile(stl));
    const std::string activeStem = extBox ? (baseStem + "_box") : baseStem;
    const std::string surfFile = cfFeat ? (activeStem + ".fms") : (extBox ? (activeStem + ".stl") : stl);
    const double maxCell = std::max(1e-5, spec.cellSize);
    const double bndCell = getDbl(ex, "cfBoundaryCellSizeM", 0.0);
    const double bndThick = getDbl(ex, "cfBoundaryRefinementThicknessM", 0.0);
    const double minCell = getDbl(ex, "cfMinCellSizeM", 0.0);
    const bool doLayers = getBool(ex, "cfDoLayers", spec.nSurfaceLayers > 0);
    const double ratio = getDbl(ex, "cfThicknessRatio", 1.2);
    const double firstH = getDbl(ex, "cfFirstLayerThicknessM", 0.001);
    const bool keepBnd = getBool(ex, "cfKeepCellsIntersectingBoundary", false);
    const bool glued = getBool(ex, "cfCheckForGluedMesh", false);
    const bool allowDisc = getBool(ex, "cfAllowDiscontinuity", false);
    const bool untangle = getBool(ex, "cfUntangleLayers", true);
    const std::string stopAfter = getStr(ex, "cfStopAfter", "none");

    std::ostringstream oss;
    oss << std::setprecision(8)
        << makeFoamHeader("dictionary", "meshDict", "system")
        << "surfaceFile \"constant/triSurface/" << surfFile << "\";\n"
        << "maxCellSize " << maxCell << ";\n";
    if (bndCell > 0.0) oss << "boundaryCellSize " << bndCell << ";\n";
    if (bndThick > 0.0) oss << "boundaryCellSizeRefinementThickness " << bndThick << ";\n";
    if (minCell > 0.0) oss << "minCellSize " << minCell << ";\n";
    oss << "keepCellsIntersectingBoundary " << (keepBnd ? 1 : 0) << ";\n";
    if (glued) oss << "checkForGluedMesh 1;\n";
    if (stopAfter != "none") {
        oss << "workflowControls\n{\n    stopAfter " << stopAfter << ";\n}\n";
    }

    const int patchCount = std::max(0, getInt(ex, "patchRefCount", 0));
    std::ostringstream locRef, patchLayers, keepPatches, removePatches, renamePatches;
    locRef << std::setprecision(9);
    patchLayers << std::setprecision(9);
    bool hasLocRef = false, hasPatchLayers = false, hasKeep = false, hasRemove = false, hasRenamePatches = false;
    for (int i = 0; i < patchCount; ++i) {
        const std::string raw = getStr(ex, ("patchRef_" + std::to_string(i)).c_str(), "");
        const auto parts = splitChar(raw, '|');
        if (parts.size() >= 7 && !parts[0].empty()) {
            const double pCell = std::atof(parts[6].c_str());
            const double pThick = parts.size() >= 10 ? std::atof(parts[9].c_str()) : 0.0;
            const double pRatio = parts.size() >= 11 ? std::atof(parts[10].c_str()) : 0.0;
            const double pFirst = parts.size() >= 12 ? std::atof(parts[11].c_str()) : 0.0;
            const std::string pRet = parts.size() >= 13 ? parts[12] : "auto";
            if (pCell > 0.0) {
                locRef << "    \"" << parts[0] << "\"\n    {\n        cellSize " << pCell << ";\n";
                if (pThick > 0.0) locRef << "        refinementThickness " << pThick << ";\n";
                locRef << "    }\n";
                hasLocRef = true;
            }
            if (parts[3] == "1" && std::atoi(parts[4].c_str()) > 0) {
                const double effFirst = (pFirst > 0.0 ? pFirst : firstH);
                patchLayers << "        \"" << parts[0] << "\"\n        {\n"
                            << "            nLayers " << std::atoi(parts[4].c_str()) << ";\n"
                            << "            thicknessRatio " << (pRatio > 0.0 ? pRatio : ratio) << ";\n";
                if (effFirst > 0.0) {
                    patchLayers << "            maxFirstLayerThickness " << effFirst << ";\n";
                }
                if (allowDisc) patchLayers << "            allowDiscontinuity 1;\n";
                patchLayers << "        }\n";
                hasPatchLayers = true;
            }
            const std::string pType = parts[5].empty() ? "patch" : parts[5];
            const std::string validCfType =
                (pType == "wall" || pType == "patch" || pType == "symmetry" ||
                 pType == "symmetryPlane" || pType == "empty" || pType == "wedge")
                    ? pType
                    : "patch";
            renamePatches << "        " << parts[0] << " { newName " << parts[0] << "; type " << validCfType << "; }\n";
            hasRenamePatches = true;
            if (pRet == "keep") {
                keepPatches << "    \"" << parts[0] << "\" { keepCells 1; }\n";
                hasKeep = true;
            } else if (pRet == "remove") {
                removePatches << "    \"" << parts[0] << "\" { keepCells 0; }\n";
                hasRemove = true;
            }
        }
    }
    if (hasLocRef) oss << "\nlocalRefinement\n{\n" << locRef.str() << "}\n";
    if (hasKeep) oss << "\nkeepCellsIntersectingPatches\n{\n" << keepPatches.str() << "}\n";
    if (hasRemove) oss << "\nremoveCellsIntersectingPatches\n{\n" << removePatches.str() << "}\n";

    const int cfObjCount = std::max(0, getInt(ex, "cfObjCount", 0));
    std::ostringstream objRef, anisoRef, topoActions; objRef << std::setprecision(9); anisoRef << std::setprecision(9);
    bool hasObjRef = false, hasAniso = false, hasTopo = false;
    for (int i = 0; i < cfObjCount; ++i) {
        const std::string raw = getStr(ex, ("cfObj_" + std::to_string(i)).c_str(), "");
        const auto p = splitChar(raw, '|');
        if (p.size() < 22 || p[0].empty()) continue;
        const std::string name = sanitizeIdent(p[0]);
        const std::string kind = p[1];
        const double cs = std::max(1e-5, std::atof(p[2].c_str()));
        const double p0[3] = {std::atof(p[3].c_str()), std::atof(p[4].c_str()), std::atof(p[5].c_str())};
        const double p1[3] = {std::atof(p[6].c_str()), std::atof(p[7].c_str()), std::atof(p[8].c_str())};
        const double r0 = std::max(1e-5, std::atof(p[9].c_str()));
        const double r1 = std::max(1e-5, std::atof(p[10].c_str()));
        const double r0i = std::max(0.0, std::atof(p[11].c_str()));
        const double r1i = std::max(0.0, std::atof(p[12].c_str()));
        const double len[3] = {std::max(1e-5, std::atof(p[13].c_str())), std::max(1e-5, std::atof(p[14].c_str())), std::max(1e-5, std::atof(p[15].c_str()))};
        const bool aniso = (p[16] == "1");
        const double sc[3] = {std::atof(p[17].c_str()), std::atof(p[18].c_str()), std::atof(p[19].c_str())};
        const double rThick = std::atof(p[20].c_str());
        const std::string zRole = p[21];

        if (aniso && (kind == "box" || kind == "plane")) {
            anisoRef << "    " << name << "\n    {\n        type " << kind << ";\n";
            if (kind == "box") {
                anisoRef << "        centre (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                         << "        lengthX " << len[0] << ";\n        lengthY " << len[1] << ";\n        lengthZ " << len[2] << ";\n"
                         << "        scaleX " << sc[0] << ";\n        scaleY " << sc[1] << ";\n        scaleZ " << sc[2] << ";\n";
            } else {
                anisoRef << "        origin (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                         << "        normal (" << p1[0] << " " << p1[1] << " " << p1[2] << ");\n"
                         << "        scalingDistance " << std::max(1e-5, rThick) << ";\n"
                         << "        scalingFactor " << std::max(0.05, sc[0]) << ";\n";
            }
            anisoRef << "    }\n";
            hasAniso = true;
        } else {
            objRef << "    " << name << "\n    {\n        type " << kind << ";\n        cellSize " << cs << ";\n";
            if (kind == "box") {
                objRef << "        centre (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                       << "        lengthX " << len[0] << ";\n        lengthY " << len[1] << ";\n        lengthZ " << len[2] << ";\n";
            } else if (kind == "sphere") {
                objRef << "        centre (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                       << "        radius " << r0 << ";\n";
            } else if (kind == "cone") {
                objRef << "        p0 (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                       << "        p1 (" << p1[0] << " " << p1[1] << " " << p1[2] << ");\n"
                       << "        radius0 " << r0 << ";\n        radius1 " << r1 << ";\n";
            } else if (kind == "hollowCone") {
                objRef << "        p0 (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                       << "        p1 (" << p1[0] << " " << p1[1] << " " << p1[2] << ");\n"
                       << "        radius0_Outer " << r0 << ";\n        radius1_Outer " << r1 << ";\n"
                       << "        radius0_Inner " << r0i << ";\n        radius1_Inner " << r1i << ";\n";
            } else if (kind == "line") {
                objRef << "        p0 (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n"
                       << "        p1 (" << p1[0] << " " << p1[1] << " " << p1[2] << ");\n";
            }
            if (rThick > 0.0) objRef << "        refinementThickness " << rThick << ";\n";
            objRef << "    }\n";
            hasObjRef = true;
        }
        if (zRole == "cellZone" && (kind == "box" || kind == "sphere" || kind == "cone" || kind == "hollowCone")) {
            hasTopo = true;
            topoActions << "    {\n        name " << name << "Set;\n        type cellSet;\n        action new;\n";
            if (kind == "box") {
                topoActions << "        source boxToCell;\n        box ("
                            << (p0[0] - len[0] * 0.5) << " " << (p0[1] - len[1] * 0.5) << " " << (p0[2] - len[2] * 0.5) << ") ("
                            << (p0[0] + len[0] * 0.5) << " " << (p0[1] + len[1] * 0.5) << " " << (p0[2] + len[2] * 0.5) << ");\n";
            } else if (kind == "sphere") {
                topoActions << "        source sphereToCell;\n        origin (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n        radius " << r0 << ";\n";
            } else if (kind == "hollowCone") {
                topoActions << "        source cylinderToCell;\n        point1 (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n        point2 (" << p1[0] << " " << p1[1] << " " << p1[2] << ");\n        radius " << std::max(r0, r1) << ";\n        innerRadius " << std::max(r0i, r1i) << ";\n";
            } else {
                topoActions << "        source cylinderToCell;\n        point1 (" << p0[0] << " " << p0[1] << " " << p0[2] << ");\n        point2 (" << p1[0] << " " << p1[1] << " " << p1[2] << ");\n        radius " << std::max(r0, r1) << ";\n";
            }
            topoActions << "    }\n    {\n        name " << name << ";\n        type cellZoneSet;\n        action new;\n        source setToCellZone;\n        set " << name << "Set;\n    }\n";
        }
    }
    if (hasObjRef) oss << "\nobjectRefinements\n{\n" << objRef.str() << "}\n";
    if (hasAniso) oss << "\nanisotropicSources\n{\n" << anisoRef.str() << "}\n";
    if (hasTopo) {
        std::ostringstream ts;
        ts << std::setprecision(8) << makeFoamHeader("dictionary", "topoSetDict", "system")
           << "actions\n(\n" << topoActions.str() << ");\n";
        outTopoSetDict = ts.str();
    }

    const int fileRefCount = std::max(0, getInt(ex, "cfFileRefCount", 0));
    if (fileRefCount > 0) {
        std::ostringstream surfFileRef;
        std::ostringstream edgeFileRef;
        bool hasSurfFileRef = false;
        bool hasEdgeFileRef = false;
        for (int i = 0; i < fileRefCount; ++i) {
            const auto p = splitChar(getStr(ex, ("cfFileRef_" + std::to_string(i)).c_str(), ""), '|');
            if (p.size() >= 4 && !p[0].empty()) {
                const std::string kind = (p.size() >= 5 && p[4] == "edge") ? "edge" : "surface";
                const std::string& rawPath = p[1];
                const bool hasPrefix = rawPath.rfind("constant/", 0) == 0 ||
                    rawPath.rfind("/", 0) == 0 ||
                    rawPath.find(":/") != std::string::npos;
                const std::string normPath = hasPrefix ? rawPath : ("constant/triSurface/" + rawPath);
                if (kind == "edge") {
                    edgeFileRef << "    " << sanitizeIdent(p[0]) << "\n    {\n"
                                << "        edgeFile \"" << normPath << "\";\n"
                                << "        cellSize " << std::max(1e-5, std::atof(p[2].c_str())) << ";\n"
                                << "        refinementThickness " << std::max(0.0, std::atof(p[3].c_str())) << ";\n"
                                << "    }\n";
                    hasEdgeFileRef = true;
                } else {
                    surfFileRef << "    " << sanitizeIdent(p[0]) << "\n    {\n"
                                << "        surfaceFile \"" << normPath << "\";\n"
                                << "        cellSize " << std::max(1e-5, std::atof(p[2].c_str())) << ";\n"
                                << "        refinementThickness " << std::max(0.0, std::atof(p[3].c_str())) << ";\n"
                                << "    }\n";
                    hasSurfFileRef = true;
                }
            }
        }
        if (hasSurfFileRef) oss << "\nsurfaceMeshRefinement\n{\n" << surfFileRef.str() << "}\n";
        if (hasEdgeFileRef) oss << "\nedgeMeshRefinement\n{\n" << edgeFileRef.str() << "}\n";
    }

    if (doLayers && (spec.nSurfaceLayers > 0 || hasPatchLayers)) {
        oss << "\nboundaryLayers\n{\n";
        if (hasPatchLayers) {
            oss << "    patchBoundaryLayers\n    {\n" << patchLayers.str() << "    }\n";
        } else {
            oss << "    nLayers " << spec.nSurfaceLayers << ";\n"
                << "    thicknessRatio " << ratio << ";\n";
            if (firstH > 0.0) {
                oss << "    maxFirstLayerThickness " << firstH << ";\n";
            }
            if (allowDisc) oss << "    allowDiscontinuity 1;\n";
        }
        if (!untangle) oss << "    untangleLayers 0;\n";
        if (getBool(ex, "cfOptimiseLayer", false)) {
            oss << "    optimiseLayer 1;\n    optimisationParameters\n    {\n"
                << "        nSmoothNormals " << std::max(1, getInt(ex, "cfOptSmoothNormals", 3)) << ";\n"
                << "        maxNumIterations " << std::max(1, getInt(ex, "cfOptMaxIterations", 5)) << ";\n"
                << "        featureSizeFactor " << getDbl(ex, "cfOptFeatureSizeFactor", 0.4) << ";\n"
                << "        reCalculateNormals " << (getBool(ex, "cfOptRecalcNormals", true) ? 1 : 0) << ";\n"
                << "        relThicknessTol " << getDbl(ex, "cfOptRelThicknessTol", 0.1) << ";\n"
                << "    }\n";
        }
        oss << "}\n";
    }

    if (hasRenamePatches || getBool(ex, "cfRenameBoundary", false)) {
        oss << "\nrenameBoundary\n{\n";
        if (getBool(ex, "cfRenameBoundary", false)) {
            oss << "    defaultName " << getStr(ex, "cfDefaultBoundaryName", "wall") << ";\n"
                << "    defaultType " << getStr(ex, "cfDefaultBoundaryType", "wall") << ";\n";
        }
        if (hasRenamePatches) {
            oss << "    newPatchNames\n    {\n" << renamePatches.str() << "    }\n";
        }
        oss << "}\n";
    }
    const double cfMaxNo = getDbl(ex, "cfMaxNonOrtho", 65.0);
    const double cfMaxSk = getDbl(ex, "cfMaxSkewness", 4.0);
    if (cfMaxNo > 0.0 || cfMaxSk > 0.0 || getBool(ex, "cfImproveQuality", true)) {
        oss << "\nmeshQualitySettings\n{\n"
            << "    maxNonOrthogonality " << (cfMaxNo > 0.0 ? cfMaxNo : 65.0) << ";\n"
            << "    maxSkewness " << (cfMaxSk > 0.0 ? cfMaxSk : 4.0) << ";\n"
            << "}\n";
    }
    return oss.str();
}

}

bool writeLfFile(const fs::path& full, const std::string& content, std::string& err) {
    std::error_code ec;
    fs::create_directories(full.parent_path(), ec);
    std::string clean;
    clean.reserve(content.size() + 1);
    for (char c : content) {
        if (c != '\r') clean.push_back(c);
    }
    if (clean.empty() || clean.back() != '\n') clean.push_back('\n');
    std::ofstream ofs(full, std::ios::binary | std::ios::trunc);
    if (!ofs) {
        err = "Failed to open file for writing: " + full.string();
        return false;
    }
    ofs.write(clean.data(), static_cast<std::streamsize>(clean.size()));
    return ofs.good();
}

namespace {

std::string loadFreeFoamHeaderTemplate() {
    static std::string cached;
    static bool loaded = false;
    if (loaded) return cached;
    loaded = true;
    std::error_code ec;
    std::vector<fs::path> cands = {
        fs::current_path(ec) / "assets" / "headerFreeFOAM",
        fs::current_path(ec).parent_path() / "assets" / "headerFreeFOAM",
        fs::current_path(ec).parent_path().parent_path() / "assets" / "headerFreeFOAM",
    };
#ifdef _WIN32
    wchar_t modBuf[MAX_PATH] = {};
    if (GetModuleFileNameW(nullptr, modBuf, MAX_PATH) > 0) {
        const fs::path exeDir = fs::path(modBuf).parent_path();
        cands.push_back(exeDir / "assets" / "headerFreeFOAM");
        cands.push_back(exeDir.parent_path() / "assets" / "headerFreeFOAM");
        cands.push_back(exeDir.parent_path().parent_path() / "assets" / "headerFreeFOAM");
    }
#endif
    for (const auto& c : cands) {
        if (fs::is_regular_file(c, ec)) {
            std::ifstream ifs(c, std::ios::binary);
            if (ifs) {
                std::ostringstream oss;
                oss << ifs.rdbuf();
                std::string raw = oss.str();
                std::string clean;
                clean.reserve(raw.size());
                for (char ch : raw) {
                    if (ch != '\r') clean.push_back(ch);
                }
                if (!clean.empty()) {
                    cached = std::move(clean);
                    return cached;
                }
            }
        }
    }
    return cached;
}

std::string extractFreeFoamBanner() {
    const std::string tpl = loadFreeFoamHeaderTemplate();
    const size_t ffPos = tpl.find("FoamFile");
    if (ffPos != std::string::npos) {
        return tpl.substr(0, ffPos);
    }
    return {};
}

std::string extractFreeFoamSeparator() {
    const std::string tpl = loadFreeFoamHeaderTemplate();
    const size_t sepPos = tpl.find("// * * *");
    if (sepPos != std::string::npos) {
        size_t endLine = tpl.find('\n', sepPos);
        if (endLine == std::string::npos) endLine = tpl.size();
        return tpl.substr(sepPos, endLine - sepPos);
    }
    return "// * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * * //";
}

size_t skipLeadingCommentsAndWs(const std::string& s, size_t pos) {
    const size_t n = s.size();
    while (pos < n) {
        while (pos < n && std::isspace(static_cast<unsigned char>(s[pos]))) ++pos;
        if (pos + 1 < n && s[pos] == '/' && s[pos + 1] == '/') {
            pos += 2;
            while (pos < n && s[pos] != '\n') ++pos;
            continue;
        }
        if (pos + 1 < n && s[pos] == '/' && s[pos + 1] == '*') {
            pos += 2;
            while (pos + 1 < n && !(s[pos] == '*' && s[pos + 1] == '/')) ++pos;
            pos = (pos + 1 < n) ? (pos + 2) : n;
            continue;
        }
        break;
    }
    return pos;
}

bool findTopLevelFoamFileBlock(const std::string& s, size_t& outStart, size_t& outEnd) {
    const size_t n = s.size();
    int depth = 0;
    size_t i = 0;
    while (i < n) {
        if (s[i] == '"') {
            ++i;
            while (i < n && s[i] != '"') {
                if (s[i] == '\\' && i + 1 < n) ++i;
                ++i;
            }
            if (i < n) ++i;
            continue;
        }
        if (i + 1 < n && s[i] == '/' && s[i + 1] == '/') {
            while (i < n && s[i] != '\n') ++i;
            continue;
        }
        if (i + 1 < n && s[i] == '/' && s[i + 1] == '*') {
            i += 2;
            while (i + 1 < n && !(s[i] == '*' && s[i + 1] == '/')) ++i;
            i = (i + 1 < n) ? (i + 2) : n;
            continue;
        }
        if (s[i] == '{') {
            ++depth;
            ++i;
            continue;
        }
        if (s[i] == '}') {
            if (depth > 0) --depth;
            ++i;
            continue;
        }
        if (depth == 0 && i + 8 <= n && s.compare(i, 8, "FoamFile") == 0) {
            const bool prevOk = (i == 0) || !(std::isalnum(static_cast<unsigned char>(s[i - 1])) || s[i - 1] == '_');
            const bool nextOk = (i + 8 == n) || !(std::isalnum(static_cast<unsigned char>(s[i + 8])) || s[i + 8] == '_');
            if (prevOk && nextOk) {
                size_t j = skipLeadingCommentsAndWs(s, i + 8);
                if (j < n && s[j] == '{') {
                    int bd = 1;
                    ++j;
                    while (j < n && bd > 0) {
                        if (s[j] == '"') {
                            ++j;
                            while (j < n && s[j] != '"') {
                                if (s[j] == '\\' && j + 1 < n) ++j;
                                ++j;
                            }
                            if (j < n) ++j;
                            continue;
                        }
                        if (j + 1 < n && s[j] == '/' && s[j + 1] == '/') {
                            while (j < n && s[j] != '\n') ++j;
                            continue;
                        }
                        if (j + 1 < n && s[j] == '/' && s[j + 1] == '*') {
                            j += 2;
                            while (j + 1 < n && !(s[j] == '*' && s[j + 1] == '/')) ++j;
                            j = (j + 1 < n) ? (j + 2) : n;
                            continue;
                        }
                        if (s[j] == '{') ++bd;
                        else if (s[j] == '}') --bd;
                        ++j;
                    }
                    if (bd == 0) {
                        outStart = i;
                        outEnd = j;
                        return true;
                    }
                }
            }
        }
        ++i;
    }
    return false;
}

std::string replaceAllStr(std::string s, const std::string& from, const std::string& to) {
    size_t pos = 0;
    while ((pos = s.find(from, pos)) != std::string::npos) {
        s.replace(pos, from.size(), to);
        pos += to.size();
    }
    return s;
}

}

std::string makeFoamHeader(const std::string& cls, const std::string& obj, const std::string& loc) {
    const std::string tpl = loadFreeFoamHeaderTemplate();
    if (!tpl.empty()) {
        std::string out = tpl;
        out = replaceAllStr(out, "${CLASS}", cls);
        out = replaceAllStr(out, "${OBJECT}", obj);
        if (loc.empty()) {
            const std::string locLine = "    location    \"${LOCATION}\";\n";
            const size_t lp = out.find(locLine);
            if (lp != std::string::npos) {
                out.erase(lp, locLine.size());
            } else {
                out = replaceAllStr(out, "${LOCATION}", "");
            }
        } else {
            out = replaceAllStr(out, "${LOCATION}", loc);
        }
        while (!out.empty() && out.back() == '\n') out.pop_back();
        out += "\n\n";
        return out;
    }
    std::ostringstream oss;
    oss << "FoamFile\n{\n"
        << "    version     2.0;\n"
        << "    format      ascii;\n"
        << "    class       " << cls << ";\n";
    if (!loc.empty()) oss << "    location    \"" << loc << "\";\n";
    oss << "    object      " << obj << ";\n"
        << "}\n\n";
    return oss.str();
}

void normalizeFreeFoamHeader(const std::string& relPath, std::string& content) {
    std::string normRel = relPath;
    std::replace(normRel.begin(), normRel.end(), '\\', '/');
    if (normRel.find("polyMesh/") != std::string::npos) {
        return;
    }
    std::string clean;
    clean.reserve(content.size());
    for (char ch : content) {
        if (ch != '\r') clean.push_back(ch);
    }
    const std::string banner = extractFreeFoamBanner();
    const std::string sep = extractFreeFoamSeparator();

    size_t ffStart = 0;
    size_t ffEnd = 0;
    if (findTopLevelFoamFileBlock(clean, ffStart, ffEnd)) {
        const std::string foamFileBlock = clean.substr(ffStart, ffEnd - ffStart);
        const size_t preFirstReal = skipLeadingCommentsAndWs(clean, 0);
        std::string preCode;
        if (preFirstReal < ffStart) {
            preCode = clean.substr(preFirstReal, ffStart - preFirstReal);
            while (!preCode.empty() && std::isspace(static_cast<unsigned char>(preCode.back()))) {
                preCode.pop_back();
            }
        }
        size_t postPos = ffEnd;
        while (postPos < clean.size() && (clean[postPos] == ' ' || clean[postPos] == '\t' || clean[postPos] == '\n')) {
            ++postPos;
        }
        if (postPos + 8 <= clean.size() && clean.compare(postPos, 8, "// * * *") == 0) {
            size_t nl = clean.find('\n', postPos);
            postPos = (nl == std::string::npos) ? clean.size() : (nl + 1);
            while (postPos < clean.size() && (clean[postPos] == ' ' || clean[postPos] == '\t' || clean[postPos] == '\n')) {
                ++postPos;
            }
        }
        const std::string postCode = clean.substr(postPos);
        std::ostringstream oss;
        oss << banner << foamFileBlock << "\n" << sep << "\n\n";
        if (!preCode.empty()) {
            oss << preCode << "\n\n";
        }
        oss << postCode;
        content = oss.str();
        if (!content.empty() && content.back() != '\n') content.push_back('\n');
        return;
    }

    const size_t firstReal = skipLeadingCommentsAndWs(clean, 0);
    const std::string body = clean.substr(firstReal);
    const fs::path rp(normRel);
    const std::string obj = rp.filename().string();
    const std::string loc = rp.parent_path().generic_string();
    std::string cls = "dictionary";
    if (loc == "0" || loc == "0.orig") {
        cls = (obj == "U") ? "volVectorField" : "volScalarField";
    } else if (normRel == "constant/g") {
        cls = "uniformDimensionedVectorField";
    }
    content = makeFoamHeader(cls, obj, loc) + body;
    if (!content.empty() && content.back() != '\n') content.push_back('\n');
}

std::string makeDecomposeParDictText(uint32_t nProcs, const std::string& method, const std::vector<uint32_t>& divs) {
    const uint32_t n = std::max<uint32_t>(1u, nProcs);
    const std::string m = method.empty() ? "scotch" : method;
    uint32_t nx = divs.size() > 0 && divs[0] > 0 ? divs[0] : n;
    uint32_t ny = divs.size() > 1 && divs[1] > 0 ? divs[1] : 1u;
    uint32_t nz = divs.size() > 2 && divs[2] > 0 ? divs[2] : 1u;
    if (static_cast<uint64_t>(nx) * ny * nz != static_cast<uint64_t>(n)) {
        autoFactorTriplet(n, nx, ny, nz);
    }
    std::ostringstream oss;
    oss << makeFoamHeader("dictionary", "decomposeParDict", "system")
        << "numberOfSubdomains " << n << ";\n\n"
        << "method          " << m << ";\n\n"
        << "simpleCoeffs\n{\n    n               (" << nx << " " << ny << " " << nz << ");\n    delta           0.001;\n}\n\n"
        << "hierarchicalCoeffs\n{\n    n               (" << nx << " " << ny << " " << nz << ");\n    delta           0.001;\n    order           xyz;\n}\n";
    return oss.str();
}

std::string makeBlockMeshDictText(
    const Eigen::Vector3d& bmin,
    const Eigen::Vector3d& bmax,
    double cellSize,
    const std::vector<std::unique_ptr<KeyValueFbT>>& extraEntries
) {
    const auto ex = buildExtraMap(extraEntries);
    const double cs = std::max(1e-5, cellSize);
    const Eigen::Vector3d ext = (bmax - bmin).cwiseMax(Eigen::Vector3d::Constant(cs));
    const int nx = std::max(1, getInt(ex, "bgCellsX", static_cast<int>(std::ceil(ext.x() / cs))));
    const int ny = std::max(1, getInt(ex, "bgCellsY", static_cast<int>(std::ceil(ext.y() / cs))));
    const int nz = std::max(1, getInt(ex, "bgCellsZ", static_cast<int>(std::ceil(ext.z() / cs))));
    const double gx = getDbl(ex, "bgGradX", 1.0);
    const double gy = getDbl(ex, "bgGradY", 1.0);
    const double gz = getDbl(ex, "bgGradZ", 1.0);
    std::ostringstream oss;
    oss << std::setprecision(8)
        << makeFoamHeader("dictionary", "blockMeshDict", "system")
        << "scale   1;\n\n"
        << "vertices\n(\n"
        << "    (" << bmin.x() << " " << bmin.y() << " " << bmin.z() << ")\n"
        << "    (" << bmax.x() << " " << bmin.y() << " " << bmin.z() << ")\n"
        << "    (" << bmax.x() << " " << bmax.y() << " " << bmin.z() << ")\n"
        << "    (" << bmin.x() << " " << bmax.y() << " " << bmin.z() << ")\n"
        << "    (" << bmin.x() << " " << bmin.y() << " " << bmax.z() << ")\n"
        << "    (" << bmax.x() << " " << bmin.y() << " " << bmax.z() << ")\n"
        << "    (" << bmax.x() << " " << bmax.y() << " " << bmax.z() << ")\n"
        << "    (" << bmin.x() << " " << bmax.y() << " " << bmax.z() << ")\n"
        << ");\n\n"
        << "blocks\n(\n"
        << "    hex (0 1 2 3 4 5 6 7) (" << nx << " " << ny << " " << nz << ") simpleGrading (" << gx << " " << gy << " " << gz << ")\n"
        << ");\n\n"
        << "boundary\n(\n"
        << "    domain\n    {\n        type patch;\n        faces\n        (\n"
        << "            (0 3 2 1)\n            (4 5 6 7)\n            (0 1 5 4)\n"
        << "            (2 3 7 6)\n            (0 4 7 3)\n            (1 2 6 5)\n"
        << "        );\n    }\n);\n";
    return oss.str();
}

bool writeMesherDictSuite(
    const fs::path& root,
    const CaseMesherSpecFbT& spec,
    const Eigen::Vector3d& bmin,
    const Eigen::Vector3d& bmax,
    std::vector<std::string>& outFilesWritten,
    std::string& err
) {
    const auto ex = buildExtraMap(spec.extraEntries);
    if (spec.mesherKind == "blockMesh" || spec.mesherKind == "snappyHexMesh") {
        const std::string bm = makeBlockMeshDictText(bmin, bmax, spec.cellSize, spec.extraEntries);
        if (!writeLfFile(root / "system" / "blockMeshDict", bm, err)) return false;
        outFilesWritten.push_back("system/blockMeshDict");
    }
    if (spec.nProcs > 1) {
        const std::string dec = makeDecomposeParDictText(spec.nProcs, spec.decomposeMethod, spec.decomposeDivisions);
        if (!writeLfFile(root / "system" / "decomposeParDict", dec, err)) return false;
        outFilesWritten.push_back("system/decomposeParDict");
    }
    if (spec.mesherKind == "snappyHexMesh") {
        const bool extractFeat = getBool(ex, "extractFeatures", true);
        const double featAngle = getDbl(ex, "featureAngleDeg", 150.0);
        const std::string flavor = getStr(ex, "ofFlavor", "com");
        if (extractFeat && !spec.stlNames.empty()) {
            if (flavor == "org") {
                const std::string sf = makeSurfaceFeaturesDict(spec.stlNames, featAngle);
                if (!writeLfFile(root / "system" / "surfaceFeaturesDict", sf, err)) return false;
                outFilesWritten.push_back("system/surfaceFeaturesDict");
            } else {
                const std::string sfe = makeSurfaceFeatureExtractDict(spec.stlNames, featAngle);
                if (!writeLfFile(root / "system" / "surfaceFeatureExtractDict", sfe, err)) return false;
                outFilesWritten.push_back("system/surfaceFeatureExtractDict");
            }
        }
        const std::string shm = makeSnappyHexMeshDict(spec, ex);
        if (!writeLfFile(root / "system" / "snappyHexMeshDict", shm, err)) return false;
        outFilesWritten.push_back("system/snappyHexMeshDict");
        const std::string cd = makeChangeDictionaryDict(ex);
        if (!cd.empty()) {
            if (!writeLfFile(root / "system" / "changeDictionaryDict", cd, err)) return false;
            outFilesWritten.push_back("system/changeDictionaryDict");
        }
    }
    if (spec.mesherKind == "extrudeMesh") {
        const std::string em = makeExtrudeMeshDict(ex);
        if (!writeLfFile(root / "system" / "extrudeMeshDict", em, err)) return false;
        outFilesWritten.push_back("system/extrudeMeshDict");
    }
    if (spec.mesherKind == "cfMesh") {
        std::string topoSetText;
        const std::string md = makeCfMeshDict(spec, ex, topoSetText);
        if (!writeLfFile(root / "system" / "meshDict", md, err)) return false;
        outFilesWritten.push_back("system/meshDict");
        if (!topoSetText.empty()) {
            if (!writeLfFile(root / "system" / "topoSetDict", topoSetText, err)) return false;
            outFilesWritten.push_back("system/topoSetDict");
        }
    }
    return true;
}

}
