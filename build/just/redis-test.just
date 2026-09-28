# Server binaries for Redis integration tests.
# Redis and Toxiproxy are pinned in mise.toml; Valkey is not in the mise
# registry, so it is built from its pinned source release here.

# Checksum from https://github.com/valkey-io/valkey-hashes
valkey_version := "9.1.2"
valkey_sha256 := "19c23908e7d57e8d91ef85b41f5646307582f10f4f0fb999bbf89ed24ec9c983"
valkey_dir := cache_directory() / "apollo-platform-rs" / "valkey-" + valkey_version
valkey_server := valkey_dir / "bin" / "valkey-server"

# Build the pinned valkey-server into the user cache (first run only) and print its path
valkey-server:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -x "{{valkey_server}}" ]; then
        tarball="valkey-{{valkey_version}}.tar.gz"
        mkdir -p "$(dirname "{{valkey_dir}}")"
        # Build next to the cache entry so the final move is an atomic rename
        # and an interrupted build never leaves a half-installed binary.
        work=$(mktemp -d "$(dirname "{{valkey_dir}}")/.valkey-build.XXXXXX")
        trap 'rm -rf "$work"' EXIT

        echo "Building Valkey {{valkey_version}} into {{valkey_dir}}" >&2
        curl -fsSL --retry 3 -o "$work/$tarball" \
            "https://github.com/valkey-io/valkey/archive/refs/tags/{{valkey_version}}.tar.gz"
        if command -v sha256sum > /dev/null; then
            actual=$(sha256sum "$work/$tarball" | cut -d' ' -f1)
        else
            actual=$(shasum -a 256 "$work/$tarball" | cut -d' ' -f1)
        fi
        if [ "$actual" != "{{valkey_sha256}}" ]; then
            echo "error: SHA-256 mismatch for $tarball: expected {{valkey_sha256}}, got $actual" >&2
            exit 1
        fi

        tar -xzf "$work/$tarball" -C "$work"
        make -C "$work/valkey-{{valkey_version}}" -j"$(getconf _NPROCESSORS_ONLN)" \
            USE_REDIS_SYMLINKS=no PREFIX="$work/install" install >&2
        mv "$work/install" "{{valkey_dir}}"
    fi
    echo "{{valkey_server}}"

# Install the pinned Redis, Valkey and Toxiproxy test servers and print their versions
redis-test-servers: valkey-server
    mise install vfox:mise-plugins/vfox-redis aqua:Shopify/toxiproxy
    "$(mise which redis-server)" --version
    "{{valkey_server}}" --version
    "$(mise which toxiproxy-server)" --version
