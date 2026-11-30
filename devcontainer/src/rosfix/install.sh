#!/bin/sh
# Dev Container Feature: installs the rosfix release binary into /usr/local/bin.
# The archive is checked against the release's SHA256SUMS before anything is installed.
set -eu

VERSION="${VERSION:-latest}"
REPO="https://github.com/SohamWalam11/ros2-safety-lint/releases"

case "$(uname -m)" in
    x86_64 | amd64) target=x86_64-unknown-linux-gnu ;;
    aarch64 | arm64) target=aarch64-unknown-linux-gnu ;;
    *)
        echo "rosfix: no release binary for $(uname -m); use 'cargo install rosfix'" >&2
        exit 1
        ;;
esac

if ! command -v curl >/dev/null 2>&1 || ! command -v sha256sum >/dev/null 2>&1; then
    if command -v apt-get >/dev/null 2>&1; then
        apt-get update
        DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
            curl ca-certificates coreutils tar gzip
        rm -rf /var/lib/apt/lists/*
    else
        echo "rosfix: needs curl and sha256sum" >&2
        exit 1
    fi
fi

if [ "$VERSION" = "latest" ]; then
    url="$REPO/latest/download"
else
    case "$VERSION" in v*) ;; *) VERSION="v$VERSION" ;; esac
    url="$REPO/download/$VERSION"
fi

archive="rosfix-$target.tar.gz"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL -o "$tmp/$archive" "$url/$archive"
curl -fsSL -o "$tmp/SHA256SUMS" "$url/SHA256SUMS"
(cd "$tmp" && grep " $archive\$" SHA256SUMS | sha256sum -c -)
tar xzf "$tmp/$archive" -C "$tmp"
install -m 0755 "$tmp/rosfix-$target/bin/rosfix" /usr/local/bin/rosfix
rosfix --version
