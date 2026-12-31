// The shared kernels: one source, one artifact, which the seal of the test shaders compiles for the
// sealed tests of `src/sealed_tests.rs` and for those of whoever records a kernel.
#define T3DD_TARGET_METAL
#include "../../shaders/kernels.slang"
