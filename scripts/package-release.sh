#!/bin/sh
set -eu
repo_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$repo_dir"
target_dir="${CARGO_TARGET_DIR:-target}"
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
archive_name="pacmanager-v$version-linux-x86_64"
dist_dir="$target_dir/dist"
stage_dir="$dist_dir/$archive_name"
mkdir -p "$dist_dir"
# Recomeça a área de staging para nenhum arquivo antigo vazar para o tarball.
rm -rf "$stage_dir"
mkdir -p "$stage_dir"
install -m755 "$target_dir/release/pacmanager" "$stage_dir/pacmanager"
install -m755 install.sh "$stage_dir/install.sh"
cp README.md LICENSE CHANGELOG.md "$stage_dir/"
cp -R assets docs "$stage_dir/"
tar -czf "$dist_dir/$archive_name.tar.gz" -C "$dist_dir" "$archive_name"
(cd "$dist_dir" && sha256sum "$archive_name.tar.gz" > SHA256SUMS)
echo "$dist_dir/$archive_name.tar.gz"
