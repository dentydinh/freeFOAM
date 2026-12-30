#include "occtBridge.hpp"
#include "engineCommon.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <exception>
#include <fstream>
#include <sstream>
#include <vector>

namespace ff {

std::string detectStepIgesUnit(const std::string& in_path) {
    const std::string ext = lowerExt(in_path);
    std::ifstream ifs(ff::pathFromUtf8(in_path), std::ios::binary);
    if (!ifs) return "unknown";


    std::string head(262144, '\0');
    ifs.read(head.data(), static_cast<std::streamsize>(head.size()));
    head.resize(static_cast<size_t>(ifs.gcount()));

    if (ext == "igs" || ext == "iges") {

        std::istringstream iss(head);
        std::string line;
        std::string global_sec;
        while (std::getline(iss, line)) {
            if (line.size() >= 73 && line[72] == 'G') {
                global_sec.append(line.substr(0, 72));
            } else if (!global_sec.empty()) {
                break;
            }
        }
        if (!global_sec.empty()) {

            char delim = ',';
            if (global_sec.size() >= 3 && global_sec[0] == '1' && global_sec[1] == 'H') {
                delim = global_sec[2];
            }

            std::vector<std::string> fields;
            size_t pos = 0;
            while (pos < global_sec.size() && fields.size() < 20) {
                while (pos < global_sec.size() && global_sec[pos] == ' ') ++pos;
                if (pos >= global_sec.size()) break;
                if (global_sec[pos] == delim) {
                    fields.emplace_back();
                    ++pos;
                    continue;
                }

                size_t d_end = pos;
                while (d_end < global_sec.size() && std::isdigit(static_cast<unsigned char>(global_sec[d_end]))) {
                    ++d_end;
                }
                if (d_end > pos && d_end < global_sec.size() && global_sec[d_end] == 'H') {
                    size_t hlen = static_cast<size_t>(std::stoul(global_sec.substr(pos, d_end - pos)));
                    size_t start = d_end + 1;
                    fields.push_back(global_sec.substr(start, std::min(hlen, global_sec.size() - start)));
                    pos = std::min(global_sec.size(), start + hlen);
                    auto next_d = global_sec.find(delim, pos);
                    if (next_d == std::string::npos) break;
                    pos = next_d + 1;
                } else {
                    auto next_d = global_sec.find(delim, pos);
                    if (next_d == std::string::npos) {
                        fields.push_back(global_sec.substr(pos));
                        break;
                    }
                    fields.push_back(global_sec.substr(pos, next_d - pos));
                    pos = next_d + 1;
                }
            }

            if (fields.size() > 14) {
                std::string uname = fields[14];
                for (char& c : uname) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));
                if (uname.find("MM") != std::string::npos) return "mm";
                if (uname.find("CM") != std::string::npos) return "cm";
                if (uname.find("IN") != std::string::npos) return "in";
                if (uname.find("FT") != std::string::npos) return "ft";
                if (uname == "M" || uname.find("MET") != std::string::npos) return "m";
            }
            if (fields.size() > 13) {
                try {
                    int flag = std::stoi(fields[13]);
                    switch (flag) {
                        case 1: return "in";
                        case 2: return "mm";
                        case 4: return "ft";
                        case 6: return "m";
                        case 10: return "cm";
                        default: break;
                    }
                } catch (...) {}
            }
        }
        return "mm";
    }

    if (ext == "stp" || ext == "step") {

        ifs.seekg(0, std::ios::end);
        const std::streamoff fsz = ifs.tellg();
        std::string tail;
        if (fsz > static_cast<std::streamoff>(head.size())) {
            const std::streamoff tail_len = std::min<std::streamoff>(262144, fsz - static_cast<std::streamoff>(head.size()));
            ifs.seekg(fsz - tail_len, std::ios::beg);
            tail.resize(static_cast<size_t>(tail_len));
            ifs.read(tail.data(), tail_len);
        }
        std::string scan = head + "\n" + tail;
        for (char& c : scan) c = static_cast<char>(std::toupper(static_cast<unsigned char>(c)));

        if (scan.find("CONVERSION_BASED_UNIT('INCH'") != std::string::npos ||
            scan.find("CONVERSION_BASED_UNIT( 'INCH'") != std::string::npos) {
            return "in";
        }
        if (scan.find("CONVERSION_BASED_UNIT('FOOT'") != std::string::npos) {
            return "ft";
        }
        if (scan.find("SI_UNIT(.MILLI.,.METRE.)") != std::string::npos ||
            scan.find("SI_UNIT( .MILLI., .METRE. )") != std::string::npos ||
            scan.find(".MILLI.,.METRE.") != std::string::npos) {
            return "mm";
        }
        if (scan.find(".CENTI.,.METRE.") != std::string::npos) {
            return "cm";
        }
        if (scan.find("SI_UNIT($,.METRE.)") != std::string::npos ||
            scan.find("SI_UNIT( $, .METRE. )") != std::string::npos) {
            return "m";
        }
        return "mm";
    }

    return "unknown";
}

}

