#ifndef PROTO_EXEC_H
#define PROTO_EXEC_H

#include <exec/types.h>

struct Library;

/* The fixture has no resources, so the library never finds EFI firmware. */
#define OpenResource(name) ((struct Library *)0)

#endif
