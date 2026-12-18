# Telefonie-Bot der Vermittlungskonsole
# Build-Kontext ist das Repo-Root (CHANGELOG.md wird eingebettet).

FROM rust:1-bookworm AS build
ARG GIT_COMMIT=dev
ARG BUILD_DATE=
ENV GIT_COMMIT=${GIT_COMMIT} BUILD_DATE=${BUILD_DATE}
WORKDIR /src
COPY CHANGELOG.md ./
COPY bot ./bot
RUN cd bot && cargo build --release --locked

FROM gcr.io/distroless/cc-debian12:nonroot
LABEL org.opencontainers.image.source="https://github.com/mozilla0/spfx-teams-attendant" \
      org.opencontainers.image.description="Telefonie-Bot der Vermittlungskonsole" \
      org.opencontainers.image.licenses="AGPL-3.0-only"
COPY --from=build /src/bot/target/release/attendant-bot /attendant-bot
USER nonroot
EXPOSE 8080
ENTRYPOINT ["/attendant-bot"]
