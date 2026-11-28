if command -v tailscale >/dev/null 2>&1; then exit 0; fi
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends ca-certificates curl
install -d -m 0755 /usr/share/keyrings
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 \
    https://pkgs.tailscale.com/stable/debian/trixie.noarmor.gpg -o "$work/key"
curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 \
    https://pkgs.tailscale.com/stable/debian/trixie.tailscale-keyring.list -o "$work/list"
for file in /usr/share/keyrings/tailscale-archive-keyring.gpg /etc/apt/sources.list.d/tailscale.list; do
    if [ -e "$file" ]; then cp -p "$file" "$file.homelab-previous"; fi
done
install -m 0644 "$work/key" /usr/share/keyrings/tailscale-archive-keyring.gpg
install -m 0644 "$work/list" /etc/apt/sources.list.d/tailscale.list
apt-get update
apt-get install -y --no-install-recommends tailscale
