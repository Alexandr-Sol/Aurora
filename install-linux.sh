#!/usr/bin/env bash
set -euo pipefail

fail() {
    printf 'Aurora installer: %s\n' "$*" >&2
    exit 1
}

repo=${AURORA_RELEASE_REPO:-mollie2999/Aurora}
[[ $repo =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]] || fail 'Expected AURORA_RELEASE_REPO in owner/repository form.'
release_page="https://github.com/$repo/releases/latest"

[[ $(uname -s) == Linux && $(uname -m) == x86_64 ]] || fail 'This installer requires x86-64 Linux.'
(( EUID != 0 )) || fail 'Run as a regular user. The package manager will request administrator access.'
[[ -r /etc/os-release ]] || fail "Could not identify your distribution. Download the AppImage from $release_page."

# shellcheck source=/dev/null
source /etc/os-release
case " ${ID:-} ${ID_LIKE:-} " in
    *" arch "*|*" cachyos "*|*" endeavouros "*)
        package_pattern='^aurora-bin-[A-Za-z0-9.+_-]+-x86_64\.pkg\.tar\.zst$'
        install_command=(pacman -U)
        ;;
    *" debian "*|*" ubuntu "*)
        package_pattern='^aurora_[A-Za-z0-9.+_-]+_amd64\.deb$'
        install_command=(apt install)
        ;;
    *" fedora "*)
        package_pattern='^aurora-[A-Za-z0-9.+_-]+\.x86_64\.rpm$'
        install_command=(dnf install)
        ;;
    *)
        fail "Download the x86-64 AppImage from $release_page, make it executable, and launch it."
        ;;
esac

for tool in curl jq sha256sum sudo "${install_command[0]}"; do
    command -v "$tool" >/dev/null || fail "Missing dependency: $tool."
done

curl_options=(--fail --silent --show-error --location --proto '=https' --proto-redir '=https')
release=$(curl "${curl_options[@]}" "https://api.github.com/repos/$repo/releases/latest") ||
    fail "Could not fetch a published release from $repo. See $release_page."
asset=$(jq -er --arg pattern "$package_pattern" '
    [.assets[] | select(.name | test($pattern))] |
    if length == 1 then .[0] else empty end
' <<< "$release") || fail "Expected one native package for your distribution in $release_page."

name=$(jq -r '.name' <<< "$asset")
url=$(jq -r '.browser_download_url' <<< "$asset")
digest=$(jq -r '.digest' <<< "$asset")
[[ $url == "https://github.com/$repo/releases/download/"*"/$name" ]] ||
    fail "Unexpected download URL for $name."
[[ $digest =~ ^sha256:[0-9a-f]{64}$ ]] || fail "The release provides no valid SHA-256 for $name."

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd -- "$work"
printf 'Downloading %s from %s\n' "$name" "$repo"
curl "${curl_options[@]}" --output "$name" "$url"
printf '%s  %s\n' "${digest#sha256:}" "$name" | sha256sum --check --status ||
    fail "SHA-256 mismatch for $name."

sudo "${install_command[@]}" "$PWD/$name"
