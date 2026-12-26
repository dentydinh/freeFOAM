#pragma once

#include "ffExport.hpp"

#include <string>

namespace ff {

FF_OCCT_API std::string detectStepIgesUnit(const std::string& inPath);

FF_OCCT_API bool occtConvertStepIgesToBrep(
    const std::string& inPath,
    const std::string& outBrepPath,
    std::string& err
);

}
