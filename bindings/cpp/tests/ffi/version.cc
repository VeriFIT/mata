#include <regex>

#include <catch2/catch_test_macros.hpp>

#include "mata/ffi/version.hh"

TEST_CASE("mata::ffi::version()") { CHECK(std::regex_match(mata::ffi::version(), std::regex{R"(\d+\.\d+\.\d+.*)"})); }
