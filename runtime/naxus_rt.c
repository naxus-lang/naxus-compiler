#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct NaxusString {
    const char *data;
    unsigned long len;
} NaxusString;

NaxusString *naxus_string_dup(const NaxusString *s) {
    NaxusString *out = (NaxusString *)malloc(sizeof(NaxusString));
    if (out == NULL) {
        return NULL;
    }
    if (s == NULL || s->data == NULL || s->len == 0) {
        out->data = "";
        out->len = 0;
        return out;
    }
    char *buf = (char *)malloc(s->len + 1);
    if (buf == NULL) {
        free(out);
        return NULL;
    }
    memcpy(buf, s->data, s->len);
    buf[s->len] = '\0';
    out->data = buf;
    out->len = s->len;
    return out;
}

void naxus_print_string(const NaxusString *s) {
    if (s == NULL || s->data == NULL) {
        putchar('\n');
        return;
    }
    fwrite(s->data, 1, s->len, stdout);
    putchar('\n');
}

void naxus_console_log(double x) {
    printf("%g\n", x);
}

void naxus_console_log_many(int n, double *xs) {
    for (int i = 0; i < n; i++) {
        if (i > 0) {
            printf(" ");
        }
        printf("%g", xs[i]);
    }
    printf("\n");
}