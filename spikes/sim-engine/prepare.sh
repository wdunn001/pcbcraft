#!/usr/bin/env bash
# Fetch the pinned engine source and apply the stepping patch.
set -euo pipefail
cd "$(dirname "$0")"
version=0.12.1
sha256=7c1d1faf1145c2d5eae8469c778c02cdd598670921047f42966c9d8bfd24ca78
rm -rf third_party && mkdir -p third_party
curl -sSfL -A sim-engine-trial -o third_party/dune-core.crate \
  "https://static.crates.io/crates/dune-core/dune-core-$version.crate"
echo "$sha256  third_party/dune-core.crate" | sha256sum -c -
tar xzf third_party/dune-core.crate -C third_party
mv "third_party/dune-core-$version" third_party/dune-core
rm third_party/dune-core.crate
patch -d third_party/dune-core -p1 < patches/dune-core-stepping.patch
