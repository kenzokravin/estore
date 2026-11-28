FROM rust:1-slim-bookworm AS build
WORKDIR /app
# Cache deps: build a stub first, then the real sources.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src target/release/deps/southstar_api*
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 app && mkdir -p /app/uploads && chown app /app/uploads
WORKDIR /app
COPY --from=build /app/target/release/southstar-api /usr/local/bin/southstar-api
USER app
ENV BIND=0.0.0.0:8080 UPLOAD_DIR=/app/uploads
EXPOSE 8080
CMD ["southstar-api", "serve"]
