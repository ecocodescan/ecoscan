# Minimal Python 3.12 Alpine image with OpenSSL 3.x (TLS 1.3 + PQC capable) + latest Schemathesis (native OpenAPI 3.1)
FROM docker.io/library/python:3.12-alpine

RUN apk add --no-cache ca-certificates && \
    pip install --no-cache-dir "schemathesis>=4.0"

ENTRYPOINT ["schemathesis"]
