#!/bin/sh
# Prints the path of the pinned Verus. Downloads it into .verus/ first if it is not there, and
# checks its SHA-256.
set -eu

version=0.2026.12.20.7c69201
case "$(uname -s)-$(uname -m)" in
Linux-x86_64)
    platform=x86-linux
    sum=eadaef1792343e7bb8c220d63411d228d898085f5a66bca79e15754cf443b365
    ;;
Linux-aarch64)
    platform=arm64-linux
    sum=56a7e8e065e86b8fb0532f5543c7290061f8c86b0788d15df8b6a8b1f22bb8aa
    ;;
Darwin-arm64)
    platform=arm64-macos
    sum=2b4d17369c8e8e19d20455cda8ac057685c0f0735483ea964f99f4c7ba56627c
    ;;
Darwin-x86_64)
    platform=x86-macos
    sum=0b9bceedafd35b5965216d9f4fa5e488e4e2fa2c9048e2c5293add2d9e68843a
    ;;
*)
    echo "No pinned Verus for $(uname -s) on $(uname -m)." >&2
    echo "See https://github.com/verus-lang/verus/releases/tag/release/$version" >&2
    exit 1
    ;;
esac

if ! command -v rustup >/dev/null; then
    echo "Verus needs Rust, see https://rustup.rs" >&2
    exit 1
fi
root=$(cd "$(dirname "$0")/.." && pwd)
home=$root/.verus/$version
verus=$home/verus-$platform/verus
if [ ! -x "$verus" ]; then
    for tool in curl unzip; do
        if ! command -v $tool >/dev/null; then
            echo "To download Verus this needs $tool." >&2
            exit 1
        fi
    done
    # What breaks off half-way must not look complete. So everything goes into another folder first.
    new=$home.new
    rm -rf "$new"
    mkdir -p "$new"
    zip=$new/verus.zip
    echo "Downloading Verus $version for $platform (about 40 MB)" >&2
    curl --fail --location --silent --show-error --output "$zip" \
        "https://github.com/verus-lang/verus/releases/download/release/$version/verus-$version-$platform.zip"
    if command -v sha256sum >/dev/null; then
        found=$(sha256sum "$zip" | cut -d ' ' -f 1)
    else
        found=$(shasum -a 256 "$zip" | cut -d ' ' -f 1)
    fi
    if [ "$found" != "$sum" ]; then
        echo "The download has SHA-256 $found instead of $sum." >&2
        exit 1
    fi
    unzip -q "$zip" -d "$new"
    rm "$zip"
    rm -rf "$home"
    mv "$new" "$home"
fi
if ! "${verus%/*}/z3" --version >/dev/null; then
    echo "The solver of Verus does not start. On Linux it needs glibc 2.38 or newer." >&2
    exit 1
fi
# Verus calls the Rust that it was built with.
if ! rustup run 1.100.1 rustc --version >/dev/null 2>&1; then
    # The number stands in rust-toolchain.toml. Older versions of rustup install this Rust as soon as it
    # is called, and newer ones may have to be asked.
    (cd "$root" && { rustc --version || rustup toolchain install --no-self-update; }) >&2
fi
echo "$verus"
