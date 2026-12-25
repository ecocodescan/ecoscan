# Build from the repository root with docker build -t localhost/ecoscan-cli:local ecoscan-cli
FROM docker.io/library/rust:1-bookworm AS build
WORKDIR /build
RUN apt-get update && apt-get install -y --no-install-recommends cmake \
    && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY rules/native.inc rules/native.inc
RUN cargo build --locked --release --bin ecoscan

FROM docker.io/library/debian:bookworm-slim
LABEL org.opencontainers.image.title="Ecoscan CLI" \
      org.opencontainers.image.licenses="GPL-3.0-or-later"
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git time \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 ecoscan \
    && useradd --uid 10001 --gid 10001 --create-home ecoscan
COPY --from=build /build/target/release/ecoscan /usr/local/bin/ecoscan
COPY LICENSE /usr/share/doc/ecoscan/LICENSE
ENV HOME=/home/ecoscan
WORKDIR /workspace
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/ecoscan"]
CMD ["--help"]
