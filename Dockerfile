FROM denoland/deno:2.9.6 AS ui
WORKDIR /src
COPY package.json deno.json deno.lock ./
RUN deno task setup
COPY . .
RUN deno task build

FROM rust:1.98-bookworm AS backend
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY server server
COPY schemas schemas
COPY prompts prompts
COPY public/test-pattern.png public/test-pattern.png
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target cargo build --release --locked && cp target/release/visual-coach /usr/local/bin/

FROM debian:bookworm-slim
WORKDIR /app
COPY --from=backend /usr/local/bin/visual-coach /usr/local/bin/
COPY --from=ui /src/dist ./dist
USER 65534:65534
EXPOSE 3000
ENTRYPOINT ["visual-coach", "start"]
