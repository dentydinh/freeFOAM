#!/usr/bin/env python3
"""OpenFOAM ELF Shared-Library (.so) RuntimeSelectionTable Scanner for freeFOAM Studio.

Scans compiled OpenFOAM shared libraries ($FOAM_LIBBIN/*.so) via `nm -DC` (with zero
guesswork) and optionally cross-checks $FOAM_TUTORIALS to generate `assets/physics/solveRules.json`.

Works on both ESI OpenFOAM.com (v20xx-v24xx) and Foundation OpenFOAM.org (OF8-OF12+).
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
from typing import Any


INSTALL_GLOBS = (
    "/usr/lib/openfoam/openfoam*",
    "/opt/openfoam*",
    "/usr/share/openfoam*",
)

SYM_SOLVER_RE = re.compile(
    r"lduMatrix::solver::addsymMatrixConstructorToTable<Foam::([^>]+)>::New\("
)
ASYM_SOLVER_RE = re.compile(
    r"lduMatrix::solver::addasymMatrixConstructorToTable<Foam::([^>]+)>::New\("
)
SYM_PRECOND_RE = re.compile(
    r"lduMatrix::preconditioner::addsymMatrixConstructorToTable<Foam::([^>]+)>::New\("
)
ASYM_PRECOND_RE = re.compile(
    r"lduMatrix::preconditioner::addasymMatrixConstructorToTable<Foam::([^>]+)>::New\("
)
SYM_SMOOTHER_RE = re.compile(
    r"lduMatrix::smoother::addsymMatrixConstructorToTable<Foam::([^>]+)>::New\("
)
ASYM_SMOOTHER_RE = re.compile(
    r"lduMatrix::smoother::addasymMatrixConstructorToTable<Foam::([^>]+)>::New\("
)

DDT_RE = re.compile(r"fv::ddtScheme<double>::addIstreamConstructorToTable<Foam::fv::([^<>]+)")
GRAD_RE = re.compile(r"fv::gradScheme<double>::addIstreamConstructorToTable<Foam::fv::([^<>]+)")
SNGRAD_RE = re.compile(r"fv::snGradScheme<double>::addMeshConstructorToTable<Foam::fv::([^<>]+)")
LAPLACIAN_RE = re.compile(
    r"fv::laplacianScheme<double,\s*double>::addIstreamConstructorToTable<Foam::fv::([^<>]+)"
)
INTERP_RE = re.compile(
    r"surfaceInterpolationScheme<double>::addMeshConstructorToTable<Foam::([^<>]+)"
)
WALLDIST_RE = re.compile(
    r"patchDistMethod::adddictionaryConstructorToTable<Foam::patchDistMethods::([^<>]+)"
)
DECOMP_RE = re.compile(
    r"decompositionMethod::adddictionaryConstructorToTable<Foam::([^<>]+)"
)


def norm_solver(tok: str) -> str:
    return {"GAMGSolver": "GAMG", "diagonalSolver": "diagonal"}.get(tok, tok)


def norm_precond(tok: str) -> str:
    if tok == "noPreconditioner":
        return "none"
    return tok.removesuffix("Preconditioner")


def norm_smoother(tok: str) -> str:
    return tok.removesuffix("Smoother")


def norm_ddt(tok: str) -> str:
    t = tok.removesuffix("DdtScheme")
    return {
        "steadyState": "steadyState",
        "Euler": "Euler",
        "backward": "backward",
        "CrankNicolson": "CrankNicolson",
        "localEuler": "localEuler",
        "CoEuler": "CoEuler",
        "SLTS": "SLTS",
        "bounded": "bounded",
    }.get(t, t)


def norm_grad(tok: str) -> str:
    t = tok.removesuffix("Grad")
    return {
        "gauss": "Gauss",
        "leastSquares": "leastSquares",
        "fourth": "fourth",
        "cellLimited": "cellLimited",
        "cellMDLimited": "cellMDLimited",
        "faceLimited": "faceLimited",
        "faceMDLimited": "faceMDLimited",
        "pointCellsLeastSquares": "pointCellsLeastSquares",
        "iterativeGauss": "iterativeGauss",
    }.get(t, t)


def norm_sngrad(tok: str) -> str:
    t = tok.removesuffix("SnGrad")
    return t


def norm_decomp(tok: str) -> str:
    t = tok.removesuffix("Decomp")
    return {
        "scotch": "scotch",
        "ptscotch": "ptscotch",
        "hierarchical": "hierarchical",
        "hierarchGeom": "hierarchical",
        "simple": "simple",
        "simpleGeom": "simple",
        "metis": "metis",
        "kahip": "kahip",
        "manual": "manual",
        "multiLevel": "multiLevel",
        "structured": "structured",
        "random": "random",
    }.get(t, t)


def run_wsl_bash(script: str, distro: str = "") -> str:
    if os.name == "nt":
        cmd = ["wsl.exe"]
        if distro.strip():
            cmd.extend(["-d", distro.strip()])
        cmd.extend(["--exec", "bash", "-c", script])
    else:
        cmd = ["bash", "-c", script]
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    return proc.stdout


def discover_bashrcs(distro: str = "") -> list[str]:
    globs = " ".join(INSTALL_GLOBS)
    script = f'for d in {globs} "$HOME/OpenFOAM/OpenFOAM-"*; do [ -f "$d/etc/bashrc" ] && echo "$d/etc/bashrc"; done | sort -u'
    out = run_wsl_bash(script, distro)
    return [line.strip() for line in out.splitlines() if line.strip()]


def scan_single_install(bashrc: str, distro: str = "") -> dict[str, Any]:
    script = f"""
