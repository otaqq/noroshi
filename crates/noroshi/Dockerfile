# syntax=docker/dockerfile:1
# noroshi image: the static (musl) binary on scratch. Build from the repository root:
#   docker build -f crates/noroshi/Dockerfile -t noroshi .
# Only the binary, written to ./out:
#   docker build -f crates/noroshi/Dockerfile --target bin --output type=local,dest=out .
FROM rust:1.99-alpine3.24 AS builder
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY fixtures ./fixtures
COPY images/icon.svg ./images/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p noroshi && \
    cp target/release/noroshi /usr/local/bin/

FROM scratch AS bin
COPY --from=builder /usr/local/bin/noroshi /

# The state folder, owned by the runtime user (scratch has no mkdir); kept apart from the builder so that the release
# image does not compile anything
FROM alpine:3.24 AS statedir
RUN mkdir /state

FROM scratch AS runtime
LABEL org.opencontainers.image.source=https://github.com/otaqq/noroshi \
      org.opencontainers.image.description="Forward alert emails from an IMAP mailbox to chat apps" \
      org.opencontainers.image.licenses=Apache-2.0
USER 65532:65532
COPY --from=statedir --chown=65532:65532 /state /var/lib/noroshi
VOLUME /var/lib/noroshi
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/noroshi"]
CMD ["run"]

# Published images (.github/workflows/release.yml): the release binaries, built natively per architecture and put in
# bin/<arch>/ beforehand, so the multi-arch image needs no emulation and holds the same files as the release.
FROM runtime AS release
ARG TARGETARCH
COPY --chmod=755 bin/${TARGETARCH}/noroshi /usr/local/bin/

# Default target (last stage): built from source
FROM runtime AS production
COPY --from=builder /usr/local/bin/noroshi /usr/local/bin/
