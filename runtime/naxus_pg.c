#include <stdlib.h>
#include <string.h>
#include <libpq-fe.h>

typedef struct NaxusString {
    const char *data;
    unsigned long len;
} NaxusString;

void *naxus_pg_connect(const NaxusString *conninfo) {
    if (conninfo == NULL || conninfo->data == NULL) {
        return NULL;
    }
    PGconn *conn = PQconnectdb(conninfo->data);
    if (conn == NULL) {
        return NULL;
    }
    if (PQstatus(conn) != CONNECTION_OK) {
        PQfinish(conn);
        return NULL;
    }
    return conn;
}

double naxus_pg_close(void *conn) {
    if (conn != NULL) {
        PQfinish((PGconn *)conn);
    }
    return 0.0;
}

double naxus_pg_scalar(void *conn, const NaxusString *sql) {
    if (conn == NULL || sql == NULL || sql->data == NULL) {
        return -1.0;
    }
    PGresult *res = PQexec((PGconn *)conn, sql->data);
    if (res == NULL) {
        return -1.0;
    }
    ExecStatusType st = PQresultStatus(res);
    if (st != PGRES_TUPLES_OK) {
        PQclear(res);
        return -1.0;
    }
    if (PQntuples(res) < 1 || PQnfields(res) < 1) {
        PQclear(res);
        return -1.0;
    }
    const char *val = PQgetvalue(res, 0, 0);
    if (val == NULL) {
        PQclear(res);
        return -1.0;
    }
    char *end = NULL;
    double out = strtod(val, &end);
    if (end == val) {
        PQclear(res);
        return -1.0;
    }
    PQclear(res);
    return out;
}