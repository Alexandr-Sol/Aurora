#!/usr/bin/env bash
set -euo pipefail

# Prepend rustup proxies so Git launched from a GUI client finds cargo.
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
exec cargo "$@"
