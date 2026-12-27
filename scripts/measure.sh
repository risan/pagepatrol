#!/bin/sh
# Shows the memory of the release binary: at rest, after many events, during and after large reports.
# Uses a new, temporary data folder with made-up data; nothing leaves this machine.
#
#   scripts/measure.sh [events in the database, default 200000]
set -eu

cd "$(dirname "$0")/.."

exec node scripts/measure.mjs "${1:-200000}"
