#include "vtkMeshBridge.hpp"
#include "openfoamFastSkin.hpp"
#ifdef FREEFOAM_WITH_OPENMP
#include <omp.h>
#endif
#include "cadmEncoder.hpp"
#include "engineCommon.hpp"
#ifndef EIGEN_MPL2_ONLY
#define EIGEN_MPL2_ONLY
#endif
#include <Eigen/Dense>

#include <algorithm>
#include <cctype>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <limits>
#include <map>
#include <mutex>
#include <sstream>
#include <unordered_map>
#include <unordered_set>
#include <tuple>

#ifdef FREEFOAM_WITH_VTK
#include <vtkCell.h>
#include <vtkCellArray.h>
#include <vtkCellData.h>
#include <vtkCellDataToPointData.h>
#include <vtkCompositeDataIterator.h>
#include <vtkCompositeDataSet.h>
#include <vtkDataArray.h>
#include <vtkDataSet.h>
#include <vtkDoubleArray.h>
#include <vtkExtractGeometry.h>
#include <vtkFLUENTReader.h>
#include <vtkFeatureEdges.h>
#include <vtkGenericCell.h>
#include <vtkGenericDataObjectReader.h>
#include <vtkGeometryFilter.h>
#include <vtkIdList.h>
#include <vtkIdTypeArray.h>
#include <vtkOutputWindow.h>
#include <vtkInformation.h>
#include <vtkMassProperties.h>
#include <vtkMeshQuality.h>
#include <vtkMultiBlockDataSet.h>
#include <vtkNew.h>
#include <vtkOpenFOAMReader.h>
#include <vtkImplicitBoolean.h>
#include <vtkPlane.h>
#include <vtkPlaneCutter.h>
#include <vtkPointData.h>
#include <vtkPolyData.h>
#include <vtkSMPTools.h>
#include <vtkSTLReader.h>
#include <vtkSmartPointer.h>
#include <vtkTriangleFilter.h>
#include <vtkUnstructuredGrid.h>
#include <vtkXMLPolyDataReader.h>
#include <vtkXMLUnstructuredGridReader.h>
#ifdef FREEFOAM_WITH_VTK_PARALLEL
#include <vtkPOpenFOAMReader.h>
#endif
#ifdef FREEFOAM_WITH_VTK_FLUENTCFF
#include <vtkFLUENTCFFReader.h>
#endif
#ifdef FREEFOAM_WITH_VTK_CGNS
#include <vtkCGNSReader.h>
#endif
#endif

namespace fs = std::filesystem;

