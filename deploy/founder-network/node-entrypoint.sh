#!/bin/sh
set -eu

if [ "$#" -ne 1 ]; then
    echo 'usage: node-entrypoint NODE_NUMBER' >&2
    exit 2
fi
node=$1
case "$node" in 1|2|3|4) ;; *) echo 'node must be 1-4' >&2; exit 2 ;; esac
state=/state/node-$node
genesis=/state/network/application-genesis.pb
socket=$state/abci.sock

if [ ! -f "$genesis" ] || [ ! -d "$state/comet/config" ]; then
    echo 'founder network state is incomplete' >&2
    exit 1
fi
if [ -e "$socket" ]; then
    if [ ! -S "$socket" ]; then
        echo 'refusing to replace non-socket ABCI endpoint' >&2
        exit 1
    fi
    rm -- "$socket"
fi

pids=''
stop() {
    trap - TERM INT EXIT
    if [ -n "$pids" ]; then
        kill -TERM $pids 2>/dev/null || true
        wait $pids 2>/dev/null || true
    fi
}
trap stop TERM INT EXIT

dainet-consensus-adapter --reference "$genesis" "$state/application.sqlite3" "$socket" &
pids="$!"
for attempt in $(seq 1 100); do
    [ -S "$socket" ] && break
    sleep 0.1
done
if [ ! -S "$socket" ]; then
    echo 'ABCI adapter did not create its socket' >&2
    exit 1
fi
cometbft start --home "$state/comet" &
pids="$pids $!"

if [ -f "$state/dainet.toml" ]; then
    dainetd --config "$state/dainet.toml" &
    pids="$pids $!"
fi

while :; do
    for pid in $pids; do
        if ! kill -0 "$pid" 2>/dev/null; then
            wait "$pid" || true
            echo 'a founder-network process exited; stopping the container' >&2
            exit 1
        fi
    done
    sleep 1
done
