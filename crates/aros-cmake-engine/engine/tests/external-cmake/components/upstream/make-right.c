#include <stdio.h>

int main(int argc, char **argv)
{
    FILE *output = argc == 2 ? fopen(argv[1], "w") : NULL;

    if (!output)
        return 1;
    fprintf(output, "int fixture_generated(void) { return %d; }\n", HOST_VALUE);
    return fclose(output) != 0;
}
