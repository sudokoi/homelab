#!/bin/sh
# Source: https://github.com/sudokoi/homelab/blob/main/scripts/install-homelab.sh
# Install a published executable. Configuration and Pi settings are not changed.
set -eu

fail() {
    printf 'homelab installer: %s\n' "$*" >&2
    exit 1
}

cleanup() {
    [ -z "$work" ] || rm -rf "$work"
    [ -z "$stage" ] || rm -f "$stage"
}

download() {
    curl -q --fail --silent --show-error --location \
        --proto '=https' --proto-redir '=https' --tlsv1.2 \
        --connect-timeout 15 --max-time 300 --retry 2 \
        --output "$2" "$1"
}

main() {
    work=
    stage=
    trap cleanup 0
    trap 'exit 130' INT
    trap 'exit 143' TERM
    trap 'exit 129' HUP

    version=${HOMELAB_VERSION:-}
    channel=${HOMELAB_CHANNEL:-stable}
    case "$channel" in
        stable|preview) ;;
        *) fail "HOMELAB_CHANNEL must be stable or preview." ;;
    esac
    if [ -n "$version" ]; then
        validate_version
    fi
    install_dir=${HOMELAB_INSTALL_DIR:-"$HOME/.local/bin"}
    case "$install_dir" in
        /*) ;;
        *) fail "HOMELAB_INSTALL_DIR must be an absolute path." ;;
    esac
    for command in curl tar uname mktemp awk mkdir cp chmod mv rm; do
        command -v "$command" >/dev/null 2>&1 || fail "Required command is missing: $command"
    done
    if command -v sha256sum >/dev/null 2>&1; then
        checksum=sha256sum
    elif command -v shasum >/dev/null 2>&1; then
        checksum=shasum
    else
        fail "Install sha256sum or shasum before continuing."
    fi

    case "$(uname -m)" in
        arm64|aarch64) arch=aarch64 ;;
        x86_64|amd64) arch=x86_64 ;;
        *) fail "Supported architectures are ARM64 and x86-64." ;;
    esac
    case "$(uname -s)" in
        Darwin)
            os_version=$(sw_vers -productVersion) || fail "Cannot read the macOS version."
            major=${os_version%%.*}
            case "$major" in
                ''|*[!0-9]*) fail "Cannot read the macOS version." ;;
            esac
            [ "$major" -ge 15 ] || fail "macOS 15 or later is required."
            target=$arch-apple-darwin
            ;;
        Linux)
            libc=$(getconf GNU_LIBC_VERSION 2>/dev/null) || fail "Linux with glibc 2.39 or later is required."
            case "$libc" in
                'glibc '*) libc=${libc#glibc } ;;
                *) fail "Linux with glibc 2.39 or later is required." ;;
            esac
            major=${libc%%.*}
            minor=${libc#*.}
            minor=${minor%%.*}
            case "$major:$minor" in
                *[!0-9:]*|:*|*:) fail "Cannot read the glibc version." ;;
            esac
            if [ "$major" -lt 2 ] || { [ "$major" -eq 2 ] && [ "$minor" -lt 39 ]; }; then
                fail "glibc 2.39 or later is required."
            fi
            target=$arch-unknown-linux-gnu
            ;;
        *) fail "Supported operating systems are macOS and Linux." ;;
    esac

    work=$(mktemp -d "${TMPDIR:-/tmp}/homelab-install.XXXXXXXX")
    if [ -z "$version" ]; then
        download "https://raw.githubusercontent.com/sudokoi/homelab/release-channels/$channel.txt" "$work/channel" \
            || fail "Cannot read the $channel release channel. Retry or set HOMELAB_VERSION explicitly."
        version=$(cat "$work/channel")
        [ "$version" != unavailable ] \
            || fail "No compatible $channel release is published. Use HOMELAB_CHANNEL=preview or set HOMELAB_VERSION."
        validate_version
        if [ "$channel" = stable ]; then
            case "$version" in
                *-*) fail "The stable channel contains a prerelease version." ;;
            esac
        fi
    fi
    name=homelab-$version-$target
    archive=$name.tar.gz
    base=https://github.com/sudokoi/homelab/releases/download/v$version
    printf 'Downloading Homelab %s for %s...\n' "$version" "$target"
    download "$base/$archive" "$work/$archive"
    download "$base/SHA256SUMS" "$work/SHA256SUMS"
    expected=$(awk -v name="$archive" '$2 == name { print $1 }' "$work/SHA256SUMS")
    case "$expected" in
        ''|*[!0-9a-f]*) fail "The release has no valid, unique checksum for $archive." ;;
    esac
    [ "${#expected}" -eq 64 ] || fail "The release checksum has an invalid length."
    if [ "$checksum" = sha256sum ]; then
        actual=$(sha256sum "$work/$archive" | awk '{ print $1 }')
    else
        actual=$(shasum -a 256 "$work/$archive" | awk '{ print $1 }')
    fi
    [ "$actual" = "$expected" ] || fail "Checksum mismatch. The executable was not installed."

    tar -xzf "$work/$archive" -C "$work" "$name/homelab"
    binary=$work/$name/homelab
    [ -f "$binary" ] && [ ! -L "$binary" ] || fail "The archive does not contain a regular executable."
    [ ! -d "$install_dir/homelab" ] || fail "The destination is a directory: $install_dir/homelab"
    mkdir -p "$install_dir"
    stage=$(mktemp "$install_dir/.homelab.XXXXXXXX")
    cp "$binary" "$stage"
    chmod 755 "$stage"
    installed_version=$("$stage" --version) || fail "The downloaded executable cannot run on this computer."
    [ "$installed_version" = "homelab $version" ] || fail "The executable version does not match the requested release."
    mv -f "$stage" "$install_dir/homelab"
    stage=
    printf 'Installed Homelab %s at %s/homelab\n' "$version" "$install_dir"
    case ":${PATH:-}:" in
        *":$install_dir:"*) printf 'Start the dashboard with: homelab serve\n' ;;
        *) printf 'Add %s to PATH, or run its homelab executable with the serve command.\n' "$install_dir" ;;
    esac
}

validate_version() {
    version=${version#v}
    case "$version" in
        ''|*[!0-9A-Za-z.+-]*) fail "Invalid release version. Set HOMELAB_VERSION to a published version." ;;
    esac
    case "$version" in
        [0-9]*.[0-9]*.[0-9]*) ;;
        *) fail "The release version must use major.minor.patch format." ;;
    esac
}

# Keep execution after the full function definition for curl-to-shell use.
main "$@"
