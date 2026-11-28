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
