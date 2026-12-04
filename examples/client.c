#include "ftg.h"
#include <stdio.h>
#include <string.h>

int main(int argc, const char **argv) {
    if (argc != 2) return 64;
    char *reply = pc_call(argv[1], NULL, NULL);
    if (!reply) return 70;
    puts(reply);
    int success = strstr(reply, "\"ok\":true") != NULL;
    pc_free(reply);
    return success ? 0 : 1;
}