#ifdef FREEFOAM_WITH_OCCT

#include <BRepTools.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <IGESControl_Controller.hxx>
#include <IGESControl_Reader.hxx>
#include <Interface_Static.hxx>
#include <STEPControl_Controller.hxx>
#include <STEPControl_Reader.hxx>
#include <TopoDS_Shape.hxx>
#include <mutex>

namespace ff {

static std::once_flag g_occt_ctrl_once;
static std::mutex g_occt_unit_mu;

static const char* mapUnitToOcctCode(const std::string& unit) {
    struct UnitEntry {
        const char* unit;
        const char* occt;
    };
    static constexpr UnitEntry kTable[] = {
        {"m", "M"},
        {"cm", "CM"},
        {"in", "IN"},
        {"ft", "FT"},
    };
    for (const auto& entry : kTable) {
        if (unit == entry.unit) return entry.occt;
    }
    return "MM";
}

bool occtConvertStepIgesToBrep(
    const std::string& in_path,
    const std::string& out_brep_path,
    std::string& err
) {
    try {
        std::call_once(g_occt_ctrl_once, []() {
            STEPControl_Controller::Init();
            IGESControl_Controller::Init();
        });

        const std::string ext = lowerExt(in_path);
        const std::string det = detectStepIgesUnit(in_path);
        const char* raw_unit = mapUnitToOcctCode(det);

        TopoDS_Shape shape;
        {
            std::lock_guard<std::mutex> lk(g_occt_unit_mu);
            Interface_Static::SetCVal("xstep.cascade.unit", raw_unit);
            if (ext == "stp" || ext == "step") {
                STEPControl_Reader reader;
                const IFSelect_ReturnStatus st = reader.ReadFile(in_path.c_str());
                if (st != IFSelect_RetDone) {
                    err = "OCCT STEPControl_Reader::ReadFile failed (status=" + std::to_string(static_cast<int>(st)) + ")";
                    return false;
                }
                reader.TransferRoots();
                shape = reader.OneShape();
            } else if (ext == "igs" || ext == "iges") {
                IGESControl_Reader reader;
                const IFSelect_ReturnStatus st = reader.ReadFile(in_path.c_str());
                if (st != IFSelect_RetDone) {
                    err = "OCCT IGESControl_Reader::ReadFile failed (status=" + std::to_string(static_cast<int>(st)) + ")";
                    return false;
                }
                reader.TransferRoots();
                shape = reader.OneShape();
            } else {
                err = "occtConvertStepIgesToBrep: unsupported extension '." + ext + "'";
                return false;
            }
        }

        if (shape.IsNull()) {
            err = "OCCT reader produced a null TopoDS_Shape for: " + in_path;
            return false;
        }

        if (!BRepTools::Write(shape, out_brep_path.c_str())) {
            err = "OCCT BRepTools::Write failed for: " + out_brep_path;
            return false;
        }
        return true;
    } catch (const std::exception& ex) {
        err = std::string("OCCT exception: ") + ex.what();
        return false;
    } catch (...) {
        err = "Unknown OCCT exception while translating CAD file";
        return false;
    }
}

}

#else

namespace ff {

bool occtConvertStepIgesToBrep(
    const std::string&,
    const std::string&,
    std::string& err
) {
    err = "freeFOAMEngine was built without OCCT support (pass -DOCCT_ROOT=<path-to-occt-sdk>)";
    return false;
}

}

#endif
