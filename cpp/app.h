#pragma once

#include <cstdint>

namespace perch {

// Create the application, load the QML and run the event loop; returns the
// exit code.
std::int32_t run_app();

} // namespace perch
