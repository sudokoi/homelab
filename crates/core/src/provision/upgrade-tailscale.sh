# HOMELAB_UPGRADE_VERSION is an exact, controller-validated stable version.
dpkg-query -W -f='${Status}' tailscale | grep -qx 'install ok installed'
systemctl is-active --quiet tailscaled
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
chmod 0755 "$work"
mkdir -p "$work/lists/partial"
curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' --tlsv1.2 --max-time 120 \
    https://pkgs.tailscale.com/stable/debian/trixie.noarmor.gpg -o "$work/key.gpg"
chmod 0644 "$work/key.gpg"
printf 'deb [signed-by=%s/key.gpg] https://pkgs.tailscale.com/stable/debian trixie main\n' "$work" > "$work/tailscale.list"
# Isolated metadata ensures this exact package comes from the signed official source.
export DEBIAN_FRONTEND=noninteractive
apt-get -o "Dir::Etc::sourcelist=$work/tailscale.list" -o Dir::Etc::sourceparts=- \
    -o "Dir::State::lists=$work/lists" update
apt-get -o "Dir::Etc::sourcelist=$work/tailscale.list" -o Dir::Etc::sourceparts=- \
    -o "Dir::State::lists=$work/lists" install -y --no-remove --only-upgrade --no-install-recommends "tailscale=$HOMELAB_UPGRADE_VERSION"
systemctl restart tailscaled
test "$(tailscale version | head -n 1)" = "$HOMELAB_UPGRADE_VERSION"
systemctl is-active --quiet tailscaled
