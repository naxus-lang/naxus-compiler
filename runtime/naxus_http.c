#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <unistd.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

typedef struct NaxusString {
    const char *data;
    unsigned long len;
} NaxusString;

typedef struct {
    const NaxusString *method;
    const NaxusString *path;
    const NaxusString *query;
    const NaxusString *body;
    void *headers;
} NaxusHttpRequest;

extern void *naxus_map_new(void);
extern double naxus_map_set_string(void *inst, const NaxusString *key, const NaxusString *val);

typedef struct {
    double status;
    const NaxusString *body;
} NaxusHttpResponse;

typedef const NaxusHttpResponse *(*NaxusHttpHandleFn)(void *inst, const NaxusHttpRequest *req);

static int parse_request_line(
    const char *buf,
    size_t n,
    char *method_buf,
    size_t method_cap,
    char *path_buf,
    size_t path_cap) {
    const char *line_end = buf;
    while ((size_t)(line_end - buf) < n && *line_end != '\r' && *line_end != '\n') {
        line_end++;
    }
    size_t line_len = (size_t)(line_end - buf);
    if (line_len == 0) {
        return 0;
    }

    size_t i = 0;
    while (i < line_len && buf[i] != ' ') {
        if (i + 1 >= method_cap) {
            return 0;
        }
        method_buf[i] = buf[i];
        i++;
    }
    method_buf[i] = '\0';
    if (i >= line_len || buf[i] != ' ') {
        return 0;
    }
    i++;

    size_t p = 0;
    while (i < line_len && buf[i] != ' ' && buf[i] != '\r' && buf[i] != '\n') {
        if (p + 1 >= path_cap) {
            return 0;
        }
        path_buf[p++] = buf[i++];
    }
    path_buf[p] = '\0';
    if (p == 0) {
        return 0;
    }
    return 1;
}

static void split_path_query(char *path_buf, char *query_buf, size_t query_cap) {
    if (query_cap > 0) {
        query_buf[0] = '\0';
    }
    char *q = strchr(path_buf, '?');
    if (q == NULL) {
        return;
    }
    if (query_cap > 1) {
        snprintf(query_buf, query_cap, "%s", q + 1);
    }
    *q = '\0';
}

static void header_name_lower(char *dst, size_t cap, const char *src, size_t src_len) {
    size_t n = src_len;
    if (n >= cap) {
        n = cap - 1;
    }
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)src[i];
        if (c >= 'A' && c <= 'Z') {
            dst[i] = (char)(c - 'A' + 'a');
        } else {
            dst[i] = (char)c;
        }
    }
    dst[n] = '\0';
}

static void fill_headers_from_block(void *map, const char *hdr, size_t hdr_len) {
    if (map == NULL || hdr == NULL || hdr_len == 0) {
        return;
    }
    const char *p = hdr;
    const char *end = hdr + hdr_len;
    while (p < end && (*p == '\r' || *p == '\n')) {
        p++;
    }
    const char *line = p;
    while (line < end) {
        const char *eol = line;
        while (eol < end && *eol != '\n') {
            eol++;
        }
        size_t line_len = (size_t)(eol - line);
        if (line_len > 0 && line[line_len - 1] == '\r') {
            line_len--;
        }
        if (line_len == 0) {
            break;
        }
        const char *colon = memchr(line, ':', line_len);
        if (colon != NULL && colon > line) {
            size_t key_len = (size_t)(colon - line);
            const char *val = colon + 1;
            size_t val_len = line_len - key_len - 1;
            while (val_len > 0 && (*val == ' ' || *val == '\t')) {
                val++;
                val_len--;
            }
            char key_buf[256];
            header_name_lower(key_buf, sizeof(key_buf), line, key_len);
            NaxusString key = { key_buf, strlen(key_buf) };
            NaxusString valstr = { "", 0 };
            char val_buf[1024];
            if (val_len >= sizeof(val_buf)) {
                val_len = sizeof(val_buf) - 1;
            }
            if (val_len > 0) {
                memcpy(val_buf, val, val_len);
                val_buf[val_len] = '\0';
                valstr.data = val_buf;
                valstr.len = val_len;
            }
            naxus_map_set_string(map, &key, &valstr);
        }
        line = eol + 1;
    }
}

static const char *header_body_sep(const char *buf, size_t n) {
    for (size_t i = 0; i + 3 < n; i++) {
        if (buf[i] == '\r' && buf[i + 1] == '\n' && buf[i + 2] == '\r' && buf[i + 3] == '\n') {
            return buf + i + 4;
        }
    }
    return NULL;
}

static int parse_content_length(const char *hdr, size_t hdr_len, size_t *out) {
    const char *key = "Content-Length:";
    const char *p = hdr;
    while ((size_t)(p - hdr) + strlen(key) <= hdr_len) {
        if (strncasecmp(p, key, strlen(key)) == 0) {
            p += strlen(key);
            while (p < hdr + hdr_len && (*p == ' ' || *p == '\t')) {
                p++;
            }
            char *end = NULL;
            long v = strtol(p, &end, 10);
            if (end == p || v < 0) {
                return 0;
            }
            *out = (size_t)v;
            return 1;
        }
        const char *nl = memchr(p, '\n', (size_t)(hdr + hdr_len - p));
        if (nl == NULL) {
            break;
        }
        p = nl + 1;
    }
    return 0;
}

