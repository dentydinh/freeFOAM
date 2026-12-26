import argparse
import pathlib
import re
import sys
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_INC = ROOT.parent / "sdk" / "NVIDIA_SMLib_v1.0.2" / "extracted" / "include"
DEFAULT_OUT = ROOT / "docs" / "research" / "smlib_api_catalog.md"

SM_API_CATEGORIES = [
    ("01. Context, Lifecycle & Attributes", ["SmApiGeneral.h", "SmApiTypes.h"]),
    ("02. Primitives & Parametric Solids", ["SmApiPrimitives.h"]),
    ("03. B-Rep Modeling, Sweep, Shell, Stitch & Tessellate", ["SmApiBrep.h", "SmApiTessellationParams.h"]),
    ("04. Fillets & Chamfers", ["SmApiFillets.h"]),
    ("05. Curves 2D/3D, Offset & Boolean 2D", ["SmApiCurves.h"]),
    ("06. Surfaces & Trimmed Surfaces", ["SmApiSurfaces.h", "SmApiTrimmedSurfaces.h"]),
    ("07. Intersectors (B-Rep / Plane / Curve / Surface)", ["SmApiIntersectors.h"]),
    ("08. Healing & Repair", ["SmApiHeal.h"]),
    ("09. Queries, Mass Properties, Distance & Closest Point", ["SmApiQueries.h"]),
    ("10. Polygonal Mesh Solid (SmPolyBrep / STL) API", ["SmApiPolygons.h"]),
    ("11. Native File I/O (.smb)", ["SmApiImportExport.h"]),
]

CORE_CLASSES = [
    ("SmBrep", "SMLib/SmBrep.h", "B-Rep Solid / Sheet Topology & Local Operations"),
    ("SmPolyBrep", "SMLib/SmPoly.h", "Polygonal Mesh Solid (STL I/O, Stitch, Hole Fill, Clean, Trim, Boolean)"),
    ("SmPolyMerge", "SMLib/SmPolyMerge.h", "Polygonal Boolean, Imprint & Coplanar Face Cleanup"),
    ("SmPolyDecimate", "SMLib/SmPolyDecimate.h", "Polygonal Mesh Decimation with Error Bounds"),
    ("SmBrepCutting", "SMLib/SmBrepCutting.h", "Plane / Surface / Curve B-Rep Cutting"),
    ("SmFilletExecutive", "SMLib/SmFilletExecutive.h", "Selective Edge Fillet & Chamfer Executive"),
    ("SmFeatureExecutive", "SMLib/SmFeatureExecutive.h", "Defeature & Rebuild Executive"),
    ("SmCurveFilletExecutive", "SMLib/SmCurveFilletExecutive.h", "2D/3D Curve Fillet & Corner Rounding"),
    ("SmTess", "SMLib/SmTess.h", "B-Rep to Polygon Tessellator"),
]

CLASS_DOMAIN_RULES = [
    ("B-Rep Topology & Modeling", r"^Sm(?:Brep|Body|Region|Shell|Face|Loop|Edge|Vertex|Coedge|Topology|Merge|Boolean|Cutting|Cutter|Extrude|Revolve|Sweep|Skin|Loft|Offset|Draft|Feature|Local)"),
    ("Fillets & Blends", r"^Sm(?:Fillet|Blend|Chamfer|RollBall)"),
    ("Polygonal / STL / Tessellation", r"^Sm(?:Poly|Tess|Tri|Facet|Decimate|CPoly)"),
    ("Curves & 2D Sketching", r"^Sm(?:Curve|Line|Circle|Arc|Ellipse|Conic|Spline|BSplineCurve|NurbsCurve|TrimCurve|PCurve|Wire|Profile|NL_Crv)"),
    ("Surfaces & Trimmed Surfaces", r"^Sm(?:Surface|Plane|Cylinder|Cone|Sphere|Torus|BSplineSurface|NurbsSurface|TrimSrf|Ruled|Revolved|Extruded|Swept|OffsetSurface|NL_Srf)"),
    ("Healing & Geometry Repair", r"^Sm(?:Heal|Stitch|Repair|Check|Assert|Valid)"),
    ("Intersectors & Queries", r"^Sm(?:Intersect|Dist|Closest|Mass|Prop|Bound|Extent|Box|Tree|BVH|Ray|Sample)"),
    ("Math, Vectors & Transforms", r"^(?:Sm(?:Point|Vector|Matrix|Axis|Transform|Coord|Quat|Interval|Linear|Solver)|NL_)"),
    ("Attributes, Memory, I/O & USD/OCCT Bridges", r"^(?:Sm(?:Attribute|Context|Part|Assembly|File|Stream|Mem|Array|TArray|String|Object|AObject|SAG)|Usd|Smu|Occt|Staged|Brep)"),
]