namespace ff {

namespace {

std::string lower_str(std::string s) {
    return lowerStr(std::move(s));
}

bool starts_with_icase(const std::string& s, const char* prefix) {
    const std::string ls = lower_str(s);
    const std::string lp = lower_str(prefix);
    return ls.rfind(lp, 0) == 0;
}

std::string normalize_patch_name(const std::string& raw) {
    std::string s = raw;
    for (const char* pfx : {"patch/", "boundary/", "defaultRegion/"}) {
        if (starts_with_icase(s, pfx)) {
            s = s.substr(std::char_traits<char>::length(pfx));
        }
    }
    return s;
}

bool is_excluded_patch(const std::string& name) {
    const std::string n = lower_str(normalize_patch_name(name));
    return n.empty() || n == "internalmesh" || n.rfind("procboundary", 0) == 0;
}

std::vector<fs::path> collect_processor_dirs(const fs::path& case_dir) {
    std::vector<std::pair<int, fs::path>> indexed;
    std::error_code ec;
    if (!fs::is_directory(case_dir, ec)) return {};
    for (const auto& entry : fs::directory_iterator(case_dir, ec)) {
        if (!entry.is_directory(ec)) continue;
        std::string name = entry.path().filename().string();
        if (name.rfind("processor", 0) == 0 && name.size() > 9 &&
            std::all_of(name.begin() + 9, name.end(), [](unsigned char c) { return std::isdigit(c); })) {
            try {
                indexed.emplace_back(std::stoi(name.substr(9)), entry.path());
            } catch (...) {
            }
        }
    }
    std::sort(indexed.begin(), indexed.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    std::vector<fs::path> dirs;
    dirs.reserve(indexed.size());
    for (auto& item : indexed) dirs.push_back(std::move(item.second));
    return dirs;
}

int count_processor_dirs(const fs::path& case_dir) {
    return static_cast<int>(collect_processor_dirs(case_dir).size());
}

struct OwnerHeaderCounts {
    uint64_t n_points = 0;
    uint64_t n_cells = 0;
    uint64_t nFaces = 0;
    uint64_t n_internal_faces = 0;
};

uint64_t extract_owner_note_u64(const std::string& head, const char* key) {
    const size_t key_len = std::char_traits<char>::length(key);
    size_t search_from = 0;
    while (true) {
        const auto pos = head.find(key, search_from);
        if (pos == std::string::npos) return 0;
        const bool boundary_ok = (pos == 0) || !std::isalnum(static_cast<unsigned char>(head[pos - 1]));
        if (boundary_ok) {
            size_t i = pos + key_len;
            while (i < head.size() && (head[i] == ' ' || head[i] == '\t')) ++i;
            size_t end = i;
            while (end < head.size() && std::isdigit(static_cast<unsigned char>(head[end]))) ++end;
            if (end > i) {
                try {
                    return std::stoull(head.substr(i, end - i));
                } catch (...) {
                    return 0;
                }
            }
        }
        search_from = pos + key_len;
    }
}

void scan_owner_exact_counts(const fs::path& owner_path, const std::string& head, OwnerHeaderCounts& counts) {
    const bool is_binary = head.find("format") != std::string::npos &&
        head.find("binary") != std::string::npos &&
        head.find("ascii") == std::string::npos;
    std::ifstream ifs(owner_path, std::ios::binary);
    if (!ifs) return;
    std::error_code ec;
    const auto fsize = fs::file_size(owner_path, ec);
    if (ec || fsize == 0 || fsize > 1024ULL * 1024ULL * 1024ULL) return;
    std::string data(static_cast<size_t>(fsize), '\0');
    ifs.read(data.data(), static_cast<std::streamsize>(data.size()));
    const size_t n = static_cast<size_t>(ifs.gcount());
    size_t pos = data.find("FoamFile");
    if (pos != std::string::npos) {
        size_t ob = data.find('{', pos);
        if (ob != std::string::npos) {
            int d = 1;
            size_t j = ob + 1;
            while (j < n && d > 0) {
                if (data[j] == '{') ++d;
                else if (data[j] == '}') --d;
                ++j;
            }
            pos = j;
        }
    } else {
        pos = 0;
    }
    auto skipWsAndComments = [&](size_t& p) {
        while (p < n) {
            if (std::isspace(static_cast<unsigned char>(data[p]))) {
                ++p;
            } else if (p + 1 < n && data[p] == '/' && data[p + 1] == '/') {
                p += 2;
                while (p < n && data[p] != '\n') ++p;
            } else if (p + 1 < n && data[p] == '/' && data[p + 1] == '*') {
                p += 2;
                while (p + 1 < n && !(data[p] == '*' && data[p + 1] == '/')) ++p;
                if (p + 1 < n) p += 2;
                else p = n;
            } else {
                break;
            }
        }
    };
    skipWsAndComments(pos);
    uint64_t listCount = 0;
    bool hasCount = false;
    while (pos < n && std::isdigit(static_cast<unsigned char>(data[pos]))) {
        listCount = listCount * 10ULL + static_cast<uint64_t>(data[pos] - '0');
        hasCount = true;
        ++pos;
    }
    skipWsAndComments(pos);
    if (pos >= n || data[pos] != '(') return;
    ++pos;
    if (hasCount && counts.nFaces == 0) counts.nFaces = listCount;
    int64_t maxCell = -1;
    if (is_binary) {
        const size_t avail = n - pos;
        const size_t expected4 = static_cast<size_t>(listCount) * 4ULL;
        const size_t expected8 = static_cast<size_t>(listCount) * 8ULL;
        if (hasCount && avail >= expected8 && head.find("label=64") != std::string::npos) {
            const int64_t* arr = reinterpret_cast<const int64_t*>(data.data() + pos);
            for (uint64_t i = 0; i < listCount; ++i) {
                if (arr[i] > maxCell) maxCell = arr[i];
            }
        } else if (hasCount && avail >= expected4) {
            const int32_t* arr = reinterpret_cast<const int32_t*>(data.data() + pos);
            for (uint64_t i = 0; i < listCount; ++i) {
                if (static_cast<int64_t>(arr[i]) > maxCell) maxCell = arr[i];
            }
        }
    } else {
        uint64_t parsed = 0;
        while (pos < n) {
            const unsigned char ch = static_cast<unsigned char>(data[pos]);
            if (ch == ')') break;
            if (ch >= '0' && ch <= '9') {
                int64_t v = 0;
                while (pos < n && data[pos] >= '0' && data[pos] <= '9') {
                    v = v * 10 + (data[pos] - '0');
                    ++pos;
                }
                if (v > maxCell) maxCell = v;
                ++parsed;
            } else {
                ++pos;
            }
        }
        if (counts.nFaces == 0 && parsed > 0) counts.nFaces = parsed;
    }
    if (maxCell >= 0) counts.n_cells = static_cast<uint64_t>(maxCell + 1);
}

OwnerHeaderCounts read_owner_header_counts(const fs::path& owner_path) {
    OwnerHeaderCounts counts;
    std::ifstream ifs(owner_path, std::ios::binary);
    if (!ifs) return counts;
    std::string head(4096, '\0');
    ifs.read(head.data(), static_cast<std::streamsize>(head.size()));
    head.resize(static_cast<size_t>(ifs.gcount()));
    counts.n_points = extract_owner_note_u64(head, "nPoints:");
    counts.n_cells = extract_owner_note_u64(head, "nCells:");
    counts.nFaces = extract_owner_note_u64(head, "nFaces:");
    counts.n_internal_faces = extract_owner_note_u64(head, "nInternalFaces:");
    if (counts.n_cells == 0) {
        scan_owner_exact_counts(owner_path, head, counts);
    }
    return counts;
}

OwnerHeaderCounts estimate_openfoam_counts(const fs::path& case_dir, bool decomposed) {
    if (!decomposed) {
        return read_owner_header_counts(case_dir / "constant" / "polyMesh" / "owner");
    }
    OwnerHeaderCounts total;
    for (const auto& proc_dir : collect_processor_dirs(case_dir)) {
        const OwnerHeaderCounts c = read_owner_header_counts(proc_dir / "constant" / "polyMesh" / "owner");
        total.n_points += c.n_points;
        total.n_cells += c.n_cells;
        total.nFaces += c.nFaces;
        total.n_internal_faces += c.n_internal_faces;
    }
    return total;
}

std::string next_foam_token(const std::string& src, size_t& pos) {
    const size_t n = src.size();
    while (pos < n) {
        while (pos < n && std::isspace(static_cast<unsigned char>(src[pos]))) ++pos;
        if (pos + 1 < n && src[pos] == '/' && src[pos + 1] == '/') {
            pos += 2;
            while (pos < n && src[pos] != '\n') ++pos;
            continue;
        }
        if (pos + 1 < n && src[pos] == '/' && src[pos + 1] == '*') {
            pos += 2;
            while (pos + 1 < n && !(src[pos] == '*' && src[pos + 1] == '/')) ++pos;
            if (pos + 1 < n) pos += 2;
            else pos = n;
            continue;
        }
        break;
    }
    if (pos >= n) return {};
    const char c = src[pos];
    if (c == '{' || c == '}' || c == '(' || c == ')' || c == ';') {
        ++pos;
        return std::string(1, c);
    }
    if (c == '"') {
        ++pos;
        std::string out;
        while (pos < n && src[pos] != '"') {
            if (src[pos] == '\\' && pos + 1 < n) {
                ++pos;
            }
            out.push_back(src[pos++]);
        }
        if (pos < n && src[pos] == '"') ++pos;
        return out;
    }
    const size_t start = pos;
    while (pos < n) {
        const char ch = src[pos];
        if (std::isspace(static_cast<unsigned char>(ch)) ||
            ch == '{' || ch == '}' || ch == '(' || ch == ')' || ch == ';') {
            break;
        }
        if (pos + 1 < n && ch == '/' && (src[pos + 1] == '/' || src[pos + 1] == '*')) {
            break;
        }
        ++pos;
    }
    return src.substr(start, pos - start);
}

void skip_foam_braced_block(const std::string& src, size_t& pos) {
    int depth = 1;
    while (depth > 0) {
        const std::string tok = next_foam_token(src, pos);
        if (tok.empty()) break;
        if (tok == "{") ++depth;
        else if (tok == "}") --depth;
    }
}

std::vector<MeshPatchStats> parse_polymesh_boundary_file(const fs::path& boundary_path) {
    std::vector<MeshPatchStats> out;
    std::ifstream ifs(boundary_path, std::ios::binary);
    if (!ifs) return out;
    std::ostringstream ss;
    ss << ifs.rdbuf();
    const std::string src = ss.str();

    size_t pos = 0;
    while (true) {
        const std::string tok = next_foam_token(src, pos);
        if (tok.empty()) return out;
        if (tok == "(") break;
        if (tok == "{") skip_foam_braced_block(src, pos);
    }

    while (true) {
        const std::string pname = next_foam_token(src, pos);
        if (pname.empty() || pname == ")") break;
        if (pname == ";") continue;
        const std::string open = next_foam_token(src, pos);
        if (open != "{") {
            if (open.empty() || open == ")") break;
            continue;
        }

        std::string ptype;
        uint64_t nfaces = 0;
        while (true) {
            const std::string key = next_foam_token(src, pos);
            if (key.empty() || key == "}") break;
            if (key == ";") continue;
            if (key == "{") {
                skip_foam_braced_block(src, pos);
                continue;
            }
            std::string first_val;
            int paren_depth = 0;
            while (true) {
                const std::string v = next_foam_token(src, pos);
                if (v.empty() || v == "}") break;
                if (v == "{") {
                    skip_foam_braced_block(src, pos);
                    break;
                }
                if (v == "(") {
                    ++paren_depth;
                    continue;
                }
                if (v == ")") {
                    if (paren_depth > 0) --paren_depth;
                    continue;
                }
                if (v == ";" && paren_depth == 0) break;
                if (first_val.empty()) first_val = v;
            }
            if (key == "type" && !first_val.empty()) {
                ptype = first_val;
            } else if (key == "nFaces" && !first_val.empty()) {
                try {
                    nfaces = std::stoull(first_val);
                } catch (...) {
                    nfaces = 0;
                }
            }
        }

        const std::string low_type = lower_str(ptype);
        if (!is_excluded_patch(pname) && low_type != "processor" && low_type != "processorcyclic") {
            MeshPatchStats item;
            item.name = normalize_patch_name(pname);
            item.patchType = std::move(ptype);
            item.nFaces = nfaces;
            out.push_back(std::move(item));
        }
    }
    return out;
}

std::map<std::string, MeshPatchStats> load_openfoam_boundary_details(const fs::path& case_dir, bool decomposed) {
    std::map<std::string, MeshPatchStats> details;
    if (!decomposed) {
        for (auto& item : parse_polymesh_boundary_file(case_dir / "constant" / "polyMesh" / "boundary")) {
            details[item.name] = std::move(item);
        }
        return details;
    }
    for (const auto& proc_dir : collect_processor_dirs(case_dir)) {
        for (auto& item : parse_polymesh_boundary_file(proc_dir / "constant" / "polyMesh" / "boundary")) {
            auto it = details.find(item.name);
            if (it == details.end()) {
                details.emplace(item.name, std::move(item));
            } else {
                if (it->second.patchType.empty() && !item.patchType.empty()) {
                    it->second.patchType = item.patchType;
                }
                it->second.nFaces += item.nFaces;
            }
        }
    }
    return details;
}

#ifdef FREEFOAM_WITH_VTK
uint64_t pack_edge_key(uint32_t a, uint32_t b) {
    return packEdgeKey(a, b);
}

void compute_newell_normal(const std::vector<std::array<double, 3>>& poly, float out_n[3]) {
    Eigen::Vector3d n = Eigen::Vector3d::Zero();
    const size_t m = poly.size();
    for (size_t i = 0; i < m; ++i) {
        const auto& a = poly[i];
        const auto& b = poly[(i + 1) % m];
        n.x() += (a[1] - b[1]) * (a[2] + b[2]);
        n.y() += (a[2] - b[2]) * (a[0] + b[0]);
        n.z() += (a[0] - b[0]) * (a[1] + b[1]);
    }
    const double len = n.norm();
    Eigen::Vector3f nf = Eigen::Vector3f::UnitZ();
    if (len > 1e-12) {
        nf = (n / len).cast<float>();
    }
    out_n[0] = nf.x();
    out_n[1] = nf.y();
    out_n[2] = nf.z();
}

void append_polydata_to_cadm(
    vtkPolyData* raw_pd,
    CadmMeshData& out,
    uint32_t face_id,
    bool flat_shaded,
    bool emit_edges,
    const std::string& scalar_name
) {
    if (!raw_pd || raw_pd->GetNumberOfPoints() == 0 || raw_pd->GetNumberOfCells() == 0) return;

    vtkSmartPointer<vtkPolyData> pd = raw_pd;
    vtkDataArray* cell_scalar = nullptr;
    vtkDataArray* pt_scalar = nullptr;
    if (!scalar_name.empty()) {
        cell_scalar = pd->GetCellData()->GetArray(scalar_name.c_str());
        pt_scalar = pd->GetPointData()->GetArray(scalar_name.c_str());
        if (!flat_shaded && !pt_scalar && cell_scalar) {
            vtkNew<vtkCellDataToPointData> c2p;
            c2p->SetInputData(pd);
            c2p->PassCellDataOff();
            c2p->Update();
            if (auto* sp = vtkPolyData::SafeDownCast(c2p->GetOutput())) {
                pd = sp;
                pt_scalar = pd->GetPointData()->GetArray(scalar_name.c_str());
            }
        }
    }

    std::unordered_set<uint64_t> seen_edges;
    vtkNew<vtkIdList> cell_pts;
    const vtkIdType nc = pd->GetNumberOfCells();

    if (flat_shaded) {
        std::vector<std::array<double, 3>> poly;
        poly.reserve(16);
        double p[3];
        float fn[3];

        for (vtkIdType c = 0; c < nc; ++c) {
            pd->GetCellPoints(c, cell_pts);
            const vtkIdType m = cell_pts->GetNumberOfIds();
            if (m < 3) continue;

            poly.clear();
            for (vtkIdType k = 0; k < m; ++k) {
                pd->GetPoint(cell_pts->GetId(k), p);
                poly.push_back({p[0], p[1], p[2]});
            }
            compute_newell_normal(poly, fn);

            const uint32_t vbase = out.numVerts();
            const float c_val = cell_scalar ? static_cast<float>(cell_scalar->GetComponent(c, 0)) : 0.0f;
            for (vtkIdType k = 0; k < m; ++k) {
                const auto& pt = poly[static_cast<size_t>(k)];
                out.positions.push_back(static_cast<float>(pt[0]));
                out.positions.push_back(static_cast<float>(pt[1]));
                out.positions.push_back(static_cast<float>(pt[2]));
                out.normals.push_back(fn[0]);
                out.normals.push_back(fn[1]);
                out.normals.push_back(fn[2]);
                if (cell_scalar) {
                    out.scalars.push_back(c_val);
                } else if (pt_scalar) {
                    out.scalars.push_back(static_cast<float>(pt_scalar->GetComponent(cell_pts->GetId(k), 0)));
                }
            }

            for (vtkIdType k = 1; k + 1 < m; ++k) {
                out.indices.push_back(vbase);
                out.indices.push_back(vbase + static_cast<uint32_t>(k));
                out.indices.push_back(vbase + static_cast<uint32_t>(k + 1));
                if (face_id > 0) out.triFaceIds.push_back(face_id);
            }

            if (emit_edges) {
                for (vtkIdType k = 0; k < m; ++k) {
                    const uint32_t orig_a = static_cast<uint32_t>(cell_pts->GetId(k));
                    const uint32_t orig_b = static_cast<uint32_t>(cell_pts->GetId((k + 1) % m));
                    if (seen_edges.insert(pack_edge_key(orig_a, orig_b)).second) {
                        out.edgeIndices.push_back(vbase + static_cast<uint32_t>(k));
                        out.edgeIndices.push_back(vbase + static_cast<uint32_t>((k + 1) % m));
                    }
                }
            }
        }
        return;
    }

    const uint32_t vbase = out.numVerts();
    const vtkIdType np = pd->GetNumberOfPoints();
    out.positions.reserve(out.positions.size() + static_cast<size_t>(np) * 3);
    if (pt_scalar) out.scalars.reserve(out.scalars.size() + static_cast<size_t>(np));
    double p[3];
    for (vtkIdType i = 0; i < np; ++i) {
        pd->GetPoint(i, p);
        out.positions.push_back(static_cast<float>(p[0]));
        out.positions.push_back(static_cast<float>(p[1]));
        out.positions.push_back(static_cast<float>(p[2]));
        if (pt_scalar) {
            out.scalars.push_back(static_cast<float>(pt_scalar->GetComponent(i, 0)));
        }
    }
    for (vtkIdType c = 0; c < nc; ++c) {
        pd->GetCellPoints(c, cell_pts);
        const vtkIdType m = cell_pts->GetNumberOfIds();
        if (m < 3) continue;
        const uint32_t v0 = vbase + static_cast<uint32_t>(cell_pts->GetId(0));
        for (vtkIdType k = 1; k + 1 < m; ++k) {
            out.indices.push_back(v0);
            out.indices.push_back(vbase + static_cast<uint32_t>(cell_pts->GetId(k)));
            out.indices.push_back(vbase + static_cast<uint32_t>(cell_pts->GetId(k + 1)));
            if (face_id > 0) out.triFaceIds.push_back(face_id);
        }
        if (emit_edges) {
            for (vtkIdType k = 0; k < m; ++k) {
                const uint32_t ea = vbase + static_cast<uint32_t>(cell_pts->GetId(k));
                const uint32_t eb = vbase + static_cast<uint32_t>(cell_pts->GetId((k + 1) % m));
                if (seen_edges.insert(pack_edge_key(ea, eb)).second) {
                    out.edgeIndices.push_back(ea);
                    out.edgeIndices.push_back(eb);
                }
            }
        }
    }
}

void collect_named_patches(
    vtkDataObject* obj,
    const std::string& inherited_name,
    std::map<std::string, std::vector<vtkSmartPointer<vtkPolyData>>>& out
) {
    if (!obj) return;
    if (auto* pd = vtkPolyData::SafeDownCast(obj)) {
        if (pd->GetNumberOfCells() > 0 && !is_excluded_patch(inherited_name)) {
            out[normalize_patch_name(inherited_name)].push_back(pd);
        }
        return;
    }
    if (auto* mb = vtkMultiBlockDataSet::SafeDownCast(obj)) {
        for (unsigned int i = 0; i < mb->GetNumberOfBlocks(); ++i) {
            vtkDataObject* child = mb->GetBlock(i);
            if (!child) continue;
            const char* cname = mb->GetMetaData(i) ? mb->GetMetaData(i)->Get(vtkCompositeDataSet::NAME()) : nullptr;
            std::string raw = cname ? std::string(cname) : std::string();
            const std::string low = lower_str(normalize_patch_name(raw));
            if (low == "internalmesh" || low.rfind("procboundary", 0) == 0) continue;

            std::string next_name = inherited_name;
            const bool is_container =
                low.empty() ||
                low == "boundary" ||
                low == "patches" ||
                low == "defaultregion" ||
                (low.rfind("processor", 0) == 0 && !inherited_name.empty());
            if (!is_container) {
                next_name = normalize_patch_name(raw);
            }
            collect_named_patches(child, next_name, out);
        }
    }
}

template <typename Fn>
void for_each_dataset(vtkDataObject* obj, Fn&& fn) {
    if (!obj) return;
    if (auto* ds = vtkDataSet::SafeDownCast(obj)) {
        if (ds->GetNumberOfCells() > 0) fn(ds);
        return;
    }
    if (auto* cds = vtkCompositeDataSet::SafeDownCast(obj)) {
        auto it = vtkSmartPointer<vtkCompositeDataIterator>::Take(cds->NewIterator());
        it->SkipEmptyNodesOn();
        for (it->InitTraversal(); !it->IsDoneWithTraversal(); it->GoToNextItem()) {
            if (auto* leaf = vtkDataSet::SafeDownCast(it->GetCurrentDataObject())) {
                if (leaf->GetNumberOfCells() > 0) fn(leaf);
            }
        }
    }
}

void count_dataset_totals(vtkDataObject* obj, uint64_t& cells, uint64_t& points) {
    for_each_dataset(obj, [&](vtkDataSet* ds) {
        cells += static_cast<uint64_t>(ds->GetNumberOfCells());
        points += static_cast<uint64_t>(ds->GetNumberOfPoints());
    });
}

double compute_polydata_area(vtkPolyData* pd) {
    if (!pd || pd->GetNumberOfCells() == 0) return 0.0;
    vtkNew<vtkIdList> cell_pts;
    double area_sum = 0.0;
    double p0[3], pa[3], pb[3];
    const vtkIdType nc = pd->GetNumberOfCells();
    for (vtkIdType c = 0; c < nc; ++c) {
        pd->GetCellPoints(c, cell_pts);
        const vtkIdType m = cell_pts->GetNumberOfIds();
        if (m < 3) continue;
        pd->GetPoint(cell_pts->GetId(0), p0);
        Eigen::Vector3d s = Eigen::Vector3d::Zero();
        const Eigen::Vector3d v0(p0[0], p0[1], p0[2]);
        for (vtkIdType k = 1; k + 1 < m; ++k) {
            pd->GetPoint(cell_pts->GetId(k), pa);
            pd->GetPoint(cell_pts->GetId(k + 1), pb);
            const Eigen::Vector3d va(pa[0] - v0.x(), pa[1] - v0.y(), pa[2] - v0.z());
            const Eigen::Vector3d vb(pb[0] - v0.x(), pb[1] - v0.y(), pb[2] - v0.z());
            s += va.cross(vb);
        }
        area_sum += 0.5 * s.norm();
    }
    return area_sum;
}

void mergeCadmData(CadmMeshData& dst, const CadmMeshData& src) {
    if (src.numVerts() == 0 || src.indices.empty()) return;
    const uint32_t vbase = dst.numVerts();
    dst.positions.insert(dst.positions.end(), src.positions.begin(), src.positions.end());
    dst.normals.insert(dst.normals.end(), src.normals.begin(), src.normals.end());
    dst.scalars.insert(dst.scalars.end(), src.scalars.begin(), src.scalars.end());
    dst.triFaceIds.insert(dst.triFaceIds.end(), src.triFaceIds.begin(), src.triFaceIds.end());
    dst.indices.reserve(dst.indices.size() + src.indices.size());
    for (uint32_t idx : src.indices) dst.indices.push_back(vbase + idx);
    dst.edgeIndices.reserve(dst.edgeIndices.size() + src.edgeIndices.size());
    for (uint32_t idx : src.edgeIndices) dst.edgeIndices.push_back(vbase + idx);
}

void attachOrigCellIds(vtkDataObject* obj) {
    for_each_dataset(obj, [](vtkDataSet* ds) {
        if (!ds) return;
        const vtkIdType nc = ds->GetNumberOfCells();
        if (nc <= 0 || ds->GetCellData()->GetArray("ffCellId")) return;
        vtkNew<vtkIdTypeArray> arr;
        arr->SetName("ffCellId");
        arr->SetNumberOfTuples(nc);
        for (vtkIdType i = 0; i < nc; ++i) arr->SetValue(i, i);
        ds->GetCellData()->AddArray(arr);
    });
}

struct QuantEdgeKey {
    int64_t ax, ay, az, bx, by, bz;
    bool operator==(const QuantEdgeKey& o) const {
        return ax == o.ax && ay == o.ay && az == o.az && bx == o.bx && by == o.by && bz == o.bz;
    }
};

struct QuantEdgeHash {
    size_t operator()(const QuantEdgeKey& k) const {
        uint64_t h = 14695981039346656037ULL;
        auto mix = [&](int64_t v) {
            h ^= static_cast<uint64_t>(v);
            h *= 1099511628211ULL;
        };
        mix(k.ax); mix(k.ay); mix(k.az); mix(k.bx); mix(k.by); mix(k.bz);
        return static_cast<size_t>(h);
    }
};

struct CellEdgeKey {
    int64_t cid;
    QuantEdgeKey edge;
    bool operator==(const CellEdgeKey& o) const {
        return cid == o.cid && edge == o.edge;
    }
};

struct CellEdgeHash {
    size_t operator()(const CellEdgeKey& k) const {
        uint64_t h = static_cast<uint64_t>(QuantEdgeHash{}(k.edge));
        h ^= static_cast<uint64_t>(k.cid) * 0x9e3779b97f4a7c15ULL;
        return static_cast<size_t>(h);
    }
};

QuantEdgeKey makeQuantEdge(const std::array<double, 3>& a, const std::array<double, 3>& b) {
    auto q = [](double v) -> int64_t { return static_cast<int64_t>(std::llround(v * 1.0e5)); };
    int64_t ax = q(a[0]), ay = q(a[1]), az = q(a[2]);
    int64_t bx = q(b[0]), by = q(b[1]), bz = q(b[2]);
    if (std::tie(bx, by, bz) < std::tie(ax, ay, az)) {
        std::swap(ax, bx);
        std::swap(ay, by);
        std::swap(az, bz);
    }
    return {ax, ay, az, bx, by, bz};
}

void appendClippedPlanarPolydata(
    vtkPolyData* pd,
    CadmMeshData& out,
    uint32_t faceId,
    const std::vector<SectionPlaneInput>& planes,
    size_t selfIdx,
    bool emitEdges
) {
    if (!pd || pd->GetNumberOfCells() == 0 || pd->GetNumberOfPoints() == 0) return;
    vtkDataArray* cidArr = pd->GetCellData() ? pd->GetCellData()->GetArray("ffCellId") : nullptr;
    struct EdgeRec {
        uint32_t va;
        uint32_t vb;
        uint32_t count;
    };
    std::unordered_map<CellEdgeKey, EdgeRec, CellEdgeHash> perCellEdges;
    std::unordered_set<QuantEdgeKey, QuantEdgeHash> seenGlobalEdges;
    vtkNew<vtkIdList> cellPts;
    const vtkIdType nc = pd->GetNumberOfCells();
    if (emitEdges) perCellEdges.reserve(static_cast<size_t>(nc) * 3);
    std::vector<std::array<double, 3>> poly;
    poly.reserve(16);
    double p[3];
    float fn[3];

    for (vtkIdType c = 0; c < nc; ++c) {
        pd->GetCellPoints(c, cellPts);
        const vtkIdType m = cellPts->GetNumberOfIds();
        if (m < 3) continue;
        poly.clear();
        double cx = 0.0;
        double cy = 0.0;
        double cz = 0.0;
        for (vtkIdType k = 0; k < m; ++k) {
            pd->GetPoint(cellPts->GetId(k), p);
            poly.push_back({p[0], p[1], p[2]});
            cx += p[0];
            cy += p[1];
            cz += p[2];
        }
        const double invM = 1.0 / static_cast<double>(m);
        cx *= invM;
        cy *= invM;
        cz *= invM;

        bool clippedByOther = false;
        for (size_t j = 0; j < planes.size(); ++j) {
            if (j == selfIdx) continue;
            const auto& op = planes[j];
            const double s = op.flip ? -1.0 : 1.0;
            const double d = (cx - op.origin[0]) * (op.normal[0] * s)
                           + (cy - op.origin[1]) * (op.normal[1] * s)
                           + (cz - op.origin[2]) * (op.normal[2] * s);
            if (d > 1e-6) {
                clippedByOther = true;
                break;
            }
        }
        if (clippedByOther) continue;

        compute_newell_normal(poly, fn);
        const uint32_t vbase = out.numVerts();
        for (vtkIdType k = 0; k < m; ++k) {
            const auto& pt = poly[static_cast<size_t>(k)];
            out.positions.push_back(static_cast<float>(pt[0]));
            out.positions.push_back(static_cast<float>(pt[1]));
            out.positions.push_back(static_cast<float>(pt[2]));
            out.normals.push_back(fn[0]);
            out.normals.push_back(fn[1]);
            out.normals.push_back(fn[2]);
        }
        for (vtkIdType k = 1; k + 1 < m; ++k) {
            out.indices.push_back(vbase);
            out.indices.push_back(vbase + static_cast<uint32_t>(k));
            out.indices.push_back(vbase + static_cast<uint32_t>(k + 1));
            if (faceId > 0) out.triFaceIds.push_back(faceId);
        }
        if (emitEdges) {
            const int64_t cid = cidArr ? static_cast<int64_t>(cidArr->GetComponent(c, 0)) : -1;
            for (vtkIdType k = 0; k < m; ++k) {
                const size_t ka = static_cast<size_t>(k);
                const size_t kb = static_cast<size_t>((k + 1) % m);
                const QuantEdgeKey qk = makeQuantEdge(poly[ka], poly[kb]);
                if (cid >= 0) {
                    auto it = perCellEdges.find({cid, qk});
                    if (it == perCellEdges.end()) {
                        perCellEdges.emplace(
                            CellEdgeKey{cid, qk},
                            EdgeRec{vbase + static_cast<uint32_t>(ka), vbase + static_cast<uint32_t>(kb), 1}
                        );
                    } else {
                        it->second.count += 1;
                    }
                } else if (seenGlobalEdges.insert(qk).second) {
                    out.edgeIndices.push_back(vbase + static_cast<uint32_t>(ka));
                    out.edgeIndices.push_back(vbase + static_cast<uint32_t>(kb));
                }
            }
        }
    }

    if (emitEdges && !perCellEdges.empty()) {
        for (const auto& kv : perCellEdges) {
            if (kv.second.count != 1) continue;
            if (seenGlobalEdges.insert(kv.first.edge).second) {
                out.edgeIndices.push_back(kv.second.va);
                out.edgeIndices.push_back(kv.second.vb);
            }
        }
    }
}

#endif

}

struct VtkMeshSession::Impl {
    MeshLoadStats stats;
    std::string openfoam_foam_file;
    bool openfoam_decomposed = false;
#ifdef FREEFOAM_WITH_VTK
    vtkSmartPointer<vtkDataObject> volume_data;
    vtkSmartPointer<vtkPlaneCutter> cached_cutter;
    std::vector<std::pair<std::string, std::vector<vtkSmartPointer<vtkPolyData>>>> boundary_patches;

