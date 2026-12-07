#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>

typedef struct NaxusString {
    const char *data;
    unsigned long len;
} NaxusString;

typedef const NaxusString *(*NaxusHttpHandleFn)(void *inst);

static int is_get_root(const char *buf, size_t n) {
    const char *prefix = "GET ";
    size_t plen = 4;
    if (n < plen) {
        return 0;
    }
    if (memcmp(buf, prefix, plen) != 0) {
        return 0;
    }
    const char *path_start = buf + plen;
    const char *path_end = path_start;
    while ((size_t)(path_end - buf) < n && *path_end != ' ' && *path_end != '\r' && *path_end != '\n') {
        path_end++;
    }
    size_t path_len = (size_t)(path_end - path_start);
    return path_len == 1 && path_start[0] == '/';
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

        if (is_get_root(buf, (size_t)n)) {
            const NaxusString *body = handle(inst);
            const char *data = "";
            size_t len = 0;
            if (body != NULL && body->data != NULL) {
                data = body->data;
                len = body->len;
            }
            send_response(cli, 200, "OK", data, len);
        } else {
            static const char not_found[] = "Not Found";
            send_response(cli, 404, "Not Found", not_found, sizeof(not_found) - 1);
        }
        close(cli);
    }
    close(srv);
    return 0.0;
}