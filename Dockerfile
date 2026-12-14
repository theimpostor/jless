# syntax=docker/dockerfile:1

FROM rust:1.100.1-slim-trixie AS builder
WORKDIR /build
ARG TARGETARCH
ARG TARGETVARIANT
ENV CARGO_HOME=/var/cache/cargo \
    CARGO_TARGET_DIR=/var/cache/target

# Keep Cargo's registry, Git sources and locks together. Rebuild the local
# crate even when a checkout has older timestamps than the cached artifacts.
RUN --mount=type=bind,source=Cargo.toml,target=/build/Cargo.toml \
    --mount=type=bind,source=Cargo.lock,target=/build/Cargo.lock \
    --mount=type=bind,source=src,target=/build/src \
    --mount=type=cache,id=jless-cargo,target=/var/cache/cargo \
    --mount=type=cache,id=jless-target-${TARGETARCH}${TARGETVARIANT},target=/var/cache/target,sharing=locked \
    cargo clean --locked --release --package jless && \
    cargo build --locked --release --bin jless && \
    install -Dm755 "$CARGO_TARGET_DIR/release/jless" /out/jless

FROM ubuntu:26.04
ARG TARGETARCH
ARG TARGETVARIANT

# The in-app help screen uses less. Let BuildKit retain APT's downloads.
RUN --mount=type=cache,id=jless-ubuntu26-apt-${TARGETARCH}${TARGETVARIANT},target=/var/cache/apt,sharing=locked \
    --mount=type=cache,id=jless-ubuntu26-lists-${TARGETARCH}${TARGETVARIANT},target=/var/lib/apt/lists,sharing=locked \
    rm -f /etc/apt/apt.conf.d/docker-clean && \
    apt-get update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends less

COPY --from=builder /out/jless /usr/local/bin/jless
COPY LICENSE /usr/share/doc/jless/copyright
WORKDIR /data
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/jless"]
