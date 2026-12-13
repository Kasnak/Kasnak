#!/bin/sh
# Build the Linux .deb and AppImage in Docker (linux.Dockerfile; docs/desktop.md, Linux bundles).
# Usage, from anywhere in the repository: sh apps/desktop/scripts/build-linux.sh [output dir]
# KASNAK_LINUX_JOBS = parallel compile jobs in the container (default 6; Docker Desktop has 8 GB).
set -eu
cd "$(git rev-parse --show-toplevel)"
out=${1:-target-desktop-final/release/bundle/linux}
# Build context = tracked and new files only: no node_modules, target dirs or build output.
git ls-files -co --exclude-standard | tar -cf - --ignore-failed-read -T - |
  docker build --build-arg JOBS="${KASNAK_LINUX_JOBS:-6}" -f apps/desktop/scripts/linux.Dockerfile --output "type=local,dest=$out" -
ls -l "$out"
