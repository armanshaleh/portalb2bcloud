# syntax=docker/dockerfile:1
FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY migrations ./migrations
COPY templates ./templates
COPY static ./static
COPY i18n ./i18n
COPY assets ./assets
# S&K penawaran bawaan dibaca saat kompilasi (include_str! di billing_pdf.rs).
COPY docs/SK_PENAWARAN.md ./docs/SK_PENAWARAN.md
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates ghostscript && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /app portal && mkdir -p /app/storage && chown portal /app/storage
COPY --from=build /src/target/release/wise-zone /usr/local/bin/wise-zone
# Nama lama tetap jalan (perintah atau pengaturan Easypanel yang sudah ada).
RUN ln -s wise-zone /usr/local/bin/wisecloud-portal
COPY --from=web /web/build /app/web/build
USER portal
WORKDIR /app
ENV BIND=0.0.0.0:3000 STORAGE_DIR=/app/storage WEB_DIR=/app/web/build
EXPOSE 3000
VOLUME ["/app/storage"]
HEALTHCHECK --interval=30s --timeout=5s CMD ["/bin/bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/3000 && printf 'GET /healthz HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q ok <&3"]
ENTRYPOINT ["wise-zone"]
CMD ["serve"]
