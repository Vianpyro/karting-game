# From the repository root: docker build -f apps/server/Dockerfile .
FROM node:26-alpine@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS page
WORKDIR /src/apps/controller
COPY apps/controller/package.json apps/controller/package-lock.json ./
RUN npm ci --ignore-scripts
COPY apps/controller ./
COPY apps/game/assets/fonts /src/apps/game/assets/fonts
RUN npx vite build

FROM alpine:3.25.1@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e AS server
RUN apk add --no-cache build-base rustup
WORKDIR /src
COPY . .
# Without it the server has the number of the manifest.
ARG KARTING_VERSION
# The toolchain file also asks for tools that only serve development.
RUN export PATH="$PATH:$HOME/.cargo/bin" \
    RUSTUP_TOOLCHAIN="$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)" \
  && rustup-init -y --no-modify-path --profile minimal --default-toolchain "$RUSTUP_TOOLCHAIN" \
  && cargo build --locked --profile dist -p server

FROM alpine:3.25.1@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e
COPY --from=server /src/target/dist/server /usr/local/bin/karting-server
COPY --from=page /src/apps/controller/dist /srv/page
# A host takes them from here, so that they always match the server.
COPY deploy /srv/deploy
ENV KARTING_PAGE=/srv/page
USER nobody
EXPOSE 8080 53281/udp
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --start-interval=1s \
  CMD ["wget", "-qO", "/dev/null", "http://127.0.0.1:8080/health"]
CMD ["karting-server"]
