/* Private host generator clock. Explicit dates in module inputs take precedence. */
#ifndef AROS_TOOLS_BUILD_TIMESTAMP_H
#define AROS_TOOLS_BUILD_TIMESTAMP_H
/* Expose strptime before this forced include loads glibc's time.h. */
#ifdef __linux__
#ifndef _XOPEN_SOURCE
#define _XOPEN_SOURCE 700
#endif
#ifndef _DEFAULT_SOURCE
#define _DEFAULT_SOURCE 1
#endif
#endif
#include <time.h>

_Static_assert((time_t)AROS_SOURCE_DATE_EPOCH == AROS_SOURCE_DATE_EPOCH,
               "source epoch is outside the host time_t range");

static inline time_t aros_build_time(time_t *out)
{
    const time_t stamp = (time_t)AROS_SOURCE_DATE_EPOCH;
    if (out)
        *out = stamp;
    return stamp;
}

#define time(out) aros_build_time(out)
#define localtime(value) gmtime(value)
#endif