def stripComments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return text


def cleanSig(sig: str) -> str:
    sig = re.sub(r"\b(?:SMAPI_EXPORT|SM_EXPORT|SM_API_USD_EXPORT|USD_BREP_EXPORT|SMU_EXPORT|OCCT_BREP_EXPORT)\b", "", sig)
    sig = re.sub(r"\s+", " ", sig).strip()
    sig = re.sub(r"\s*\{.*$", "", sig).strip().rstrip(";").strip()
    return sig


def extractExportedFunctions(hpath: pathlib.Path, matchAnyFreeFn: bool = False):
    raw = hpath.read_text(encoding="utf-8", errors="ignore")
    lines = raw.splitlines()
    results = []
    i = 0
    n = len(lines)
    exportPat = re.compile(r"\b(?:SMAPI_EXPORT|SM_API_USD_EXPORT|USD_BREP_EXPORT|SMU_EXPORT|OCCT_BREP_EXPORT|__declspec\(dllexport\))\b")
    freeFnPat = re.compile(r"^(?:bool|void|int|ULONG|SmStatus|SmApiStatus|std::string|pxr::\w+)\s+[A-Za-z_][A-Za-z0-9_]*\s*\(")
    while i < n:
        line = lines[i]
        st = line.strip()
        isMatch = bool(exportPat.search(st)) and not st.startswith(("class ", "struct ", "enum ", "//", "/*", "*", "#", "TF_"))
        if not isMatch and matchAnyFreeFn and not st.startswith(("//", "/*", "*", "#")):
            isMatch = bool(freeFnPat.match(st))
        if isMatch:
            startLine = i + 1
            buf = [line]
            j = i + 1
            while j < n:
                comb = stripComments("\n".join(buf))
                if ";" in comb or "{" in comb:
                    break
                buf.append(lines[j])
                j += 1
                if j - i > 60:
                    break
            sig = cleanSig(stripComments("\n".join(buf)))
            mName = re.search(r"([A-Za-z_][A-Za-z0-9_:~]*)\s*\(", sig)
            if mName and not sig.startswith(("class ", "struct ", "template", "typedef", "#")):
                results.append((startLine, mName.group(1), sig))
            i = j
        else:
            i += 1
    return results


def extractClassPublicMethods(hpath: pathlib.Path, className: str):
    raw = hpath.read_text(encoding="utf-8", errors="ignore")
    m = re.search(rf"\bclass\s+(?:[A-Z0-9_]+EXPORT\s+)?{re.escape(className)}\b(?:\s+final)?\s*(?::[^{{;]*)?\{{", raw)
    if not m:
        return []
    pos = m.end()
    depth = 1
    endPos = pos
    while endPos < len(raw) and depth > 0:
        c = raw[endPos]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        endPos += 1
    body = raw[pos : endPos - 1]
    baseLine = raw[:pos].count("\n") + 1
    inPublic = False
    methods = []
    lines = body.splitlines()
    i = 0
    while i < len(lines):
        ln = lines[i]
        st = ln.strip()
        if re.match(r"^public\s*:", st):
            inPublic = True
            i += 1
            continue
        if re.match(r"^(?:protected|private)\s*:", st):
            inPublic = False
            i += 1
            continue
        if not inPublic or st.startswith(("//", "/*", "*", "#", "friend ", "typedef ", "using ", "enum ")):
            i += 1
            continue
        clean = stripComments(st).strip()
        if not clean:
            i += 1
            continue
        hasParen = "(" in clean or (i + 1 < len(lines) and "(" in lines[i + 1] and re.match(r"^(?:virtual\s+|static\s+|inline\s+)?(?:const\s+)?[A-Za-z_]", clean))
        if hasParen:
            startLn = baseLine + i
            buf = [ln]
            j = i + 1
            while j < len(lines):
                comb = stripComments("\n".join(buf))
                if ";" in comb or "{" in comb:
                    break
                buf.append(lines[j])
                j += 1
                if j - i > 30:
                    break
            sig = cleanSig(stripComments("\n".join(buf)))
            mFn = re.search(r"([A-Za-z_~][A-Za-z0-9_]*)\s*\(", sig)
            if mFn and mFn.group(1) not in (className, f"~{className}", "operator", "SM_REF", "SM_REF2"):
                if "operator " not in sig and "operator(" not in sig and "operator=" not in sig:
                    methods.append((startLn, mFn.group(1), sig))
            i = j
            continue
        i += 1
    return methods


