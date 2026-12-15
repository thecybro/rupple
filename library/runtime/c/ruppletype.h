/*
 * Primitive Rupple-to-C ABI types shared by generated C and the native runtime.
 * Keep platform C headers behind this boundary so generated code uses only
 * Rupple-owned type names.
 */
#ifndef RUPPLE_TYPE_H
#define RUPPLE_TYPE_H

#include <stdbool.h>
#include <stdint.h>

typedef int64_t rupple_int;
typedef bool rupple_bool;

#endif /* RUPPLE_TYPE_H */