    bool ensure_volume_loaded(std::string& err) {
        if (volume_data) return true;
        if (openfoam_foam_file.empty()) {
            err = "No volume mesh available";
            return false;
        }
#ifdef FREEFOAM_WITH_VTK_PARALLEL
        vtkNew<vtkPOpenFOAMReader> reader;
        reader->SetCaseType(openfoam_decomposed ? vtkPOpenFOAMReader::DECOMPOSED_CASE : vtkPOpenFOAMReader::RECONSTRUCTED_CASE);
#else
        if (openfoam_decomposed) {
            err = "Decomposed volume requires VTK::IOParallel";
            return false;
        }
        vtkNew<vtkOpenFOAMReader> reader;
#endif
        if (!fs::exists(openfoam_foam_file)) { std::ofstream ofs(openfoam_foam_file); }
        reader->SetFileName(openfoam_foam_file.c_str());
        reader->SkipZeroTimeOff();
        reader->CreateCellToPointOff();
        reader->ReadZonesOff();
        reader->UpdateInformation();
        reader->DisableAllCellArrays();
        reader->DisableAllPointArrays();
        reader->DisableAllLagrangianArrays();
        reader->DisableAllPatchArrays();
        reader->SetPatchArrayStatus("internalMesh", 1);
        reader->Update();

        vtkMultiBlockDataSet* mb = reader->GetOutput();
        if (!mb) {
            err = "OpenFOAM internalMesh empty";
            return false;
        }
        vtkSmartPointer<vtkDataObject> vol_obj;
        for (unsigned int i = 0; i < mb->GetNumberOfBlocks(); ++i) {
            const char* bname = mb->GetMetaData(i) ? mb->GetMetaData(i)->Get(vtkCompositeDataSet::NAME()) : nullptr;
            if (bname && lower_str(bname) == "internalmesh") {
                vol_obj = mb->GetBlock(i);
                break;
            }
        }
        if (!vol_obj) vol_obj = mb;
        volume_data = vol_obj;

        uint64_t c = 0;
        uint64_t pts = 0;
        count_dataset_totals(volume_data, c, pts);
        if (c > 0) stats.numCells = c;
        if (pts > 0) stats.numPoints = pts;

        attachOrigCellIds(volume_data);
        vtkNew<vtkPlaneCutter> cutter;
        cutter->SetInputData(volume_data);
        cutter->BuildTreeOn();
        cutter->GeneratePolygonsOn();
        cached_cutter = cutter;
        return true;
    }
#endif
};

VtkMeshSession::VtkMeshSession(int initial_threads, int max_threads, int idle_unload_minutes)
    : impl_(std::make_unique<Impl>()),
      maxThreads_(max_threads > 0 ? max_threads : static_cast<int>(std::max(1u, std::thread::hardware_concurrency()))),
      idleUnloadMinutes_(std::max(0, idle_unload_minutes)) {
#ifdef FREEFOAM_WITH_VTK
    vtkObject::GlobalWarningDisplayOff();
    vtkNew<vtkOutputWindow> quietOut;
    quietOut->SetDisplayModeToNever();
    vtkOutputWindow::SetInstance(quietOut);
#endif
    const int hw = static_cast<int>(std::max(1u, std::thread::hardware_concurrency()));
    const int def_t = initial_threads > 0 ? initial_threads : std::clamp(hw / 2, 1, 4);
    setThreads(def_t);
    touchAccess();
    watchdog_ = std::thread(&VtkMeshSession::watchdogLoop, this);
}

VtkMeshSession::~VtkMeshSession() {
    stopWatchdog_.store(true);
    if (watchdog_.joinable()) watchdog_.join();
}

bool VtkMeshSession::isVtkEnabled() {
#ifdef FREEFOAM_WITH_VTK
    return true;
#else
    return false;
#endif
}

bool VtkMeshSession::hasParallelOpenfoam() {
#ifdef FREEFOAM_WITH_VTK_PARALLEL
    return true;
#else
    return false;
#endif
}

int VtkMeshSession::setThreads(int requested) {
    const int clamped = std::clamp(requested <= 0 ? 1 : requested, 1, maxThreads_);
    threads_.store(clamped);
#ifdef FREEFOAM_WITH_VTK
    vtkSMPTools::SetBackend("STDThread");
    vtkSMPTools::Initialize(clamped);
#ifdef FREEFOAM_WITH_OPENMP
    omp_set_num_threads(clamped);
#endif
#endif
    return clamped;
}

int VtkMeshSession::currentThreads() const { return threads_.load(); }
int VtkMeshSession::maxThreads() const { return maxThreads_; }
void VtkMeshSession::setIdleUnloadMinutes(int minutes) { idleUnloadMinutes_.store(std::max(0, minutes)); }
int VtkMeshSession::idleUnloadMinutes() const { return idleUnloadMinutes_.load(); }

MeshLoadStats VtkMeshSession::stats() const {
    std::shared_lock<std::shared_mutex> lk(mu_);
    return impl_->stats;
}

void VtkMeshSession::touchAccess() {
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
    lastAccessEpoch_.store(std::chrono::duration_cast<std::chrono::seconds>(now).count());
}

void VtkMeshSession::watchdogLoop() {
    while (!stopWatchdog_.load()) {
        for (int i = 0; i < 30 && !stopWatchdog_.load(); ++i) {
            std::this_thread::sleep_for(std::chrono::seconds(1));
        }
        if (stopWatchdog_.load()) break;
        const int limit_min = idleUnloadMinutes_.load();
        if (limit_min <= 0) continue;
        const auto now_s = std::chrono::duration_cast<std::chrono::seconds>(
            std::chrono::steady_clock::now().time_since_epoch()
        ).count();
        if (now_s - lastAccessEpoch_.load() >= static_cast<int64_t>(limit_min) * 60) {
            std::unique_lock<std::shared_mutex> lk(mu_);
            if (impl_->stats.loaded) {
#ifdef FREEFOAM_WITH_VTK
                impl_->volume_data = nullptr;
                impl_->cached_cutter = nullptr;
                impl_->boundary_patches.clear();
#endif
                impl_->stats.loaded = false;
            }
        }
    }
}

void VtkMeshSession::unload() {
    std::unique_lock<std::shared_mutex> lk(mu_);
#ifdef FREEFOAM_WITH_VTK
    impl_->volume_data = nullptr;
    impl_->cached_cutter = nullptr;
    impl_->boundary_patches.clear();
#endif
    impl_->openfoam_foam_file.clear();
    impl_->openfoam_decomposed = false;
    impl_->stats = MeshLoadStats{};
}

bool VtkMeshSession::loadMesh(
    const std::string& path,
    const std::string& case_type,
    std::vector<uint8_t>& out_cadm,
    MeshLoadStats& out_stats,
    std::string& err
) {
    touchAccess();
#ifndef FREEFOAM_WITH_VTK
    (void)path; (void)case_type; (void)out_cadm; (void)out_stats;
    err = "freeFOAMEngine was built without VTK";
    return false;
#else
    std::error_code ec;
    fs::path p(path);
    if (!fs::exists(p, ec)) {
        err = "Mesh path does not exist: " + path;
        return false;
    }

    const std::string ext = lower_str(p.extension().string());
    const bool is_openfoam = fs::is_directory(p, ec) || ext == ".foam" || p.filename() == "controlDict";

    vtkSmartPointer<vtkDataObject> vol_obj;
    std::map<std::string, std::vector<vtkSmartPointer<vtkPolyData>>> patch_map;
    std::map<std::string, MeshPatchStats> openfoam_boundary_details;
    OwnerHeaderCounts openfoam_counts;
    MeshLoadStats st;
    st.sourcePath = path;
    std::string foam_file_str;
    bool foam_decomp = false;

    if (is_openfoam) {
        fs::path case_dir = fs::is_directory(p, ec) ? p : p.parent_path();
        if (p.filename() == "controlDict" && case_dir.filename() == "system") {
            case_dir = case_dir.parent_path();
        }
        fs::path foam_file = ext == ".foam" ? p : (case_dir / "case.foam");
        const auto procDirs = collect_processor_dirs(case_dir);
        const int nprocs = static_cast<int>(procDirs.size());
        const bool want_decomposed =
            case_type == "decomposed" || (case_type != "reconstructed" && nprocs > 0);
        st.decomposed = want_decomposed && nprocs > 0;
        st.processorCount = nprocs;
        st.format = st.decomposed ? "openfoam-decomposed" : "openfoam";
        foam_file_str = foam_file.string();
        foam_decomp = st.decomposed;
        openfoam_counts = estimate_openfoam_counts(case_dir, st.decomposed);
        if (ff::fastSkin::tryLoadOpenFoamSkinParallel(
                case_dir,
                st.decomposed,
                procDirs,
                [](const std::string& n) { return is_excluded_patch(n); },
                openfoam_counts.n_cells,
                openfoam_counts.nFaces,
                openfoam_counts.n_internal_faces,
                out_cadm,
                st)) {
            out_stats = st;
            std::unique_lock<std::shared_mutex> lk(mu_);
            impl_->openfoam_foam_file = std::move(foam_file_str);
            impl_->openfoam_decomposed = foam_decomp;
            impl_->volume_data = nullptr;
            impl_->boundary_patches.clear();
            impl_->cached_cutter = nullptr;
            impl_->stats = st;
            return true;
        }
        if (!fs::exists(foam_file, ec)) {
            std::ofstream ofs(foam_file);
        }

#ifdef FREEFOAM_WITH_VTK_PARALLEL
        vtkNew<vtkPOpenFOAMReader> reader;
        reader->SetCaseType(st.decomposed ? vtkPOpenFOAMReader::DECOMPOSED_CASE : vtkPOpenFOAMReader::RECONSTRUCTED_CASE);
#else
        if (st.decomposed) {
            err = "Decomposed OpenFOAM mesh requires VTK::IOParallel";
            return false;
        }
        vtkNew<vtkOpenFOAMReader> reader;
#endif
        reader->SetFileName(foam_file_str.c_str());
        reader->SkipZeroTimeOff();
        reader->CreateCellToPointOff();
        reader->ReadZonesOff();
        reader->UpdateInformation();
        reader->DisableAllCellArrays();
        reader->DisableAllPointArrays();
        reader->DisableAllLagrangianArrays();
        reader->DisableAllPatchArrays();

        int enabled_patches = 0;
        const int npatches = reader->GetNumberOfPatchArrays();
        for (int i = 0; i < npatches; ++i) {
            const char* pname = reader->GetPatchArrayName(i);
            if (!pname) continue;
            if (!is_excluded_patch(pname)) {
                reader->SetPatchArrayStatus(pname, 1);
                ++enabled_patches;
            }
        }
        if (enabled_patches == 0) {
            reader->SetPatchArrayStatus("internalMesh", 1);
        }
        reader->Update();

        vtkMultiBlockDataSet* mb = reader->GetOutput();
        if (!mb) {
            err = "OpenFOAM reader produced empty output";
            return false;
        }
        collect_named_patches(mb, "", patch_map);
        openfoam_counts = estimate_openfoam_counts(case_dir, st.decomposed);
        st.numCells = openfoam_counts.n_cells;
        st.numFaces = openfoam_counts.nFaces;
        openfoam_boundary_details = load_openfoam_boundary_details(case_dir, st.decomposed);
    } else if (ext == ".cas" || ext == ".msh") {
        st.format = "fluent";
        vtkNew<vtkFLUENTReader> reader;
        reader->SetFileName(path.c_str());
        reader->Update();
        vol_obj = reader->GetOutput();
    }
#ifdef FREEFOAM_WITH_VTK_FLUENTCFF
    else if (lower_str(path).size() > 7 &&
             (lower_str(path).rfind(".msh.h5") == path.size() - 7 ||
              lower_str(path).rfind(".cas.h5") == path.size() - 7)) {
        st.format = "fluent-cff";
        vtkNew<vtkFLUENTCFFReader> reader;
        reader->SetFileName(path.c_str());
        reader->Update();
        vol_obj = reader->GetOutput();
    }
#endif
#ifdef FREEFOAM_WITH_VTK_CGNS
    else if (ext == ".cgns") {
        st.format = "cgns";
        vtkNew<vtkCGNSReader> reader;
        reader->SetFileName(path.c_str());
        reader->Update();
        vol_obj = reader->GetOutput();
    }
#endif
    else if (ext == ".vtu") {
        st.format = "vtu";
        vtkNew<vtkXMLUnstructuredGridReader> reader;
        reader->SetFileName(path.c_str());
        reader->Update();
        vol_obj = reader->GetOutput();
    } else if (ext == ".vtp") {
        st.format = "vtp";
        vtkNew<vtkXMLPolyDataReader> reader;
        reader->SetFileName(path.c_str());
        reader->Update();
        if (auto* pd = reader->GetOutput()) patch_map["surface"].push_back(pd);
    } else if (ext == ".vtk") {
        st.format = "vtk-legacy";
        vtkNew<vtkGenericDataObjectReader> reader;
        reader->SetFileName(path.c_str());
        reader->Update();
        if (auto* ug = vtkUnstructuredGrid::SafeDownCast(reader->GetOutput())) {
            vol_obj = ug;
        } else if (auto* pd = vtkPolyData::SafeDownCast(reader->GetOutput())) {
            patch_map["surface"].push_back(pd);
        }
    } else {
        err = "Unsupported mesh extension: " + ext;
        return false;
    }

    if (!vol_obj && patch_map.empty()) {
        err = "No valid mesh cells or patches found in: " + path;
        return false;
    }

    CadmMeshData cadm;
    cadm.chunkId = 100;
    std::vector<std::pair<std::string, std::vector<vtkSmartPointer<vtkPolyData>>>> stored_patches;
    uint64_t surface_faces_total = 0;

    if (!patch_map.empty()) {
        uint32_t fid = 1;
        for (auto& kv : patch_map) {
            st.patches.push_back(kv.first);
            uint64_t poly_faces = 0;
            double patch_area = 0.0;
            for (const auto& pd : kv.second) {
                poly_faces += static_cast<uint64_t>(pd->GetNumberOfCells());
                patch_area += compute_polydata_area(pd);
                append_polydata_to_cadm(pd, cadm, fid, true, true, "");
            }
            MeshPatchStats ps;
            ps.name = kv.first;
            ps.areaM2 = patch_area;
            auto bit = openfoam_boundary_details.find(kv.first);
            if (bit != openfoam_boundary_details.end()) {
                ps.patchType = bit->second.patchType;
                ps.nFaces = bit->second.nFaces > 0 ? bit->second.nFaces : poly_faces;
            } else {
                ps.patchType = "patch";
                ps.nFaces = poly_faces;
            }
            surface_faces_total += ps.nFaces;
            st.patchDetails.push_back(std::move(ps));
            stored_patches.emplace_back(kv.first, std::move(kv.second));
            ++fid;
        }
        cadm.numFaces = static_cast<uint32_t>(st.patches.size());
    } else if (vol_obj) {
        uint32_t fid = 1;
        for_each_dataset(vol_obj, [&](vtkDataSet* ds) {
            vtkNew<vtkGeometryFilter> gf;
            gf->SetInputData(ds);
            gf->Update();
            vtkPolyData* pd = gf->GetOutput();
            append_polydata_to_cadm(pd, cadm, fid, true, true, "");
            const std::string zname = "zone_" + std::to_string(fid);
            st.patches.push_back(zname);
            MeshPatchStats ps;
            ps.name = zname;
            ps.patchType = "patch";
            ps.nFaces = pd ? static_cast<uint64_t>(pd->GetNumberOfCells()) : 0;
            ps.areaM2 = compute_polydata_area(pd);
            surface_faces_total += ps.nFaces;
            st.patchDetails.push_back(std::move(ps));
            ++fid;
        });
        cadm.numFaces = static_cast<uint32_t>(st.patches.size());
    }

    cadm.recomputeBbox();
    st.loaded = true;
    if (vol_obj) {
        uint64_t c = 0;
        uint64_t pts = 0;
        count_dataset_totals(vol_obj, c, pts);
        if (c > 0) st.numCells = c;
        if (pts > 0) st.numPoints = pts;
    }
    if (st.numCells == 0) st.numCells = static_cast<uint64_t>(cadm.numTris());
    if (st.numPoints == 0) st.numPoints = static_cast<uint64_t>(cadm.numVerts());
    if (st.numFaces == 0) {
        st.numFaces = openfoam_counts.n_internal_faces > 0
            ? (openfoam_counts.n_internal_faces + surface_faces_total)
            : surface_faces_total;
    }
    st.bboxMin = cadm.bboxMin;
    st.bboxMax = cadm.bboxMax;

    out_cadm = cadm.encodeCadmV1(true);
    out_stats = st;

    {
        std::unique_lock<std::shared_mutex> lk(mu_);
        impl_->openfoam_foam_file = std::move(foam_file_str);
        impl_->openfoam_decomposed = foam_decomp;
        impl_->volume_data = vol_obj;
        impl_->boundary_patches = std::move(stored_patches);
        impl_->cached_cutter = nullptr;
        if (vol_obj) {
            attachOrigCellIds(vol_obj);
            vtkNew<vtkPlaneCutter> cutter;
            cutter->SetInputData(vol_obj);
            cutter->BuildTreeOn();
            cutter->GeneratePolygonsOn();
            impl_->cached_cutter = cutter;
        }
        impl_->stats = std::move(st);
    }
    return true;
#endif
}

bool VtkMeshSession::planarSlice(
    const std::vector<SectionPlaneInput>& planes,
    uint64_t gen,
    bool lod,
    const std::string& scalar_name,
    std::vector<uint8_t>& out_cadm,
    bool& skipped_stale,
    std::string& err
) {
    skipped_stale = false;
    touchAccess();
    if (planes.empty()) {
        err = "No active section planes";
        return false;
    }
    if (gen > 0) {
        uint64_t cur = latestSliceGen_.load();
        while (gen > cur && !latestSliceGen_.compare_exchange_weak(cur, gen)) {}
        if (gen < latestSliceGen_.load()) {
            skipped_stale = true;
            return true;
        }
    }

#ifndef FREEFOAM_WITH_VTK
    (void)lod; (void)scalar_name; (void)out_cadm;
    err = "VTK not enabled";
    return false;
#else
    std::unique_lock<std::shared_mutex> lk(mu_);
    if (!impl_->ensure_volume_loaded(err) || !impl_->cached_cutter) {
        return false;
    }
    if (gen > 0 && gen < latestSliceGen_.load()) {
        skipped_stale = true;
        return true;
    }

    CadmMeshData cadm;
    cadm.chunkId = 101;
    cadm.isLodProxy = lod;
    for (size_t pi = 0; pi < planes.size(); ++pi) {
        if (gen > 0 && gen < latestSliceGen_.load()) {
            skipped_stale = true;
            return true;
        }
        vtkNew<vtkPlane> plane;
        plane->SetOrigin(planes[pi].origin[0], planes[pi].origin[1], planes[pi].origin[2]);
        plane->SetNormal(planes[pi].normal[0], planes[pi].normal[1], planes[pi].normal[2]);
        impl_->cached_cutter->SetPlane(plane);
        impl_->cached_cutter->Update();

        vtkDataObject* out_obj = impl_->cached_cutter->GetOutput();
        std::vector<vtkPolyData*> sliceBlocks;
        for_each_dataset(out_obj, [&](vtkDataSet* ds) {
            if (auto* slice_pd = vtkPolyData::SafeDownCast(ds)) {
                if (slice_pd->GetNumberOfCells() > 0) sliceBlocks.push_back(slice_pd);
            }
        });

        const int nBlocks = static_cast<int>(sliceBlocks.size());
        std::vector<CadmMeshData> localParts(static_cast<size_t>(nBlocks));
#ifdef FREEFOAM_WITH_OPENMP
#pragma omp parallel for schedule(dynamic) if(nBlocks > 1)
#endif
        for (int bi = 0; bi < nBlocks; ++bi) {
            if (planes.size() == 1 && !scalar_name.empty()) {
                append_polydata_to_cadm(sliceBlocks[static_cast<size_t>(bi)], localParts[static_cast<size_t>(bi)], 1, true, !lod, scalar_name);
            } else {
                appendClippedPlanarPolydata(sliceBlocks[static_cast<size_t>(bi)], localParts[static_cast<size_t>(bi)], 1, planes, pi, !lod);
            }
        }
        for (int bi = 0; bi < nBlocks; ++bi) {
            mergeCadmData(cadm, localParts[static_cast<size_t>(bi)]);
        }
    }

    cadm.numFaces = 1;
    cadm.recomputeBbox();
    out_cadm = cadm.encodeCadmV1(true);
    return true;
#endif
}

bool VtkMeshSession::crinkleSlice(
    const std::vector<SectionPlaneInput>& planes,
    uint64_t gen,
    std::vector<uint8_t>& out_cadm,
    bool& skipped_stale,
    std::string& err
) {
    skipped_stale = false;
    touchAccess();
    if (planes.empty()) {
        err = "No active section planes";
        return false;
    }
    if (gen > 0) {
        uint64_t cur = latestSliceGen_.load();
        while (gen > cur && !latestSliceGen_.compare_exchange_weak(cur, gen)) {}
        if (gen < latestSliceGen_.load()) {
            skipped_stale = true;
            return true;
        }
    }
#ifndef FREEFOAM_WITH_VTK
    (void)out_cadm;
    err = "VTK not enabled";
    return false;
#else
    std::unique_lock<std::shared_mutex> lk(mu_);
    if (!impl_->ensure_volume_loaded(err)) {
        return false;
    }
    if (gen > 0 && gen < latestSliceGen_.load()) {
        skipped_stale = true;
        return true;
    }

    std::vector<vtkDataSet*> blocks;
    for_each_dataset(impl_->volume_data, [&](vtkDataSet* ds) {
        if (ds && ds->GetNumberOfCells() > 0) blocks.push_back(ds);
    });

    const int nBlocks = static_cast<int>(blocks.size());
    std::vector<CadmMeshData> localParts(static_cast<size_t>(nBlocks));
    std::atomic<bool> aborted{false};

#ifdef FREEFOAM_WITH_OPENMP
#pragma omp parallel for schedule(dynamic) if(nBlocks > 1)
#endif
    for (int bi = 0; bi < nBlocks; ++bi) {
        if (gen > 0 && gen < latestSliceGen_.load()) {
            aborted.store(true);
            continue;
        }
        vtkSmartPointer<vtkImplicitFunction> fn;
        if (planes.size() == 1) {
            vtkNew<vtkPlane> pl;
            const double s = planes[0].flip ? -1.0 : 1.0;
            pl->SetOrigin(planes[0].origin[0], planes[0].origin[1], planes[0].origin[2]);
            pl->SetNormal(planes[0].normal[0] * s, planes[0].normal[1] * s, planes[0].normal[2] * s);
            fn = pl;
        } else {
            vtkNew<vtkImplicitBoolean> boolFn;
            boolFn->SetOperationTypeToIntersection();
            for (const auto& sp : planes) {
                vtkNew<vtkPlane> pl;
                const double s = sp.flip ? -1.0 : 1.0;
                pl->SetOrigin(sp.origin[0], sp.origin[1], sp.origin[2]);
                pl->SetNormal(sp.normal[0] * s, sp.normal[1] * s, sp.normal[2] * s);
                boolFn->AddFunction(pl);
            }
            fn = boolFn;
        }

        vtkNew<vtkExtractGeometry> eg;
        eg->SetInputData(blocks[static_cast<size_t>(bi)]);
        eg->SetImplicitFunction(fn);
        eg->ExtractInsideOn();
        eg->ExtractBoundaryCellsOn();
        eg->ExtractOnlyBoundaryCellsOn();
        eg->Update();

        vtkNew<vtkGeometryFilter> gf;
        gf->SetInputConnection(eg->GetOutputPort());
        gf->Update();
        append_polydata_to_cadm(gf->GetOutput(), localParts[static_cast<size_t>(bi)], 1, true, true, "");
    }

    if (aborted.load() || (gen > 0 && gen < latestSliceGen_.load())) {
        skipped_stale = true;
        return true;
    }

    CadmMeshData cadm;
    cadm.chunkId = 102;
    for (int bi = 0; bi < nBlocks; ++bi) {
        mergeCadmData(cadm, localParts[static_cast<size_t>(bi)]);
    }
    cadm.numFaces = 1;
    cadm.recomputeBbox();
    out_cadm = cadm.encodeCadmV1(true);
    return true;
#endif
}

bool VtkMeshSession::computeQuality(
    const std::string& metric,
    double threshold,
    std::vector<uint8_t>& out_cadm,
    QualityStats& out_qstats,
    std::string& err
) {
    touchAccess();
#ifndef FREEFOAM_WITH_VTK
    (void)metric; (void)threshold; (void)out_cadm; (void)out_qstats;
    err = "VTK not enabled";
    return false;
#else
    std::unique_lock<std::shared_mutex> lk(mu_);
    if (!impl_->ensure_volume_loaded(err)) {
        return false;
    }

    const std::string m = lower_str(metric);
    const bool isNonOrtho = (m == "nonortho");
    const bool lowerIsWorse = (m == "jacobian" || m == "volume" || m == "scaledjacobian");
    out_qstats = QualityStats{};
    out_qstats.metric = metric;
    out_qstats.minVal = std::numeric_limits<double>::infinity();
    out_qstats.maxVal = -std::numeric_limits<double>::infinity();
    double sum = 0.0;
    std::vector<double> all_vals;
    CadmMeshData cadm;
    cadm.chunkId = 103;
    constexpr double kRadToDeg = 180.0 / 3.14159265358979323846;

    for_each_dataset(impl_->volume_data, [&](vtkDataSet* ds) {
        if (!ds) return;
        const vtkIdType nCells = ds->GetNumberOfCells();
        if (nCells <= 0) return;

        if (isNonOrtho) {
            std::vector<Eigen::Vector3d> centers(static_cast<size_t>(nCells), Eigen::Vector3d::Zero());
            vtkNew<vtkIdList> ptIds;
            for (vtkIdType cid = 0; cid < nCells; ++cid) {
                ds->GetCellPoints(cid, ptIds);
                const vtkIdType np = ptIds->GetNumberOfIds();
                if (np <= 0) continue;
                Eigen::Vector3d c = Eigen::Vector3d::Zero();
                for (vtkIdType k = 0; k < np; ++k) {
                    double p[3] = {0.0, 0.0, 0.0};
                    ds->GetPoint(ptIds->GetId(k), p);
                    c.x() += p[0];
                    c.y() += p[1];
                    c.z() += p[2];
                }
                centers[static_cast<size_t>(cid)] = c / static_cast<double>(np);
            }

            vtkNew<vtkDoubleArray> qarr;
            qarr->SetName("Quality");
            qarr->SetNumberOfComponents(1);
            qarr->SetNumberOfTuples(nCells);

            vtkNew<vtkGenericCell> cell;
            vtkNew<vtkIdList> neighbors;
            for (vtkIdType cid = 0; cid < nCells; ++cid) {
                ds->GetCell(cid, cell);
                const int nFaces = cell->GetNumberOfFaces();
                double maxAngleDeg = 0.0;
                const Eigen::Vector3d& c0 = centers[static_cast<size_t>(cid)];
                for (int f = 0; f < nFaces; ++f) {
                    vtkCell* face = cell->GetFace(f);
                    if (!face) continue;
                    vtkIdList* fPts = face->GetPointIds();
                    const vtkIdType nfp = fPts ? fPts->GetNumberOfIds() : 0;
                    if (nfp < 3) continue;
                    neighbors->Reset();
                    ds->GetCellNeighbors(cid, fPts, neighbors);
                    const vtkIdType nn = neighbors->GetNumberOfIds();
                    if (nn <= 0) continue;
                    Eigen::Vector3d fNormal = Eigen::Vector3d::Zero();
                    for (vtkIdType k = 0; k < nfp; ++k) {
                        double pA[3] = {0.0, 0.0, 0.0};
                        double pB[3] = {0.0, 0.0, 0.0};
                        ds->GetPoint(fPts->GetId(k), pA);
                        ds->GetPoint(fPts->GetId((k + 1) % nfp), pB);
                        fNormal.x() += (pA[1] - pB[1]) * (pA[2] + pB[2]);
                        fNormal.y() += (pA[2] - pB[2]) * (pA[0] + pB[0]);
                        fNormal.z() += (pA[0] - pB[0]) * (pA[1] + pB[1]);
                    }
                    const double nLen = fNormal.norm();
                    if (!std::isfinite(nLen) || nLen < 1e-18) continue;
                    fNormal /= nLen;
                    for (vtkIdType j = 0; j < nn; ++j) {
                        const vtkIdType nid = neighbors->GetId(j);
                        if (nid < 0 || nid >= nCells) continue;
                        const Eigen::Vector3d d = centers[static_cast<size_t>(nid)] - c0;
                        const double dLen = d.norm();
                        if (!std::isfinite(dLen) || dLen < 1e-18) continue;
                        const double cosTheta = std::clamp(std::abs(fNormal.dot(d / dLen)), 0.0, 1.0);
                        const double angleDeg = std::acos(cosTheta) * kRadToDeg;
                        if (std::isfinite(angleDeg) && angleDeg > maxAngleDeg) {
                            maxAngleDeg = angleDeg;
                        }
                    }
                }
                qarr->SetValue(cid, maxAngleDeg);
                out_qstats.minVal = std::min(out_qstats.minVal, maxAngleDeg);
                out_qstats.maxVal = std::max(out_qstats.maxVal, maxAngleDeg);
                sum += maxAngleDeg;
                ++out_qstats.totalCells;
                if (threshold > 0.0 && maxAngleDeg > threshold) ++out_qstats.badCells;
                all_vals.push_back(maxAngleDeg);
            }

            vtkSmartPointer<vtkDataSet> qds;
            qds.TakeReference(ds->NewInstance());
            qds->ShallowCopy(ds);
            qds->GetCellData()->AddArray(qarr);
            vtkNew<vtkGeometryFilter> gf;
            gf->SetInputData(qds);
            gf->Update();
            append_polydata_to_cadm(gf->GetOutput(), cadm, 1, true, true, "Quality");
            return;
        }

        vtkNew<vtkMeshQuality> mq;
        mq->SetInputData(ds);
        if (m == "skewness" || m == "skew") {
            mq->SetHexQualityMeasureToSkew();
            mq->SetQuadQualityMeasureToSkew();
            mq->SetTetQualityMeasureToShape();
        } else if (m == "volume") {
            mq->SetHexQualityMeasureToVolume();
            mq->SetTetQualityMeasureToVolume();
        } else if (m == "jacobian" || m == "scaledjacobian") {
            mq->SetHexQualityMeasureToScaledJacobian();
            mq->SetTetQualityMeasureToScaledJacobian();
            mq->SetQuadQualityMeasureToScaledJacobian();
        } else {
            mq->SetHexQualityMeasureToEdgeRatio();
            mq->SetTetQualityMeasureToAspectRatio();
            mq->SetQuadQualityMeasureToAspectRatio();
            mq->SetTriangleQualityMeasureToAspectRatio();
        }
        mq->Update();

        vtkDataSet* qds = vtkDataSet::SafeDownCast(mq->GetOutput());
        vtkDataArray* qarr = qds ? qds->GetCellData()->GetArray("Quality") : nullptr;
        if (!qarr) return;

        for (vtkIdType i = 0; i < qarr->GetNumberOfTuples(); ++i) {
            const double v = qarr->GetComponent(i, 0);
            if (!std::isfinite(v)) continue;
            out_qstats.minVal = std::min(out_qstats.minVal, v);
            out_qstats.maxVal = std::max(out_qstats.maxVal, v);
            sum += v;
            ++out_qstats.totalCells;
            if (lowerIsWorse) {
                if (v < threshold) ++out_qstats.badCells;
            } else if (threshold > 0.0 && v > threshold) {
                ++out_qstats.badCells;
            }
            all_vals.push_back(v);
        }

        vtkNew<vtkGeometryFilter> gf;
        gf->SetInputData(qds);
        gf->Update();
        append_polydata_to_cadm(gf->GetOutput(), cadm, 1, true, true, "Quality");
    });

    if (out_qstats.totalCells == 0) {
        err = "Quality array not produced";
        return false;
    }
    out_qstats.avgVal = sum / static_cast<double>(out_qstats.totalCells);
    const double span = std::max(1e-12, out_qstats.maxVal - out_qstats.minVal);
    for (double v : all_vals) {
        int bin = std::clamp(static_cast<int>(((v - out_qstats.minVal) / span) * 10.0), 0, 9);
        ++out_qstats.histogram[bin];
    }

    cadm.numFaces = 1;
    cadm.recomputeBbox();
    out_cadm = cadm.encodeCadmV1(true);
    return true;
#endif
}

}
