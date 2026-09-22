FROM debian:bookworm-slim

COPY target/x86_64-unknown-linux-musl/release/dainet /usr/local/bin/dainet
COPY target/x86_64-unknown-linux-musl/release/dainetd /usr/local/bin/dainetd
COPY target/x86_64-unknown-linux-musl/release/dainet-consensus-adapter /usr/local/bin/dainet-consensus-adapter
COPY target/x86_64-unknown-linux-musl/release/dainet-public-bootstrap /usr/local/bin/dainet-public-bootstrap
COPY target/x86_64-unknown-linux-musl/release/dainet-profile-generate /usr/local/bin/dainet-profile-generate
COPY .build/tools/cometbft-v0.38.25 /usr/local/bin/cometbft
COPY deploy/founder-network/node-entrypoint.sh /usr/local/bin/node-entrypoint

RUN chmod 0755 /usr/local/bin/*
ENTRYPOINT ["/usr/local/bin/node-entrypoint"]
