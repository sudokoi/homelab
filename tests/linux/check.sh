python3 /test/preflight.py
caddy version | grep '^v2.11.9'
caddy list-modules | grep -qx dns.providers.cloudflare
test "$(readlink /etc/systemd/system/caddy.service)" = /dev/null
test ! -f /test/active
token=0123456789012345678901234567890123456789
printf '%s\n' "$token" | sh -eu /test/provision/caddy-credential.sh
test "$(stat -c '%u:%g:%a' /etc/caddy/cloudflare.env)" = 0:0:600
# Validate with real Caddy, without listeners, certificate issuance, or real tokens.
payload() {
    file="$1"
    wc -l < "$file"
    cat "$file" /test/provision/caddy.service
}
payload /test/Caddyfile | sh -eu /test/provision/activate-caddy.sh
cmp /test/Caddyfile /etc/caddy/Caddyfile
cmp /test/provision/caddy.service /etc/systemd/system/caddy.service
test -f /test/active
test -f /test/enabled
test ! -e /etc/caddy/.homelab-initial-sha256
test "$(readlink /etc/caddy/caddy.service.homelab-previous)" = /dev/null
cp /etc/caddy/Caddyfile /test/original
sed 's/127.0.0.1:8096/127.0.0.1:8097/' /test/Caddyfile > /test/changed
touch /test/fail-restart
if payload /test/changed | sh -eu /test/provision/activate-caddy.sh; then
    echo 'Expected failed activation' >&2
    exit 1
fi
cmp /test/original /etc/caddy/Caddyfile
cmp /test/provision/caddy.service /etc/systemd/system/caddy.service
test ! -L /etc/caddy/caddy.service.homelab-previous
cmp /test/provision/caddy.service /etc/caddy/caddy.service.homelab-previous
test -f /test/active
test -f /test/enabled
test "$(stat -c '%u:%g:%a' /etc/caddy/cloudflare.env)" = 0:0:600
rm /test/fail-restart
printf ':443 {\n    definitely_invalid_directive\n}\n' > /test/invalid
if payload /test/invalid | sh -eu /test/provision/activate-caddy.sh; then
    echo 'Expected invalid configuration rejection' >&2
    exit 1
fi
cmp /test/original /etc/caddy/Caddyfile
echo 'Pinned installation, credential permissions, validation, and recovery checks passed.'

# Exercise the production upgrade transaction without another network build.
# The candidate is a real Caddy executable. Only the package/build commands are fixtures.
mkdir -p /test/upgrade-bin
cp /usr/local/bin/caddy /test/upgrade-candidate
printf '#!/bin/sh\nexit 0\n' > /test/upgrade-bin/apt-get
cat > /test/upgrade-bin/go <<'EOF'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
    if [ "$1" = --output ]; then cp /test/upgrade-candidate "$2"; exit 0; fi
    shift
done
exit 1
EOF
chmod +x /test/upgrade-bin/*
sha256sum /usr/local/bin/caddy /etc/caddy/Caddyfile /etc/caddy/cloudflare.env > /test/before-upgrade
PATH="/test/upgrade-bin:$PATH" HOMELAB_UPGRADE_VERSION=2.11.9 sh -eu /test/provision/upgrade-caddy.sh
cmp /usr/local/bin/caddy /usr/local/bin/caddy.homelab-previous
sha256sum -c /test/before-upgrade
touch /test/fail-restart
if PATH="/test/upgrade-bin:$PATH" HOMELAB_UPGRADE_VERSION=2.11.9 sh -eu /test/provision/upgrade-caddy.sh; then
    echo 'Expected upgrade restart failure' >&2
    exit 1
fi
sha256sum -c /test/before-upgrade
rm /test/fail-restart
if PATH="/test/upgrade-bin:$PATH" HOMELAB_UPGRADE_VERSION=2.11.10 sh -eu /test/provision/upgrade-caddy.sh; then
    echo 'Expected candidate version rejection' >&2
    exit 1
fi
sha256sum -c /test/before-upgrade
test -z "$(find /usr/local/bin -maxdepth 1 -name '.homelab-upgrade.*' -print)"
echo 'Upgrade activation, previous-binary retention, rollback, and version rejection passed.'

# Verify isolated signed APT metadata and exact-package selection with a real package.
# systemctl is still the fixture, so no Tailscale daemon or device identity is created.
sh -eu /test/provision/install-tailscale.sh
version=$(tailscale version | head -n 1)
HOMELAB_UPGRADE_VERSION="$version" sh -eu /test/provision/upgrade-tailscale.sh
test "$(tailscale version | head -n 1)" = "$version"
test ! -f /var/lib/tailscale/tailscaled.state
echo 'Exact Tailscale package selection through isolated signed APT metadata passed.'
