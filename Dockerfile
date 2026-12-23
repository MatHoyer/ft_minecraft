FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p server

FROM debian:bookworm-slim
COPY --from=build /src/target/release/server /usr/local/bin/server
# A volume starts with the owner of the folder it covers.
RUN install -d -o 1000 -g 1000 /save
USER 1000
VOLUME /save
EXPOSE 4242
ENTRYPOINT ["server"]
CMD ["4242", "/save"]
