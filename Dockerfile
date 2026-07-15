FROM rust:1 AS build
WORKDIR /app

RUN rustup target add wasm32-unknown-unknown \
  && cargo install trunk --locked

COPY Cargo.toml Cargo.lock Trunk.toml index.html styles.css ./
COPY src ./src
COPY assets ./assets
COPY Terminus ./Terminus

RUN trunk build --release

FROM caddy:2-alpine AS runner
WORKDIR /srv
ENV PORT=3000

COPY --from=build /app/dist /srv

EXPOSE 3000

CMD ["sh", "-c", "caddy file-server --listen :${PORT} --root /srv"]
