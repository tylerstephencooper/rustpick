FROM rust:1 AS build
WORKDIR /app

RUN rustup target add wasm32-unknown-unknown \
  && cargo install trunk --version 0.22.2 --locked

COPY Cargo.toml Cargo.lock Trunk.toml index.html ./
COPY src ./src
COPY assets ./assets
COPY Terminus/LICENSE.txt ./Terminus/LICENSE.txt

RUN trunk build --release \
  && apt-get update && apt-get install -y --no-install-recommends brotli \
  && find dist -type f \( -name '*.wasm' -o -name '*.js' -o -name '*.html' \) \
    -exec brotli -q 11 {} + -exec gzip -9 -k {} +

FROM caddy:2-alpine AS runner
WORKDIR /srv
ENV PORT=3000

COPY Caddyfile /etc/caddy/Caddyfile
COPY --from=build /app/dist /srv

EXPOSE 3000

CMD ["caddy", "run", "--config", "/etc/caddy/Caddyfile", "--adapter", "caddyfile"]
