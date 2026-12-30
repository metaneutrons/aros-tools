#ifndef HARDWARE_EFI_TYPES_H
#define HARDWARE_EFI_TYPES_H

#include <stdint.h>

typedef struct { uint32_t a; uint16_t b, c, d; uint64_t node; } uuid_t;

#define MAKE_UUID(a, b, c, d, node) { a, b, c, d, node }

#endif
