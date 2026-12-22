// The final pass of the standard range: one source, one artifact, which the seal of
// the test shaders compiles for the sealed tests of `src/sealed_tests/`.
#define T3DD_TARGET_METAL
#define T3DD_AXIS_PROFILE 0
#include "../../shaders/final_pass.slang"
