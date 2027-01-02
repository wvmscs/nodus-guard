#!/bin/sh
# SPDX-FileCopyrightText: 2026 William VITAL, FR (wvmscs)
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The one place that updates b2 for this user account. When the b2 of B2_SOURCE differs
# from the installed b2 (B2_INSTALLED), it runs `b2 service install` (the account's
# `nodusretis` service keeps its data folder and runs the new b2), then restarts the
# user services listed in B2_RESTART, so that each one runs the new b2. Changes nothing
# when B2_SOURCE is empty, when both files are the same, or when B2_INSTALLED is a link:
# `b2 service install` would put a copy in place of the link, and the account would leave
# the b2 that it shares (NodusRetis crates/b2-cli/src/service.rs, `copy_binary`).
set -eu

installed="${B2_INSTALLED:?set B2_INSTALLED, where b2 service install puts b2}"
unit="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/nodusretis.service"

if [ -z "${B2_SOURCE:-}" ]; then
    echo "b2-update: B2_SOURCE is empty: no update"
    exit 0
fi
if [ -L "$installed" ]; then
    if [ ! -x "$installed" ]; then
        echo "b2-update: $installed is a link to $(readlink "$installed"), which is not a program" >&2
        exit 1
    fi
    echo "b2-update: $installed is a link to $(readlink "$installed"): no install, the link is kept"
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
    "$B2_SOURCE" --data-dir "$folder" service install
else
    # No `nodusretis` service yet: b2 installs it for its default folder.
    echo "b2-update: installing $B2_SOURCE"
    "$B2_SOURCE" service install
fi
# `b2 service install` must have put B2_SOURCE at B2_INSTALLED: else the services would
# restart with another b2.
if ! cmp -s "$B2_SOURCE" "$installed"; then
    echo "b2-update: $installed is not $B2_SOURCE after the install: nothing restarted" >&2
    exit 1
fi
for service in ${B2_RESTART:-}; do
    echo "b2-update: restarting $service"
    # --no-block: a service ordered after this one would wait for it.
    systemctl --user --no-block try-restart "$service" ||
        echo "b2-update: $service not restarted" >&2
done
