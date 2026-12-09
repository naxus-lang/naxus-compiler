#include <stdlib.h>
#include <string.h>

typedef struct NaxusListString {
    char **items;
    size_t len;
    size_t cap;
} NaxusListString;

static char *copy_cstr(const char *s) {
    if (s == NULL) {
        s = "";
    }
    size_t n = strlen(s);
    char *p = (char *)malloc(n + 1);
    if (p == NULL) {
        return NULL;
    }
    memcpy(p, s, n + 1);
    return p;
}

void *naxus_list_string_new(void) {
    NaxusListString *l = (NaxusListString *)calloc(1, sizeof(NaxusListString));
    return l;
}

void naxus_list_string_push_cstr(void *list, const char *cstr) {
    NaxusListString *l = (NaxusListString *)list;
    if (l == NULL) {
        return;
    }
    char *owned = copy_cstr(cstr);
    if (owned == NULL) {
        return;
    }
    if (l->len + 1 > l->cap) {
        size_t nc = l->cap == 0 ? 8 : l->cap * 2;
        char **ni = (char **)realloc(l->items, nc * sizeof(char *));
        if (ni == NULL) {
            free(owned);
            return;
        }
        l->items = ni;
        l->cap = nc;
    }
    l->items[l->len++] = owned;
}