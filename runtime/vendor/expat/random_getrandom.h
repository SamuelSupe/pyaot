/* PyAOT platform hook. The source distribution omits the platform hooks. */
#include <sys/random.h>
#include <errno.h>
static int writeRandomBytes_getrandom_nonblock(void *buffer, size_t size) {
    unsigned char *p = buffer;
    while (size > 0) {
        ssize_t n = getrandom(p, size, 0);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return 0;
        p += n;
        size -= n;
    }
    return 1;
}
