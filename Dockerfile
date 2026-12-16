# syntax=docker/dockerfile:1
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY migrations ./migrations
COPY templates ./templates
COPY static ./static
COPY i18n ./i18n
COPY assets ./assets
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates ghostscript && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /app portal && mkdir -p /app/storage && chown portal /app/storage
COPY --from=build /src/target/release/wisecloud-portal /usr/local/bin/wisecloud-portal
USER portal
WORKDIR /app
ENV BIND=0.0.0.0:3000 STORAGE_DIR=/app/storage
EXPOSE 3000
VOLUME ["/app/storage"]
HEALTHCHECK --interval=30s --timeout=5s CMD ["/bin/bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/3000 && printf 'GET /healthz HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q ok <&3"]
ENTRYPOINT ["wisecloud-portal"]
CMD ["serve"]
