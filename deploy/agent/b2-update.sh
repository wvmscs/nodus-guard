#!/bin/sh
# SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Runs `b2 service install` with the b2 of B2_SOURCE when it differs from the installed
# b2 (~/.local/bin/b2). Run by nodus-guard-b2.service before each start. `b2 service
# install` copies b2 and restarts the account's `nodusretis` service: it is given the
# data folder that service already uses, so that service keeps its own node. Changes
# nothing when B2_SOURCE is empty or when both files are the same.
set -eu

installed="$HOME/.local/bin/b2"
unit="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/nodusretis.service"

if [ -z "${B2_SOURCE:-}" ]; then
    echo "b2-update: B2_SOURCE is empty: no update"
    exit 0
fi
if [ ! -x "$B2_SOURCE" ]; then
    echo "b2-update: $B2_SOURCE is not a program: no update" >&2
    exit 1
fi
if [ -f "$installed" ] && cmp -s "$B2_SOURCE" "$installed"; then
    echo "b2-update: b2 is up to date"
    exit 0
fi
if [ -f "$unit" ]; then
    # Line written by `b2 service install` (NodusRetis crates/b2-cli/src/service.rs).
    # Without it, the format changed: nothing is changed.
    folder=$(sed -n 's/^Environment=B2_HOME=//p' "$unit")
    if [ -z "$folder" ]; then
        echo "b2-update: no B2_HOME line in $unit: no update" >&2
        exit 1
    fi
    echo "b2-update: installing $B2_SOURCE (nodusretis keeps $folder)"
    exec "$B2_SOURCE" --data-dir "$folder" service install
fi
# No `nodusretis` service yet: b2 installs it for its default folder.
echo "b2-update: installing $B2_SOURCE"
exec "$B2_SOURCE" service install
