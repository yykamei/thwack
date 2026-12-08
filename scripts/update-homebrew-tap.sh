#!/usr/bin/env bash

set -euo pipefail

dry_run=false
case "${1:-}" in
"") ;;
--dry-run) dry_run=true ;;
*)
	echo "Usage: VERSION=<x.y.z> [SHA_DIR=<dir>] $0 [--dry-run]" >&2
	exit 2
	;;
esac

if [[ -z "${VERSION:-}" ]]; then
	echo "VERSION is required" >&2
	exit 1
fi

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
	echo "VERSION must be a semantic version like 0.14.0: $VERSION" >&2
	exit 1
fi

sha_dir="${SHA_DIR:-.}"

assets=(
	"thwack-aarch64-apple-darwin.tar.gz"
	"thwack-x86_64-apple-darwin.tar.gz"
	"thwack-x86_64-unknown-linux-gnu.tar.gz"
)

shas=()
for asset in "${assets[@]}"; do
	sha_file="$sha_dir/$asset.sha256"
	if [[ ! -f "$sha_file" ]]; then
		echo "Missing checksum file: $sha_file" >&2
		exit 1
	fi
	sha="$(tr -d '[:space:]' <"$sha_file")"
	if [[ ! "$sha" =~ ^[0-9a-f]{64}$ ]]; then
		echo "Invalid SHA-256 in $sha_file: $sha" >&2
		exit 1
	fi
	shas+=("$sha")
done

tap_dir="$(mktemp -d)"
trap 'rm -rf "$tap_dir"' EXIT

git clone --depth 1 https://github.com/yykamei/homebrew-tap.git "$tap_dir"

formula="$tap_dir/Formula/thwack.rb"
if [[ ! -f "$formula" ]]; then
	echo "Formula not found: $formula" >&2
	exit 1
fi

VERSION="$VERSION" perl -0pi -e 's{/download/v[^/]+/}{/download/v$ENV{VERSION}/}g' "$formula"

for i in "${!assets[@]}"; do
	ASSET="${assets[$i]}" SHA="${shas[$i]}" perl -0pi -e \
		's{(\Q$ENV{ASSET}\E"\s*\n\s*sha256 ")[0-9a-f]{64}}{$1$ENV{SHA}}g' "$formula"
done

url_prefix="https://github.com/yykamei/thwack/releases/download"
url_count="$(grep -c -F "$url_prefix/" "$formula" || true)"
if [[ "$url_count" -ne "${#assets[@]}" ]]; then
	echo "Expected ${#assets[@]} release URLs, found $url_count" >&2
	exit 1
fi

for i in "${!assets[@]}"; do
	asset="${assets[$i]}"
	sha="${shas[$i]}"
	if ! grep -q -F "$url_prefix/v$VERSION/$asset" "$formula"; then
		echo "Missing release URL for $asset at v$VERSION" >&2
		exit 1
	fi
	if ! grep -A1 -F "$asset\"" "$formula" | grep -q "sha256 \"$sha\""; then
		echo "Failed to update the checksum for $asset" >&2
		exit 1
	fi
done

if git -C "$tap_dir" diff --quiet; then
	echo "The formula is already up to date for v$VERSION"
	exit 0
fi

if [[ "$dry_run" == true ]]; then
	git -C "$tap_dir" diff
	exit 0
fi

if [[ -z "${GH_TOKEN:-}" ]]; then
	echo "GH_TOKEN is required to push the update" >&2
	exit 1
fi

git -C "$tap_dir" config user.name "github-actions[bot]"
git -C "$tap_dir" config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git -C "$tap_dir" add Formula/thwack.rb
git -C "$tap_dir" commit -m "thwack $VERSION"
export GIT_CONFIG_GLOBAL="$tap_dir/.gitconfig"
gh auth setup-git
git -C "$tap_dir" push