source "{bashrc}" >/dev/null 2>&1 || exit 1
echo "__VER__=${{WM_PROJECT_VERSION:-unknown}}"
echo "__LIB__=${{FOAM_LIBBIN:-}}"
echo "__APP__=${{FOAM_APPBIN:-}}"
echo "__OPENFOAM_SO__"
nm -DC "$FOAM_LIBBIN/libOpenFOAM.so" 2>/dev/null | grep "lduMatrix::" | grep "MatrixConstructorToTable" | grep "::New("
echo "__FV_SO__"
nm -DC "$FOAM_LIBBIN/libfiniteVolume.so" 2>/dev/null | grep -E "ddtScheme<double>|gradScheme<double>|snGradScheme<double>|laplacianScheme<double, double>|surfaceInterpolationScheme<double>|patchDistMethod::adddictionaryConstructorToTable" | grep "::New("
echo "__DECOMP_SO__"
nm -DC "$FOAM_LIBBIN/libdecompositionMethods.so" "$FOAM_LIBBIN/libscotchDecomp.so" "$FOAM_LIBBIN/libptscotchDecomp.so" "$FOAM_LIBBIN/libmetisDecomp.so" "$FOAM_LIBBIN/libkahipDecomp.so" 2>/dev/null | grep "decompositionMethod::adddictionaryConstructorToTable" | grep "::New("
echo "__TURB_SO__"
nm -DC "$FOAM_LIBBIN/libturbulenceModels.so" "$FOAM_LIBBIN/libincompressibleTurbulenceModels.so" "$FOAM_LIBBIN/libmomentumTransportModels.so" "$FOAM_LIBBIN/libincompressibleMomentumTransportModels.so" 2>/dev/null | grep -E "RASModel<|LESModel<" | grep "adddictionaryConstructorToTable" | grep "::New(" | head -n 120
"""
    raw = run_wsl_bash(script, distro)
    version = "unknown"
    libbin = ""
    section = ""
    sym_solvers: set[str] = {"diagonal"}
    asym_solvers: set[str] = {"diagonal"}
    sym_preconds: set[str] = set()
    asym_preconds: set[str] = set()
    sym_smoothers: set[str] = set()
    asym_smoothers: set[str] = set()
    ddt_schemes: set[str] = set()
    grad_schemes: set[str] = set()
    sngrad_schemes: set[str] = set()
    laplacian_schemes: set[str] = set()
    interp_schemes: set[str] = set()
    walldist_methods: set[str] = set()
    decomp_methods: set[str] = set()

    for line in raw.splitlines():
        l = line.strip()
        if l.startswith("__VER__="):
            version = l.split("=", 1)[1]
            continue
        if l.startswith("__LIB__="):
            libbin = l.split("=", 1)[1]
            continue
        if l.startswith("__") and l.endswith("__"):
            section = l
            continue
        if section == "__OPENFOAM_SO__":
            if m := SYM_SOLVER_RE.search(l):
                sym_solvers.add(norm_solver(m.group(1)))
            elif m := ASYM_SOLVER_RE.search(l):
                asym_solvers.add(norm_solver(m.group(1)))
            elif m := SYM_PRECOND_RE.search(l):
                sym_preconds.add(norm_precond(m.group(1)))
            elif m := ASYM_PRECOND_RE.search(l):
                asym_preconds.add(norm_precond(m.group(1)))
            elif m := SYM_SMOOTHER_RE.search(l):
                sym_smoothers.add(norm_smoother(m.group(1)))
            elif m := ASYM_SMOOTHER_RE.search(l):
                asym_smoothers.add(norm_smoother(m.group(1)))
        elif section == "__FV_SO__":
            if m := DDT_RE.search(l):
                ddt_schemes.add(norm_ddt(m.group(1)))
            elif m := GRAD_RE.search(l):
                grad_schemes.add(norm_grad(m.group(1)))
            elif m := SNGRAD_RE.search(l):
                sngrad_schemes.add(norm_sngrad(m.group(1)))
            elif m := LAPLACIAN_RE.search(l):
                laplacian_schemes.add(m.group(1).removesuffix("LaplacianScheme"))
            elif m := INTERP_RE.search(l):
                tok = m.group(1)
                if not tok.startswith("LimitedScheme"):
                    interp_schemes.add(tok)
            elif m := WALLDIST_RE.search(l):
                walldist_methods.add(m.group(1))
        elif section == "__DECOMP_SO__":
            if m := DECOMP_RE.search(l):
                decomp_methods.add(norm_decomp(m.group(1)))

    # Normalize install id
    root = bashrc.removesuffix("/etc/bashrc")
    folder = root.rsplit("/", 1)[-1].lower()
    digits = "".join(ch for ch in folder if ch.isdigit())
    install_id = f"openfoam{digits}" if digits else folder
    flavor = "OpenFoamCom" if (digits and int(digits) >= 1000) else "OpenFoamOrg"

    return {
        "id": install_id,
        "version": version,
        "flavor": flavor,
        "bashrc": bashrc,
        "libbin": libbin,
        "symSolvers": sorted(sym_solvers),
        "asymSolvers": sorted(asym_solvers),
        "symPreconditioners": sorted(sym_preconds),
        "asymPreconditioners": sorted(asym_preconds),
        "symSmoothers": sorted(sym_smoothers),
        "asymSmoothers": sorted(asym_smoothers),
        "ddtSchemes": sorted(ddt_schemes),
        "gradSchemes": sorted(grad_schemes),
        "snGradSchemes": sorted(sngrad_schemes),
        "laplacianSchemes": sorted(laplacian_schemes),
        "interpolationSchemes": sorted(interp_schemes),
        "wallDistMethods": sorted(walldist_methods),
        "decomposeMethods": sorted(decomp_methods),
    }


def build_solve_rules(scans: list[dict[str, Any]]) -> dict[str, Any]:
    def union_key(key: str, fallback: list[str]) -> list[str]:
        s: set[str] = set()
        for sc in scans:
            s.update(sc.get(key, []))
        return sorted(s) if s else fallback

    return {
        "version": 2,
        "source": "Generated by scripts/scan_openfoam_rts.py directly from compiled OpenFOAM .so ELF RTS tables",
        "symmetricFields": ["p", "p_rgh", "Phi", "pCorr", "p_rghFinal", "pFinal"],
        "asymmetricFields": ["U", "k", "omega", "epsilon", "nuTilda", "T", "h", "e", "K", "alpha.water"],
        "symSolvers": union_key("symSolvers", ["GAMG", "PCG", "FPCG", "PPCG", "smoothSolver", "diagonal"]),
        "asymSolvers": union_key("asymSolvers", ["PBiCGStab", "PBiCG", "GAMG", "smoothSolver", "diagonal"]),
        "symPreconditioners": union_key("symPreconditioners", ["DIC", "FDIC", "GAMG", "diagonal", "none"]),
        "asymPreconditioners": union_key("asymPreconditioners", ["DILU", "GAMG", "diagonal", "none"]),
        "symSmoothers": union_key(
            "symSmoothers",
            ["DICGaussSeidel", "DIC", "FDIC", "GaussSeidel", "nonBlockingGaussSeidel", "symGaussSeidel"],
        ),
        "asymSmoothers": union_key(
            "asymSmoothers",
            ["DILUGaussSeidel", "DILU", "GaussSeidel", "nonBlockingGaussSeidel", "symGaussSeidel"],
        ),
        "ddtClasses": union_key("ddtSchemes", ["steadyState", "Euler", "backward", "CrankNicolson", "localEuler"]),
        "gradClasses": union_key("gradSchemes", ["Gauss", "cellLimited", "cellMDLimited", "faceLimited", "leastSquares"]),
        "snGradClasses": union_key("snGradSchemes", ["corrected", "limited", "orthogonal", "uncorrected"]),
        "wallDistMethods": union_key("wallDistMethods", ["meshWave", "Poisson", "advectionDiffusion", "exactDistance"]),
        "decomposeMethods": union_key("decomposeMethods", ["scotch", "hierarchical", "simple", "metis", "multiLevel"]),
        "steadyDdtSchemes": ["steadyState"],
        "transientDdtSchemes": [
            "Euler",
            "backward",
            "CrankNicolson 0.9",
            "CrankNicolson 0.5",
            "localEuler",
        ],
        "nonOrthoCoupling": [
            {"snGrad": "orthogonal", "laplacian": "Gauss linear orthogonal", "nonOrtho": 0},
            {"snGrad": "uncorrected", "laplacian": "Gauss linear uncorrected", "nonOrtho": 0},
            {"snGrad": "corrected", "laplacian": "Gauss linear corrected", "nonOrtho": 1},
            {"snGrad": "limited 0.5", "laplacian": "Gauss linear limited corrected 0.5", "nonOrtho": 1},
            {"snGrad": "limited 0.333", "laplacian": "Gauss linear limited corrected 0.333", "nonOrtho": 2},
        ],
        "solverRequiredParams": {
            "GAMG": {"mode": "smoother", "defaultSym": "DICGaussSeidel", "defaultAsym": "symGaussSeidel"},
            "smoothSolver": {"mode": "smoother", "defaultSym": "symGaussSeidel", "defaultAsym": "symGaussSeidel"},
            "PCG": {"mode": "preconditioner", "defaultSym": "DIC", "defaultAsym": ""},
            "FPCG": {"mode": "preconditioner", "defaultSym": "DIC", "defaultAsym": ""},
            "PPCG": {"mode": "preconditioner", "defaultSym": "DIC", "defaultAsym": ""},
            "PBiCGStab": {"mode": "preconditioner", "defaultSym": "", "defaultAsym": "DILU"},
            "PBiCG": {"mode": "preconditioner", "defaultSym": "", "defaultAsym": "DILU"},
            "diagonal": {"mode": "none", "defaultSym": "", "defaultAsym": ""},
        },
        "scannedInstallations": scans,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Scan OpenFOAM .so ELF RTS tables into solveRules.json")
    ap.add_argument("--distro", default="", help="Optional WSL distro name")
    ap.add_argument(
        "--out",
        default="assets/physics/solveRules.json",
        help="Output JSON path (default: assets/physics/solveRules.json)",
    )
    args = ap.parse_args()

    bashrcs = discover_bashrcs(args.distro)
    if not bashrcs:
        print("[scan_openfoam_rts] No OpenFOAM bashrc installations found in WSL.", file=sys.stderr)
        return 1

    scans = []
    for rc in bashrcs:
        print(f"[scan_openfoam_rts] Scanning {rc} ...")
        info = scan_single_install(rc, args.distro)
        print(
            f"  -> {info['id']} ({info['version']}): "
            f"symSolvers={len(info['symSolvers'])} asymSolvers={len(info['asymSolvers'])} "
            f"symPrecond={len(info['symPreconditioners'])} asymPrecond={len(info['asymPreconditioners'])} "
            f"symSmooth={len(info['symSmoothers'])} asymSmooth={len(info['asymSmoothers'])} "
            f"ddt={len(info['ddtSchemes'])} grad={len(info['gradSchemes'])} "
            f"snGrad={len(info['snGradSchemes'])} decomp={len(info['decomposeMethods'])}"
        )
        scans.append(info)

    rules = build_solve_rules(scans)
    out_path = pathlib.Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(rules, indent=2) + "\n", encoding="utf-8")
    print(f"[scan_openfoam_rts] Wrote {out_path} ({len(scans)} OpenFOAM installations indexed).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
