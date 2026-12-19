#pragma once

#include <cstdint>

#include "rust/cxx.h"

namespace perch {

// Create the application, load the QML and run the event loop; returns the
// exit code.
std::int32_t run_app();

// Call `changed` when the network's reachability or transport medium
// changes, if Qt has a network information backend here.
void watch_network(rust::Fn<void()> changed);

} // namespace perch
