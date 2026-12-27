#!/bin/sh
# Builds the dashboard and the tracker into web/dist, which build.rs embeds in the binary.
set -eu

cd "$(dirname "$0")/../web"

# npm writes this file last, so it is older than the lockfile when a package changed.
if [ ! -e node_modules/.package-lock.json ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
  npm ci --no-audit --no-fund
fi

rm -rf dist
npm run build
