#!/bin/sh
# SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Installs the b2 of B2_SOURCE with `b2 service install` when it differs from the
# installed b2 (~/.local/bin/b2), for the B2 node of B2_DIR. Run by
# nodus-guard-agent.service before each start. Changes nothing when B2_SOURCE is empty,
# when both files are the same, or when the user service `nodusretis` already runs
# another node (another data folder): one `nodusretis` service per user account.
set -eu

installed="$HOME/.local/bin/b2"
unit="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/nodusretis.service"

if [ -z "${B2_SOURCE:-}" ]; then
    echo "b2-update: B2_SOURCE is empty: no update"
    exit 0
fi
if [ -z "${B2_DIR:-}" ]; then
    echo "b2-update: B2_DIR is empty: set the data folder of the B2 node" >&2
    exit 1
fi
if [ ! -x "$B2_SOURCE" ]; then
    echo "b2-update: $B2_SOURCE is not a program: no update" >&2
    exit 1
fi
if [ -f "$unit" ]; then
    # Line written by `b2 service install` (NodusRetis crates/b2-cli/src/service.rs).
    # Without it, the format changed: nothing is changed.
    current=$(sed -n 's/^Environment=B2_HOME=//p' "$unit")
    if [ -z "$current" ]; then
        echo "b2-update: no B2_HOME line in $unit: no update" >&2
        exit 1
    fi
    if [ "$current" != "$B2_DIR" ]; then
        echo "b2-update: nodusretis.service runs the node of $current, not $B2_DIR: no update" >&2
        exit 1
    fi
fi
if [ -f "$installed" ] && [ -f "$unit" ] && cmp -s "$B2_SOURCE" "$installed"; then
    echo "b2-update: b2 is up to date"
    exit 0
fi
echo "b2-update: installing $B2_SOURCE"
exec "$B2_SOURCE" --data-dir "$B2_DIR" service install
