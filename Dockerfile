# Build once, run small. Works on Fly.io, Railway, Render or any Docker host.
FROM rust:1-slim AS build
WORKDIR /app
COPY . .
RUN cargo build --release

FROM debian:stable-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/github-wrapped /usr/local/bin/github-wrapped
ENV PORT=8080 CACHE_DIR=/data
VOLUME /data
EXPOSE 8080
CMD ["github-wrapped", "serve"]
