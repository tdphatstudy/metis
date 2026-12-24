#!/bin/sh
# Development helpers. Usage:
#   scripts/dev.sh build                     optimized metis and dump_dom in target/fast
#   scripts/dev.sh corpus                    score the offline render corpus (static and scripted)
#   scripts/dev.sh shot OUT.png URL SECS [KEYS...]   screenshot of a live session
set -eu
cd "$(dirname "$0")/.."

build() {
    cargo build --locked --profile fast --bin metis --example dump_dom
}

case "${1:-}" in
build)
    build
    ;;
corpus)
    build
    out=target/corpus
    mkdir -p "$out"
    export METIS_DUMP_BINARY="$PWD/target/fast/examples/dump_dom"
    python3 tests/render_quality.py run >"$out/static.log" 2>&1 &
    static=$!
    python3 tests/render_quality.py run --js >"$out/js.log" 2>&1 &
    js=$!
    status=0
    wait "$static" || status=1
    wait "$js" || status=1
    for mode in static js; do
        echo "== $mode ($out/$mode.log)"
        sed -n '/FAILED\|PASS\|->/p' "$out/$mode.log"
    done
    exit "$status"
    ;;
shot)
    shift
    build
    METIS_TEST_BINARY="${METIS_TEST_BINARY:-$PWD/target/fast/metis}" exec python3 scripts/shot.py "$@"
    ;;
*)
    sed -n '2,5p' "$0"
    exit 2
    ;;
esac
