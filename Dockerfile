FROM rust:1-slim-bookworm AS build
WORKDIR /src

# Build the dependencies on their own, so changing the code doesn't rebuild them.
COPY Cargo.toml Cargo.lock LICENSE ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked && rm -r src

COPY build.rs ./
COPY src src
COPY migrations migrations
COPY messages messages
COPY data data
COPY assets assets
RUN touch src/main.rs src/lib.rs && cargo build --release --locked \
    && mkdir /empty

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/rustystock /rustystock
COPY --from=build --chown=nonroot:nonroot /empty /data
ENV PORT=3000 DATABASE_PATH=/data/rustystock.db
VOLUME /data
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s CMD ["/rustystock", "healthcheck"]
ENTRYPOINT ["/rustystock"]
