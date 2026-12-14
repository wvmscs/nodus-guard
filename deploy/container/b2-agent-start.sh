#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Start of the image `b2` (deploy/container/Containerfile): the analysis node of B2 (T3).
# 1. Makes the B2 node's identity in $B2_HOME at the first start (b2 init).
# 2. Starts the node (b2 run) and waits until it answers (b2 status).
# 3. Starts `nodus-guard agent` on that node; its options are the container's arguments.
# When either stops, the other is stopped and the container ends with that status: the
# container's restart policy starts both again. Settings come from the environment
# (--env-file), never from this file. Manual: docs/CONTAINER.md.
set -euo pipefail
# The node's identity and data: for this user only.
umask 077
node=""
guard=""
stop() { for p in "$node" "$guard"; do [[ -n "$p" ]] && kill "$p" 2>/dev/null; done; return 0; }
trap 'stop; exit 143' TERM INT

case "${1:-}" in
  -h|--help)
    echo "Usage: <image> [options of nodus-guard agent]"
    echo "Environment: B2_HOME (default /data/b2), B2_NICKNAME (first start, default nodus-guard),"
    echo "B2_PIN (when the node has a PIN), B2_RUN_ARGS (options of b2 run),"
    echo "B2_START_WAIT_S (wait for the node in seconds, default 300)."
    echo
    exec nodus-guard agent --help
    ;;
esac

home="${B2_HOME:-/data/b2}"
export B2_HOME="$home"
wait_s="${B2_START_WAIT_S:-300}"
[[ $wait_s =~ ^[0-9]+$ ]] || { echo "b2-agent-start: B2_START_WAIT_S must be a number of seconds" >&2; exit 2; }

# The identity, once: config.toml is the node's settings file (b2 init writes it).
if [[ ! -f "$home/config.toml" ]]; then
  mkdir -p "$home"
  b2 init --nickname "${B2_NICKNAME:-nodus-guard}"
fi

# B2_RUN_ARGS holds several options, cut at spaces (no quotes, no file patterns).
read -r -a run_args <<<"${B2_RUN_ARGS:-}"
b2 run "${run_args[@]}" &
node=$!
for _ in $(seq 1 "$wait_s"); do
  b2 status >/dev/null 2>&1 && break
  kill -0 "$node" 2>/dev/null || { wait "$node"; exit $?; }
  sleep 1
done
b2 status >/dev/null 2>&1 || { echo "b2-agent-start: the node does not answer after ${wait_s} s" >&2; stop; exit 1; }
b2 status

nodus-guard agent --b2 b2 --b2-dir "$home" "$@" &
guard=$!
status=0
wait -n "$node" "$guard" || status=$?
stop
wait || true
exit "$status"
