#include "caseMesher.hpp"
#include "mesherDictWriter.hpp"
#include "wslConpty.hpp"

#include <Eigen/Dense>
#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iomanip>
#include <memory>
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

#ifdef FREEFOAM_WITH_ZSTD
#include <zstd.h>
#endif

namespace ff::compute {

namespace fs = std::filesystem;

namespace {

bool resolveSafeRelPath(const fs::path& caseDir, const std::string& relRaw, fs::path& outPath, std::string& err) {
    std::string norm = relRaw;
    std::replace(norm.begin(), norm.end(), '\\', '/');
    while (!norm.empty() && norm.front() == ' ') norm.erase(norm.begin());
    while (!norm.empty() && norm.back() == ' ') norm.pop_back();
    if (norm.empty() || norm[0] == '/' || norm.find("..") != std::string::npos || norm.find(':') != std::string::npos) {
        err = "Unsafe relative path: " + relRaw;
        return false;
    }
    outPath = caseDir / fs::path(norm);
    return true;
}

fs::path locateTemplatesRoot() {
    std::error_code ec;
    std::vector<fs::path> cands = {
        fs::current_path(ec) / "assets" / "templates",
        fs::current_path(ec).parent_path() / "assets" / "templates",
        fs::current_path(ec).parent_path().parent_path() / "assets" / "templates",
    };
#ifdef _WIN32
    wchar_t modBuf[MAX_PATH] = {};
    if (GetModuleFileNameW(nullptr, modBuf, MAX_PATH) > 0) {
        const fs::path exeDir = fs::path(modBuf).parent_path();
        cands.push_back(exeDir / "assets" / "templates");
        cands.push_back(exeDir.parent_path() / "assets" / "templates");
        cands.push_back(exeDir.parent_path().parent_path() / "assets" / "templates");
    }
#endif
    for (const auto& c : cands) {
        if (fs::is_directory(c, ec)) return c;
    }
    return {};
}

void copyLocalCaseFiltered(const fs::path& src, const fs::path& dst) {
    std::error_code ec;
    fs::create_directories(dst, ec);
    for (const auto& ent : fs::directory_iterator(src, ec)) {
        const std::string name = ent.path().filename().string();
        if (name.rfind("processor", 0) == 0 || name == "postProcessing" || name == "dynamicCode" || name == "freeFOAM") {
            continue;
        }
        const fs::path out = dst / name;
        if (ent.is_directory(ec)) {
            copyLocalCaseFiltered(ent.path(), out);
        } else if (ent.is_regular_file(ec)) {
            fs::copy_file(ent.path(), out, fs::copy_options::overwrite_existing, ec);
        }
    }
}

void writeSolverBaselineDicts(
    const fs::path& target,
    const CaseCreateSpecFbT& spec,
    std::vector<std::string>& outFilesWritten,
    std::string& err
) {
    const std::string solver = spec.solverId.empty() ? "simpleFoam" : spec.solverId;
    const std::string turb = spec.turbulenceId.empty() ? "kOmegaSST" : spec.turbulenceId;
    const bool isBoussinesq = solver.find("Boussinesq") != std::string::npos || solver.find("boussinesq") != std::string::npos;
    const bool isComp = !isBoussinesq && (solver.find("buoyant") != std::string::npos || solver.find("rho") != std::string::npos || solver.find("cht") != std::string::npos);
    const bool isBuoy = solver.find("buoyant") != std::string::npos || solver.find("inter") != std::string::npos;
    const bool isTrans = solver.find("Pimple") != std::string::npos || solver.find("pimple") != std::string::npos || solver.find("inter") != std::string::npos;
    const double endT = spec.endTime > 0.0 ? spec.endTime : 1000.0;
    const double dt = spec.deltaT > 0.0 ? spec.deltaT : 1.0;
    const double wInt = spec.writeInterval > 0.0 ? spec.writeInterval : 100.0;

    std::ostringstream ctrl;
    ctrl << std::setprecision(8)
         << makeFoamHeader("dictionary", "controlDict", "system")
         << "application     " << solver << ";\n"
         << "startFrom       latestTime;\n"
         << "startTime       0;\n"
         << "stopAt          endTime;\n"
         << "endTime         " << endT << ";\n"
         << "deltaT          " << dt << ";\n"
         << "writeControl    timeStep;\n"
         << "writeInterval   " << wInt << ";\n"
         << "purgeWrite      0;\n"
         << "writeFormat     ascii;\n"
         << "writePrecision  6;\n"
         << "writeCompression off;\n"
         << "timeFormat      general;\n"
         << "timePrecision   6;\n"
         << "runTimeModifiable true;\n";
    if (writeLfFile(target / "system" / "controlDict", ctrl.str(), err)) {
        outFilesWritten.push_back("system/controlDict");
    }

    const char* ddt = isTrans ? "Euler" : "steadyState";
    const char* divU = isTrans ? "Gauss linearUpwindV grad(U)" : "bounded Gauss linearUpwindV grad(U)";
    const char* divS = isTrans ? "Gauss upwind" : "bounded Gauss upwind";
    const char* visc = isComp ? "    div(((rho*nuEff)*dev2(T(grad(U))))) Gauss linear;" : "    div((nuEff*dev2(T(grad(U))))) Gauss linear;";
    std::ostringstream fvs;
    fvs << makeFoamHeader("dictionary", "fvSchemes", "system")
        << "ddtSchemes\n{\n    default         " << ddt << ";\n}\n\n"
        << "gradSchemes\n{\n    default         cellLimited Gauss linear 1;\n    grad(U)         cellLimited Gauss linear 1;\n}\n\n"
        << "divSchemes\n{\n    default         none;\n"
        << "    div(phi,U)      " << divU << ";\n"
        << "    energy          " << divS << ";\n"
        << "    div(phi,h)      $energy;\n    div(phi,K)      $energy;\n    div(phi,e)      $energy;\n    div(phi,Ekp)    $energy;\n"
        << "    turbulence      " << divS << ";\n"
        << "    div(phi,k)      $turbulence;\n    div(phi,epsilon) $turbulence;\n    div(phi,omega)  $turbulence;\n"
        << visc << "\n}\n\n"
        << "laplacianSchemes\n{\n    default         Gauss linear limited 0.5;\n}\n\n"
        << "interpolationSchemes\n{\n    default         linear;\n}\n\n"
        << "snGradSchemes\n{\n    default         limited 0.5;\n}\n\n"
        << "wallDist\n{\n    method          meshWave;\n}\n";
    if (writeLfFile(target / "system" / "fvSchemes", fvs.str(), err)) {
        outFilesWritten.push_back("system/fvSchemes");
    }

    const char* pName = isBuoy ? "p_rgh" : "p";
    std::ostringstream fvsol;
    fvsol << makeFoamHeader("dictionary", "fvSolution", "system")
          << "solvers\n{\n"
          << "    \"(p|p_rgh)\"\n    {\n        solver          GAMG;\n        smoother        DICGaussSeidel;\n"
          << "        nPreSweeps      0;\n        nPostSweeps     2;\n        nCellsInCoarsestLevel 10;\n"
          << "        cacheAgglomeration true;\n        tolerance       1e-7;\n        relTol          0.01;\n    }\n\n"
          << "    \"(p|p_rgh)Final\"\n    {\n        solver          GAMG;\n        smoother        DICGaussSeidel;\n"
          << "        nPreSweeps      0;\n        nPostSweeps     2;\n        nCellsInCoarsestLevel 10;\n"
          << "        cacheAgglomeration true;\n        tolerance       1e-7;\n        relTol          0;\n    }\n\n"
          << "    \"(U|h|e|T|k|epsilon|omega)\"\n    {\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n"
          << "        tolerance       1e-6;\n        relTol          0.1;\n    }\n\n"
          << "    \"(U|h|e|T|k|epsilon|omega)Final\"\n    {\n        solver          smoothSolver;\n        smoother        symGaussSeidel;\n"
          << "        tolerance       1e-6;\n        relTol          0;\n    }\n}\n\n";
    if (isTrans) {
        fvsol << "PIMPLE\n{\n    nOuterCorrectors 2;\n    nCorrectors     2;\n    nNonOrthogonalCorrectors 1;\n";
        if (isComp) fvsol << "    rhoMin          0.1;\n    rhoMax          5.0;\n";
        fvsol << "}\n\n";
    } else {
        fvsol << "SIMPLE\n{\n    nNonOrthogonalCorrectors 2;\n    consistent      yes;\n";
        if (isComp) fvsol << "    rhoMin          0.1;\n    rhoMax          5.0;\n";
        fvsol << "    residualControl\n    {\n        " << pName << "           1e-4;\n"
              << "        U               1e-4;\n        h               1e-4;\n"
              << "        k               1e-4;\n        epsilon         1e-4;\n        omega           1e-4;\n    }\n}\n\n";
    }
    fvsol << "relaxationFactors\n{\n    fields\n    {\n        " << pName << "           0.3;\n";
    if (isComp) fvsol << "        rho             0.5;\n";
    fvsol << "    }\n    equations\n    {\n";
    if (isComp) {
        fvsol << "        U               0.5;\n        h               0.4;\n        k               0.5;\n        epsilon         0.5;\n        omega           0.5;\n";
    } else {
        fvsol << "        U               0.7;\n        k               0.7;\n        epsilon         0.7;\n        omega           0.7;\n";
    }
    fvsol << "    }\n}\n";
    if (writeLfFile(target / "system" / "fvSolution", fvsol.str(), err)) {
        outFilesWritten.push_back("system/fvSolution");
    }

    std::string turbLower = turb;
    std::transform(turbLower.begin(), turbLower.end(), turbLower.begin(), [](unsigned char c) {
        return static_cast<char>(std::tolower(c));
    });
    const bool isLes = turbLower == "smagorinsky" || turbLower == "wale" || turbLower == "dynamickeqn" ||
        turbLower == "keqn" || turbLower == "oneeqeddy" || turbLower == "deardorffdiffstress" ||
        turbLower == "dynamiconeddy";
    std::ostringstream tp;
    tp << makeFoamHeader("dictionary", "turbulenceProperties", "constant");
    if (turbLower == "laminar") {
        tp << "simulationType  laminar;\n";
    } else if (isLes) {
        tp << "simulationType  LES;\n\nLES\n{\n    LESModel        " << turb
           << ";\n    turbulence      on;\n    printCoeffs     on;\n    delta           cubeRootVol;\n"
           << "    cubeRootVolCoeffs\n    {\n        deltaCoeff      1;\n    }\n}\n";
    } else {
        tp << "simulationType  RAS;\n\nRAS\n{\n    RASModel        " << turb << ";\n    turbulence      on;\n    printCoeffs     on;\n}\n";
    }
    if (writeLfFile(target / "constant" / "turbulenceProperties", tp.str(), err)) {
        outFilesWritten.push_back("constant/turbulenceProperties");
    }

    if (isBuoy) {
        std::ostringstream g;
        g << makeFoamHeader("uniformDimensionedVectorField", "g", "constant")
          << "dimensions      [0 1 -2 0 0 0 0];\nvalue           (0 -9.81 0);\n";
        if (writeLfFile(target / "constant" / "g", g.str(), err)) {
            outFilesWritten.push_back("constant/g");
        }
    }
}

}

fs::path defaultWorkspaceRoot() {
    if (const char* w = std::getenv("FREEFOAM_WORKSPACE_ROOT"); w && *w) return fs::path(w);
    if (const char* h = std::getenv("USERPROFILE"); h && *h) return fs::path(h) / "freeFOAM_cases";
    if (const char* h = std::getenv("HOME"); h && *h) return fs::path(h) / "freeFOAM_cases";
    std::error_code ec;
    return fs::temp_directory_path(ec) / "freeFOAM_cases";
}

bool executeCaseCreate(
    const CaseCreateSpecFbT& spec,
    const std::string& distro,
    const std::string& sshTarget,
    const std::string& bashrc,
    std::string& outCaseDir,
    std::vector<std::string>& outFilesWritten,
    std::string& err
) {
    if (spec.caseName.empty() || spec.caseName.find('/') != std::string::npos ||
        spec.caseName.find('\\') != std::string::npos || spec.caseName.find("..") != std::string::npos) {
        err = "Invalid caseName";
        return false;
    }
    const fs::path parent = spec.parentDir.empty() ? defaultWorkspaceRoot() : fs::path(spec.parentDir);
    const fs::path target = parent / spec.caseName;
    std::error_code ec;
    for (const char* sub : {"0", "constant/triSurface", "system", "freeFOAM/cache/brep", "freeFOAM/cache/smb", "freeFOAM/cache/cadm"}) {
        fs::create_directories(target / sub, ec);
    }
    outCaseDir = target.string();

    if (spec.mode == "tutorial" && !spec.tutorialRelPath.empty()) {
        const std::string cmd = "cp -rn \"$FOAM_TUTORIALS/" + spec.tutorialRelPath + "/.\" " + shSingleQuote(winToWslPath(outCaseDir));
        const ProcessOutput po = runWslBash(cmd, distro, sshTarget, "", bashrc);
        if (po.exitCode != 0) {
            err = "Tutorial clone failed: " + po.stderrText;
            return false;
        }
    } else if (spec.mode == "localClone" && !spec.tutorialRelPath.empty()) {
        const fs::path srcDir(spec.tutorialRelPath);
        if (!fs::is_directory(srcDir, ec)) {
            err = "Source case directory does not exist: " + spec.tutorialRelPath;
            return false;
        }
        copyLocalCaseFiltered(srcDir, target);
    } else {
        const fs::path tplRoot = locateTemplatesRoot();
        const std::string solver = spec.solverId.empty() ? "simpleFoam" : spec.solverId;
        const bool isBoussinesq = solver.find("Boussinesq") != std::string::npos || solver.find("boussinesq") != std::string::npos;
        const bool hasThermal = !isBoussinesq && (solver.find("buoyant") != std::string::npos || solver.find("rho") != std::string::npos || solver.find("cht") != std::string::npos);
        if (spec.mode != "skeleton") {
            const std::string turb = spec.turbulenceId.empty() ? "kOmegaSST" : spec.turbulenceId;
            std::string turbLower = turb;
            std::transform(turbLower.begin(), turbLower.end(), turbLower.begin(), [](unsigned char c) {
                return static_cast<char>(std::tolower(c));
            });
            std::vector<std::string> copyRels = {"0/U"};
            if (turbLower == "laminar") {
            } else if (turbLower == "smagorinsky" || turbLower == "wale") {
                copyRels.push_back("0/nut");
            } else if (turbLower == "dynamickeqn" || turbLower == "keqn" || turbLower == "oneeqeddy" || turbLower == "dynamiconeddy") {
                copyRels.push_back("0/k");
                copyRels.push_back("0/nut");
            } else if (turbLower.find("spalart") != std::string::npos) {
                copyRels.push_back("0/nuTilda");
                copyRels.push_back("0/nut");
            } else if (turbLower.find("epsilon") != std::string::npos) {
                copyRels.push_back("0/k");
                copyRels.push_back("0/epsilon");
                copyRels.push_back("0/nut");
            } else if (turbLower.find("omega") != std::string::npos) {
                copyRels.push_back("0/k");
                copyRels.push_back("0/omega");
                copyRels.push_back("0/nut");
            } else {
                copyRels.push_back("0/k");
                copyRels.push_back("0/nut");
            }
            if (hasThermal) {
                copyRels.push_back("constant/thermophysicalProperties");
                copyRels.push_back("0/T");
                copyRels.push_back("0/p_rgh");
                copyRels.push_back("0/alphat");
                copyRels.push_back("0/p");
            } else if (isBoussinesq) {
                copyRels.push_back("constant/transportProperties");
                copyRels.push_back("0/T");
                copyRels.push_back("0/p_rgh");
                copyRels.push_back("0/alphat");
                copyRels.push_back("0/p");
            } else {
                copyRels.push_back("constant/transportProperties");
                copyRels.push_back("0/p");
            }
            for (const auto& rel : copyRels) {
                if (!tplRoot.empty() && fs::is_regular_file(tplRoot / rel, ec)) {
                    std::ifstream ifs(tplRoot / rel, std::ios::binary);
                    std::ostringstream oss;
                    oss << ifs.rdbuf();
                    std::string body = oss.str();
                    normalizeFreeFoamHeader(rel, body);
                    if (writeLfFile(target / rel, body, err)) {
                        outFilesWritten.push_back(rel);
                    }
                }
            }
        }
        writeSolverBaselineDicts(target, spec, outFilesWritten, err);
    }

    const std::string decomp = makeDecomposeParDictText(spec.nProcs, spec.decomposeMethod, spec.decomposeDivisions);
    if (!writeLfFile(target / "system" / "decomposeParDict", decomp, err)) return false;
    outFilesWritten.push_back("system/decomposeParDict");
    if (!fs::exists(target / "case.foam", ec)) {
        std::ofstream marker(target / "case.foam", std::ios::binary | std::ios::trunc);
    }
    return true;
}

bool executeCaseMesher(
    const std::string& caseDir,
    const CaseMesherSpecFbT& spec,
    std::vector<std::string>& outFilesWritten,
    std::string& err
) {
    const fs::path root(caseDir);
    std::error_code ec;
    if (!fs::is_directory(root, ec)) {
        err = "Case directory does not exist: " + caseDir;
        return false;
    }

    const Eigen::Vector3d bmin(
        spec.bboxMin.size() > 0 ? spec.bboxMin[0] : -1.0,
        spec.bboxMin.size() > 1 ? spec.bboxMin[1] : -1.0,
        spec.bboxMin.size() > 2 ? spec.bboxMin[2] : -1.0
    );
    const Eigen::Vector3d bmax(
        spec.bboxMax.size() > 0 ? spec.bboxMax[0] : 1.0,
        spec.bboxMax.size() > 1 ? spec.bboxMax[1] : 1.0,
        spec.bboxMax.size() > 2 ? spec.bboxMax[2] : 1.0
    );

    return writeMesherDictSuite(root, spec, bmin, bmax, outFilesWritten, err);
}

bool executeCaseValidate(
    const std::string& caseDir,
    std::vector<std::unique_ptr<ValidationIssueFbT>>& outIssues,
    std::string& err
) {
    const fs::path root(caseDir);
    std::error_code ec;
    if (!fs::is_directory(root, ec)) {
        err = "Case directory does not exist: " + caseDir;
        return false;
    }
    auto addIssue = [&](const char* sev, const char* code, const char* title, const std::string& detail, const char* fileRel) {
        auto it = std::make_unique<ValidationIssueFbT>();
        it->severity = sev;
        it->code = code;
        it->title = title;
        it->detail = detail;
        it->fileRel = fileRel;
        outIssues.push_back(std::move(it));
    };
    for (const char* req : {"system/controlDict", "system/fvSchemes", "system/fvSolution"}) {
        if (!fs::is_regular_file(root / req, ec)) {
            addIssue("error", "MISSING_SYSTEM_DICT", "Missing required system dictionary", std::string("Missing ") + req, req);
        }
    }
    const bool hasZero = fs::is_directory(root / "0", ec) || fs::is_directory(root / "0.orig", ec);
    if (!hasZero) {
        addIssue("error", "MISSING_ZERO_DIR", "Missing initial condition directory", "Neither 0/ nor 0.orig/ exists", "0");
    }
    const bool hasMesh = fs::is_regular_file(root / "constant" / "polyMesh" / "boundary", ec) ||
                         fs::is_regular_file(root / "processor0" / "constant" / "polyMesh" / "boundary", ec);
    if (!hasMesh) {
        addIssue("warning", "MISSING_POLYMESH", "No polyMesh detected", "Run blockMesh, snappyHexMesh, or cfMesh before solving", "constant/polyMesh");
    }
    return true;
}

void executeListCases(
    const fs::path& root,
    std::vector<std::unique_ptr<RemoteCaseSummaryFbT>>& outCases
) {
    std::error_code ec;
    if (!fs::is_directory(root, ec)) return;
    for (const auto& entry : fs::directory_iterator(root, ec)) {
        if (!entry.is_directory(ec)) continue;
        const fs::path p = entry.path();
        const bool hasCtrl = fs::is_regular_file(p / "system" / "controlDict", ec);
        const bool hasPoly = fs::is_regular_file(p / "constant" / "polyMesh" / "boundary", ec) ||
                             fs::is_regular_file(p / "processor0" / "constant" / "polyMesh" / "boundary", ec);
        if (!hasCtrl && !hasPoly) continue;
        auto item = std::make_unique<RemoteCaseSummaryFbT>();
        item->name = p.filename().string();
        item->path = p.string();
        item->hasControlDict = hasCtrl;
        item->hasPolyMesh = hasPoly;
        outCases.push_back(std::move(item));
    }
}

bool executeListCaseTree(
    const std::string& caseDir,
    std::vector<std::unique_ptr<RemoteCaseEntryFbT>>& outEntries,
    std::string& err
) {
    const fs::path root(caseDir);
    std::error_code ec;
    if (!fs::is_directory(root, ec)) {
        err = "Case directory does not exist: " + caseDir;
        return false;
    }

    constexpr int kMaxDepth = 3;
    constexpr size_t kMaxEntries = 10000;

    struct ScanFrame {
        fs::path dir;
        std::string relPrefix;
        int depth;
        int maxDepth;
    };

    std::vector<ScanFrame> worklist;
    worklist.reserve(64);
    worklist.push_back(ScanFrame{root, "", 0, kMaxDepth});

    while (!worklist.empty() && outEntries.size() < kMaxEntries) {
        ScanFrame frame = std::move(worklist.back());
        worklist.pop_back();

        std::error_code iterEc;
        fs::directory_iterator it(frame.dir, fs::directory_options::skip_permission_denied, iterEc);
        if (iterEc) continue;
        const fs::directory_iterator end;

        for (; it != end && outEntries.size() < kMaxEntries; it.increment(iterEc)) {
            if (iterEc) {
                iterEc.clear();
                continue;
            }
            const auto& entry = *it;
            const std::string name = entry.path().filename().generic_string();
            if (name.empty() || name == ".git") continue;

            std::error_code entryEc;
            const bool isDir = entry.is_directory(entryEc);
            if (entryEc) continue;

            std::string rel;
            if (frame.relPrefix.empty()) {
                rel = name;
            } else {
                rel.reserve(frame.relPrefix.size() + 1 + name.size());
                rel.append(frame.relPrefix);
                rel.push_back('/');
                rel.append(name);
            }

            auto item = std::make_unique<RemoteCaseEntryFbT>();
            item->relPath = rel;
            item->isDir = isDir;
            if (isDir) {
                item->sizeBytes = 0ULL;
            } else {
                std::error_code szEc;
                const auto fsz = entry.file_size(szEc);
                item->sizeBytes = szEc ? 0ULL : static_cast<uint64_t>(fsz);
            }
            outEntries.push_back(std::move(item));

            if (isDir && frame.depth < frame.maxDepth) {
                std::error_code symEc;
                if (entry.is_symlink(symEc)) continue;
                const bool isHeavySkip =
                    name.rfind("processor", 0) == 0 || name == "VTK" || name == "dynamicCode";
                if (isHeavySkip) continue;
                const bool isPostProc = name == "postProcessing";
                if (isPostProc && frame.depth >= 1) continue;
                const int nextMaxDepth =
                    isPostProc ? (std::min)(frame.maxDepth, frame.depth + 1) : frame.maxDepth;
                worklist.push_back(ScanFrame{entry.path(), std::move(rel), frame.depth + 1, nextMaxDepth});
            }
        }
    }
    return true;
}

bool executeReadCaseFile(
    const std::string& caseDir,
    const std::string& relPath,
    std::string& outContent,
    std::string& err
) {
    fs::path full;
    if (!resolveSafeRelPath(fs::path(caseDir), relPath, full, err)) return false;
    std::ifstream ifs(full, std::ios::binary);
    if (!ifs) {
        err = "Cannot read file: " + relPath;
        return false;
    }
    std::ostringstream oss;
    oss << ifs.rdbuf();
    outContent = oss.str();
    return true;
}

bool executeWriteCaseFile(
    const std::string& caseDir,
    const std::string& relPath,
    const std::string& content,
    uint64_t& outBytesWritten,
    std::string& err
) {
    fs::path full;
    if (!resolveSafeRelPath(fs::path(caseDir), relPath, full, err)) return false;
    if (!writeLfFile(full, content, err)) return false;
    outBytesWritten = static_cast<uint64_t>(content.size());
    return true;
}


bool packFfcaArchive(
    const fs::path& caseDir,
    bool includeSetup,
    bool includeMesh,
    bool includeProcessors,
    bool includeTimeDirs,
    std::vector<uint8_t>& outCompressed,
    std::string& err
) {
    std::error_code ec;
    if (!fs::is_directory(caseDir, ec)) {
        err = "Case directory not found";
        return false;
    }
    std::vector<std::pair<std::string, fs::path>> files;
    for (const auto& entry : fs::recursive_directory_iterator(caseDir, ec)) {
        if (!entry.is_regular_file(ec)) continue;
        const std::string rel = fs::relative(entry.path(), caseDir, ec).generic_string();
        if (rel.empty() || rel.rfind(".git", 0) == 0) continue;
        const bool isProc = rel.rfind("processor", 0) == 0;
        const bool isMesh = rel.rfind("constant/polyMesh", 0) == 0;
        const size_t sl = rel.find('/');
        const std::string top = (sl == std::string::npos) ? rel : rel.substr(0, sl);
        const bool isTime = (top != "0" && top != "0.orig" && !top.empty() && std::isdigit(static_cast<unsigned char>(top[0])));
        if (isProc && !includeProcessors) continue;
        if (isMesh && !includeMesh) continue;
        if (isTime && !includeTimeDirs) continue;
        if (!isProc && !isMesh && !isTime && !includeSetup) continue;
        files.emplace_back(rel, entry.path());
    }

    std::vector<uint8_t> raw;
    auto putBytes = [&](const void* p, size_t n) {
        const auto* b = reinterpret_cast<const uint8_t*>(p);
        raw.insert(raw.end(), b, b + n);
    };
    raw.insert(raw.end(), {'F', 'F', 'C', 'A'});
    const uint32_t ver = 1;
    const uint32_t cnt = static_cast<uint32_t>(files.size());
    putBytes(&ver, 4);
    putBytes(&cnt, 4);
    for (const auto& kv : files) {
        std::ifstream ifs(kv.second, std::ios::binary);
        if (!ifs) continue;
        std::vector<uint8_t> data((std::istreambuf_iterator<char>(ifs)), std::istreambuf_iterator<char>());
        const uint32_t rlen = static_cast<uint32_t>(kv.first.size());
        const uint64_t dlen = static_cast<uint64_t>(data.size());
        putBytes(&rlen, 4);
        putBytes(kv.first.data(), rlen);
        putBytes(&dlen, 8);
        if (!data.empty()) putBytes(data.data(), data.size());
    }
#ifdef FREEFOAM_WITH_ZSTD
    const size_t bound = ZSTD_compressBound(raw.size());
    outCompressed.resize(bound);
    const size_t csz = ZSTD_compress(outCompressed.data(), bound, raw.data(), raw.size(), 3);
    if (ZSTD_isError(csz)) {
        err = "ZSTD_compress failed";
        return false;
    }
    outCompressed.resize(csz);
#else
    outCompressed = std::move(raw);
#endif
    return true;
}

bool unpackFfcaArchive(
    const std::vector<uint8_t>& compressed,
    const fs::path& destDir,
    uint64_t& outFilesUnpacked,
    std::string& err
) {
    outFilesUnpacked = 0;
    std::vector<uint8_t> raw;
    const bool hasZstdMagic = compressed.size() >= 4 &&
        compressed[0] == 0x28 && compressed[1] == 0xB5 &&
        compressed[2] == 0x2F && compressed[3] == 0xFD;
#ifdef FREEFOAM_WITH_ZSTD
    if (hasZstdMagic) {
        std::unique_ptr<ZSTD_DStream, decltype(&ZSTD_freeDStream)> dstream(
            ZSTD_createDStream(), &ZSTD_freeDStream
        );
        if (!dstream) {
            err = "Failed to initialize ZSTD_DStream";
            return false;
        }
        const size_t initRes = ZSTD_initDStream(dstream.get());
        if (ZSTD_isError(initRes)) {
            err = std::string("ZSTD_initDStream failed: ") + ZSTD_getErrorName(initRes);
            return false;
        }
        ZSTD_inBuffer inBuf{compressed.data(), compressed.size(), 0};
        std::vector<uint8_t> chunk(ZSTD_DStreamOutSize());
        static constexpr size_t kMaxArchiveBytes = 2ULL * 1024ULL * 1024ULL * 1024ULL;
        while (inBuf.pos < inBuf.size) {
            ZSTD_outBuffer outBuf{chunk.data(), chunk.size(), 0};
            const size_t ret = ZSTD_decompressStream(dstream.get(), &outBuf, &inBuf);
            if (ZSTD_isError(ret)) {
                err = std::string("ZSTD_decompressStream failed: ") + ZSTD_getErrorName(ret);
                return false;
            }
            if (outBuf.pos > 0) {
                if (raw.size() + outBuf.pos > kMaxArchiveBytes) {
                    err = "FFCA archive exceeds 2 GiB safety limit";
                    return false;
                }
                raw.insert(raw.end(), chunk.data(), chunk.data() + outBuf.pos);
            }
            if (ret == 0 && inBuf.pos >= inBuf.size) {
                break;
            }
        }
    } else {
        raw = compressed;
    }
#else
    if (hasZstdMagic) {
        err = "Engine built without ZSTD support";
        return false;
    }
    raw = compressed;
#endif
    if (raw.size() < 12 || std::memcmp(raw.data(), "FFCA", 4) != 0) {
        err = "Invalid FFCA header";
        return false;
    }
    size_t pos = 8;
    uint32_t cnt = 0;
    std::memcpy(&cnt, raw.data() + pos, 4);
    pos += 4;
    std::error_code ec;
    fs::create_directories(destDir, ec);
    for (uint32_t i = 0; i < cnt; ++i) {
        if (pos + 4 > raw.size()) {
            err = "Truncated FFCA entry header";
            return false;
        }
        uint32_t rlen = 0;
        std::memcpy(&rlen, raw.data() + pos, 4);
        pos += 4;
        if (pos + rlen + 8 > raw.size()) {
            err = "Truncated FFCA entry payload";
            return false;
        }
        const std::string rel(reinterpret_cast<const char*>(raw.data() + pos), rlen);
        pos += rlen;
        uint64_t dlen = 0;
        std::memcpy(&dlen, raw.data() + pos, 8);
        pos += 8;
        if (pos + dlen > raw.size()) {
            err = "Truncated FFCA file data";
            return false;
        }
        fs::path full;
        if (resolveSafeRelPath(destDir, rel, full, err)) {
            fs::create_directories(full.parent_path(), ec);
            std::ofstream ofs(full, std::ios::binary | std::ios::trunc);
            if (ofs && dlen > 0) {
                ofs.write(reinterpret_cast<const char*>(raw.data() + pos), static_cast<std::streamsize>(dlen));
            }
            ++outFilesUnpacked;
        }
        pos += static_cast<size_t>(dlen);
    }
    return true;
}

}
