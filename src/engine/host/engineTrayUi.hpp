#pragma once

#ifdef _WIN32
#include <filesystem>

namespace ff {

int runEngineManagerTrayUi(const std::filesystem::path& exePath);

}
#endif
