#!/usr/bin/env bash
set -euo pipefail

fail() {
    printf 'SteamOxide installer: %s\n' "$*" >&2
    exit 1
}

repo=${STEAMOXIDE_RELEASE_REPO:-oxidized-labs/SteamOxide}
[[ $repo =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || fail 'Expected STEAMOXIDE_RELEASE_REPO in owner/repository form.'
release=${STEAMOXIDE_VERSION:-}
endpoint=latest
if [[ -n $release ]]; then
    [[ $release =~ ^v?[0-9][A-Za-z0-9.+-]*$ ]] || fail 'Invalid STEAMOXIDE_VERSION.'
    endpoint="tags/v${release#v}"
fi

[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || fail 'This installer requires x86-64 Linux.'
(( EUID != 0 )) || fail 'Run as a regular user. The package manager will request administrator access.'
for tool in curl jq sha256sum; do
    command -v "$tool" >/dev/null || fail "Missing dependency: $tool."
done

install_command=()
if [[ ${STEAMOXIDE_FORMAT:-} == appimage || -e /run/ostree-booted ]]; then
    package_pattern='^SteamOxide-[A-Za-z0-9.+_-]+-x86_64\.AppImage$'
elif [[ -n ${STEAMOXIDE_FORMAT:-} ]]; then
    fail 'STEAMOXIDE_FORMAT must be appimage or empty.'
elif command -v pacman >/dev/null; then
    package_pattern='^steamoxide-bin-[A-Za-z0-9.+_-]+-x86_64\.pkg\.tar\.zst$'
    install_command=(pacman -U)
elif command -v apt-get >/dev/null; then
    package_pattern='^steamoxide_[A-Za-z0-9.+_-]+_amd64\.deb$'
    install_command=(apt-get install)
elif command -v dnf >/dev/null; then
    package_pattern='^steamoxide-[A-Za-z0-9.+_-]+\.x86_64\.rpm$'
    install_command=(dnf install)
else
    package_pattern='^SteamOxide-[A-Za-z0-9.+_-]+-x86_64\.AppImage$'
fi

curl_options=(--fail --silent --show-error --location --proto '=https' --proto-redir '=https')
metadata=$(curl "${curl_options[@]}" "https://api.github.com/repos/$repo/releases/$endpoint") ||
    fail "Could not fetch a published release from $repo. See https://github.com/$repo/releases."
tag=$(jq -er '.tag_name | select(test("^v[0-9][A-Za-z0-9.+-]*$"))' <<< "$metadata") ||
    fail 'Unexpected release tag.'
asset=$(jq -er --arg pattern "$package_pattern" '
    [.assets[] | select(.name | test($pattern))] |
    if length == 1 then .[0] else empty end
' <<< "$metadata") || fail "Expected one matching package in $repo $tag."
name=$(jq -r '.name' <<< "$asset")

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd -- "$work"
base="https://github.com/$repo/releases/download/$tag"
if jq -e 'any(.assets[]; .name == "SHA256SUMS-linux.txt")' <<< "$metadata" >/dev/null; then
    sums=$(curl "${curl_options[@]}" "$base/SHA256SUMS-linux.txt")
    digest=$(awk -v name="$name" '$2 == name {print $1}' <<< "$sums")
else
    # shortcut: older releases have no Linux manifest, drop this when they are unsupported
    digest=$(jq -r '.digest // "" | select(startswith("sha256:")) | ltrimstr("sha256:")' <<< "$asset")
fi
[[ $digest =~ ^[0-9a-f]{64}$ ]] || fail "The release provides no unique valid SHA-256 for $name."

printf 'Downloading %s from %s (%s)\n' "$name" "$repo" "$tag"
curl "${curl_options[@]}" --output "$name" "$base/$name"
printf '%s  %s\n' "$digest" "$name" | sha256sum --check --status ||
    fail "SHA-256 mismatch for $name."

if (( ${#install_command[@]} )); then
    command -v sudo >/dev/null || fail 'Missing dependency: sudo.'
    input=/dev/stdin
    if ( : </dev/tty ) 2>/dev/null; then
        input=/dev/tty
    fi
    sudo "${install_command[@]}" "$PWD/$name" <"$input"
else
    bin="$HOME/.local/bin"
    mkdir -p -- "$bin"
    stage=$(mktemp "$bin/.steamoxide-appimage.XXXXXX")
    trap 'rm -rf -- "$work"; rm -f -- "$stage"' EXIT
    install -m755 -- "$name" "$stage"
    mv -fT -- "$stage" "$bin/steamoxide-appimage"
    printf 'Installed %s\n' "$bin/steamoxide-appimage"
fi
