/* libc++ uses POSIX.1-2008 declarations from AROS posixc: the locale
 * functions and, since C++17, fdopen(), which posixc offers under XSI.
 * Respect an explicit feature profile, including a more restrictive one. */
#if !defined(_POSIX_C_SOURCE) && !defined(_POSIX_SOURCE) && \
    !defined(_XOPEN_SOURCE) && !defined(_GNU_SOURCE)
# define _POSIX_C_SOURCE 200809L
# define _XOPEN_SOURCE 700
#endif
