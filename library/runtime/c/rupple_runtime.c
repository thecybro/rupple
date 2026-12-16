/*
 * Hosted C implementation of platform-dependent Rupple std operations.
 * This translation unit is emitted separately from application and Rupple std C.
 */
#include "rupple_runtime.h"

#include <stdio.h>

void rpl_v1_rt_print_i64(rupple_int value) {
    printf("%lld\n", (long long)value);
}