static long long route_param_int_cstr(const char *pattern, const char *path) {
    if (pattern == NULL || path == NULL) {
        return -1;
    }
    const char *colon = strrchr(pattern, ':');
    if (colon == NULL || colon <= pattern || colon[-1] != '/') {
        return strcmp(pattern, path) == 0 ? 0 : -1;
    }
    size_t prefix_len = (size_t)(colon - pattern);
    if (strncmp(pattern, path, prefix_len) != 0) {
        return -1;
    }
    const char *param = path + prefix_len;
    if (*param == '\0') {
        return -1;
    }
    if (strchr(param, '/') != NULL) {
        return -1;
    }
    char *end = NULL;
    long long v = strtoll(param, &end, 10);
    if (end == param || *end != '\0') {
        return -1;
    }
    return v;
}

long long naxus_http_route_param_int(const NaxusString *pattern, const NaxusString *path) {
    if (pattern == NULL || path == NULL || pattern->data == NULL || path->data == NULL) {
        return -1;
    }
    return route_param_int_cstr(pattern->data, path->data);
}

double naxus_http_route_param_match(const NaxusString *pattern, const NaxusString *path) {
    if (pattern == NULL || path == NULL) {
        return 0.0;
    }
    return naxus_http_route_param_int(pattern, path) >= 0 ? 1.0 : 0.0;
}

static void send_response(int fd, int code, const char *status, const char *body, size_t body_len) {
    char hdr[256];
    int hlen = snprintf(
        hdr,
        sizeof(hdr),
        "HTTP/1.1 %d %s\r\nContent-Type: text/plain\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n",
        code,
        status,
        body_len);
    if (hlen > 0) {
        send(fd, hdr, (size_t)hlen, 0);
    }
    if (body_len > 0 && body != NULL) {
        send(fd, body, body_len, 0);
    }
}

double naxus_http_serve(double port, void *inst, NaxusHttpHandleFn handle) {
    if (handle == NULL || inst == NULL) {
        fprintf(stderr, "naxus_http_serve: handler または instance が NULL です\n");
        return 1.0;
    }
    int srv = socket(AF_INET, SOCK_STREAM, 0);
    if (srv < 0) {
        perror("socket");
        return 1.0;
    }
    int opt = 1;
    setsockopt(srv, SOL_SOCKET, SO_REUSEADDR, &opt, sizeof(opt));

    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_ANY);
    addr.sin_port = htons((uint16_t)(int)port);

    if (bind(srv, (struct sockaddr *)&addr, sizeof(addr)) < 0) {
        perror("bind");
        close(srv);
        return 1.0;
    }
    if (listen(srv, 8) < 0) {
        perror("listen");
        close(srv);
        return 1.0;
    }

    for (;;) {
        int cli = accept(srv, NULL, NULL);
        if (cli < 0) {
            perror("accept");
            continue;
        }
        char buf[2048];
        ssize_t n = recv(cli, buf, sizeof(buf) - 1, 0);
        if (n <= 0) {
            close(cli);
            continue;
        }
        buf[n] = '\0';

        char method_buf[32];
        char path_buf[512];
        char query_buf[512];
        if (!parse_request_line(buf, (size_t)n, method_buf, sizeof(method_buf), path_buf, sizeof(path_buf))) {
            static const char bad[] = "Bad Request";
            send_response(cli, 400, "Bad Request", bad, sizeof(bad) - 1);
            close(cli);
            continue;
        }

        split_path_query(path_buf, query_buf, sizeof(query_buf));
        NaxusString method_str = { method_buf, strlen(method_buf) };
        NaxusString path_str = { path_buf, strlen(path_buf) };
        NaxusString query_str = { query_buf, strlen(query_buf) };
        static char body_buf[4096];
        static NaxusString body_str = { "", 0 };
        body_str.data = "";
        body_str.len = 0;
        void *headers_map = naxus_map_new();
        const char *sep = header_body_sep(buf, (size_t)n);
        if (sep != NULL) {
            size_t hdr_len = (size_t)(sep - buf);
            const char *hdr_start = buf;
            const char *first_nl = memchr(buf, '\n', hdr_len);
            if (first_nl != NULL && (size_t)(first_nl - buf) < hdr_len) {
                hdr_start = first_nl + 1;
                fill_headers_from_block(headers_map, hdr_start, (size_t)(sep - hdr_start));
            }
            size_t want = (size_t)(buf + n - sep);
            size_t content_len = 0;
            if (parse_content_length(buf, hdr_len, &content_len) && content_len < want) {
                want = content_len;
            }
            if (want > sizeof(body_buf) - 1) {
                want = sizeof(body_buf) - 1;
            }
            if (want > 0) {
                memcpy(body_buf, sep, want);
                body_buf[want] = '\0';
                body_str.data = body_buf;
                body_str.len = want;
            }
        }
        NaxusHttpRequest req = {
            &method_str,
            &path_str,
            &query_str,
            &body_str,
            headers_map,
        };

        const NaxusHttpResponse *resp = handle(inst, &req);
        int code = 404;
        const char *status = "Not Found";
        const char *body = "";
        size_t body_len = 0;
        if (resp != NULL) {
            code = (int)resp->status;
            if (code >= 100 && code < 600) {
                if (code == 200) {
                    status = "OK";
                } else if (code == 404) {
                    status = "Not Found";
                } else {
                    status = "OK";
                }
            }
            if (resp->body != NULL && resp->body->data != NULL) {
                body = resp->body->data;
                body_len = resp->body->len;
            }
        }
        send_response(cli, code, status, body, body_len);
        close(cli);
    }
    close(srv);
    return 0.0;
}