# syntax=docker/dockerfile:1
FROM rust:1.99-alpine3.24 AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p noroshi \
    && cp target/release/noroshi /noroshi \
    && mkdir /state

FROM scratch
LABEL org.opencontainers.image.source=https://github.com/otaqq/noroshi \
      org.opencontainers.image.description="Forward alert emails from an IMAP mailbox to chat apps" \
      org.opencontainers.image.licenses=Apache-2.0
COPY --from=build /noroshi /noroshi
COPY --from=build --chown=65532:65532 /state /var/lib/noroshi
USER 65532:65532
ENTRYPOINT ["/noroshi"]
CMD ["run"]