def extractAllClasses(incDir: pathlib.Path):
    byDomain = defaultdict(list)
    seen = set()
    for hpath in sorted(incDir.rglob("*.h")):
        rel = hpath.relative_to(incDir).as_posix()
        raw = hpath.read_text(encoding="utf-8", errors="ignore")
        for m in re.finditer(r"(?:^|\n)\s*class\s+(?:[A-Z0-9_]+EXPORT\s+)?([A-Za-z_][A-Za-z0-9_]*)\b(?:\s+final)?\s*(?::|\{)", raw):
            cname = m.group(1)
            if cname in seen:
                continue
            seen.add(cname)
            ln = raw[:m.start()].count("\n") + 1
            domain = "Other Utilities"
            for dname, pat in CLASS_DOMAIN_RULES:
                if re.search(pat, cname):
                    domain = dname
                    break
            byDomain[domain].append((cname, f"{rel}:{ln}"))
    return byDomain


def compactSig(sig: str, maxLen: int = 180) -> str:
    s = sig.replace("|", "\\|")
    if len(s) > maxLen:
        return s[: maxLen - 3] + "..."
    return s


def generateCatalog(incDir: pathlib.Path, outPath: pathlib.Path) -> tuple[int, int, int]:
    out = []
    out.append("# NVIDIA SMLib v1.0.2 — Danh mục & Phân loại Toàn bộ API")
    out.append("")
    out.append(f"- **Nguồn SDK (Read-Only)**: `{incDir.as_posix()}`")
    out.append("- **Công cụ tra cứu nhanh**: `python scripts/smlibApiCatalog.py --search <từ_khóa>` (hoặc `--regen` để cập nhật lại danh mục).")
    out.append("")

    totalSmApi = 0
    smApiSections = []
    for title, headers in SM_API_CATEGORIES:
        rows = []
        for hname in headers:
            hp = incDir / "SM_API" / hname
            if not hp.exists():
                continue
            for ln, name, sig in extractExportedFunctions(hp):
                rows.append((name, f"SM_API/{hname}:{ln}", sig))
        totalSmApi += len(rows)
        smApiSections.append((title, rows))

    bridgeSections = []
    totalBridge = 0
    for title, subDir, freeMode in [
        ("12. USD B-Rep High-Level API (SM_API_USD)", "SM_API_USD", False),
        ("13. USD B-Rep Utilities (USD_BREP_UTILS)", "USD_BREP_UTILS", False),
        ("14. OCCT B-Rep Import/Export Bridges (OCCT_BREP_IMPORT / EXPORT)", "OCCT_BREP_IMPORT", True),
        ("15. OCCT B-Rep Export Writers (OCCT_BREP_EXPORT)", "OCCT_BREP_EXPORT", True),
    ]:
        rows = []
        dpath = incDir / subDir
        if dpath.is_dir():
            for hp in sorted(dpath.glob("*.h")):
                for ln, name, sig in extractExportedFunctions(hp, matchAnyFreeFn=freeMode):
                    rows.append((name, f"{subDir}/{hp.name}:{ln}", sig))
        totalBridge += len(rows)
        bridgeSections.append((title, rows))

    classSections = []
    totalCoreMethods = 0
    for cname, relPath, desc in CORE_CLASSES:
        hp = incDir / relPath
        methods = extractClassPublicMethods(hp, cname) if hp.exists() else []
        totalCoreMethods += len(methods)
        classSections.append((cname, relPath, desc, methods))

    classesByDomain = extractAllClasses(incDir)
    totalClasses = sum(len(v) for v in classesByDomain.values())

    out.append("## Tổng quan Phân hệ")
    out.append("")
    out.append("| Nhóm API | Số lượng | Mục đích chính |")
    out.append("| :--- | :---: | :--- |")
    out.append(f"| `SM_API` (`SmApi*` C/C++ High-Level) | **{totalSmApi}** hàm | API chính thức cấp cao cho CAD B-Rep, 2D Curves, Fillet, Heal, Query, PolyBrep |")
    out.append(f"| `SM_API_USD` / `USD_BREP_UTILS` / `OCCT_BREP_*` | **{totalBridge}** hàm | Cầu nối USD (`.usda`/`.usdc`) và OCCT (`.brep` ASCII/Binary) |")
    out.append(f"| Core C++ Classes (`SmBrep`, `SmPolyBrep`, `SmTess`, ...) | **{totalCoreMethods}** methods | Lớp lõi khi cần điều khiển sâu hơn `SmApi*` |")
    out.append(f"| Toàn bộ C++ Classes trong SDK | **{totalClasses}** classes | Đầy đủ chỉ mục theo 9 nhóm chức năng |")
    out.append("")

    out.append("## Phần I — Toàn bộ `SM_API` High-Level Functions (`SmApi*`)")
    out.append("")
    for title, rows in smApiSections:
        out.append(f"### {title} ({len(rows)} hàm)")
        out.append("")
        out.append("| Hàm | Vị trí Header | Signature |")
        out.append("| :--- | :--- | :--- |")
        for name, loc, sig in rows:
            out.append(f"| `{name}` | `{loc}` | `{compactSig(sig)}` |")
        out.append("")

    out.append("## Phần II — USD & OCCT Bridge APIs")
    out.append("")
    for title, rows in bridgeSections:
        if not rows:
            continue
        out.append(f"### {title} ({len(rows)} hàm)")
        out.append("")
        out.append("| Hàm | Vị trí Header | Signature |")
        out.append("| :--- | :--- | :--- |")
        for name, loc, sig in rows:
            out.append(f"| `{name}` | `{loc}` | `{compactSig(sig)}` |")
        out.append("")

    out.append("## Phần III — Các Lớp C++ Lõi (`SMLib/*.h`) & Public Methods")
    out.append("")
    for cname, relPath, desc, methods in classSections:
        out.append(f"### `{cname}` — {desc} (`{relPath}`, {len(methods)} methods)")
        out.append("")
        out.append("| Method | Dòng | Signature |")
        out.append("| :--- | :---: | :--- |")
        for ln, name, sig in methods:
            out.append(f"| `{name}` | `L{ln}` | `{compactSig(sig, 160)}` |")
        out.append("")

    out.append("## Phần IV — Chỉ mục Toàn bộ C++ Classes trong SDK theo Nhóm Chức năng")
    out.append("")
    for dname, _ in CLASS_DOMAIN_RULES:
        items = sorted(classesByDomain.get(dname, []))
        if not items:
            continue
        out.append(f"### {dname} ({len(items)} classes)")
        out.append("")
        out.append(", ".join(f"`{c}` (`{loc}`)" for c, loc in items))
        out.append("")
    otherItems = sorted(classesByDomain.get("Other Utilities", []))
    if otherItems:
        out.append(f"### Other Utilities ({len(otherItems)} classes)")
        out.append("")
        out.append(", ".join(f"`{c}` (`{loc}`)" for c, loc in otherItems))
        out.append("")

    outPath.parent.mkdir(parents=True, exist_ok=True)
    outPath.write_text("\n".join(out), encoding="utf-8")
    return totalSmApi, totalBridge, totalCoreMethods


def searchCatalog(catalogPath: pathlib.Path, query: str, limit: int) -> int:
    if not catalogPath.is_file():
        print(f"Missing catalog: {catalogPath}")
        return 1
    q = query.lower()
    curSection = ""
    hits = 0
    for lineno, line in enumerate(catalogPath.read_text(encoding="utf-8").splitlines(), 1):
        if line.startswith("## ") or line.startswith("### "):
            curSection = line.lstrip("# ").strip()
            continue
        if q in line.lower():
            print(f"[{curSection}] L{lineno}: {line}")
            hits += 1
            if hits >= limit:
                break
    print(f"Total matches shown: {hits}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--inc", type=pathlib.Path, default=DEFAULT_INC)
    ap.add_argument("--out", type=pathlib.Path, default=DEFAULT_OUT)
    ap.add_argument("--regen", action="store_true")
    ap.add_argument("--search", type=str, default="")
    ap.add_argument("--limit", type=int, default=40)
    args = ap.parse_args()

    if args.search:
        return searchCatalog(args.out, args.search, args.limit)

    nSm, nBr, nCls = generateCatalog(args.inc, args.out)
    print(f"Generated {args.out}: SM_API={nSm}, Bridges={nBr}, CoreMethods={nCls}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
