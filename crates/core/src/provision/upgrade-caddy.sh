# Build before touching the installed binary, configuration, or credentials.
test -x /usr/local/bin/caddy
systemctl is-active --quiet caddy
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends golang-go
work=$(mktemp -d /usr/local/bin/.homelab-upgrade.XXXXXX)
trap 'rm -rf "$work"' EXIT
chmod 0755 "$work"
cd "$work"
export GOTOOLCHAIN=auto GOMAXPROCS=2 GOFLAGS=-p=1
export GOPATH="$work/go" GOCACHE="$work/cache"
export GOPROXY=https://proxy.golang.org GOSUMDB=sum.golang.org
go run github.com/caddyserver/xcaddy/cmd/xcaddy@v0.4.7 build "v$HOMELAB_UPGRADE_VERSION" \
    --with github.com/caddy-dns/cloudflare@v0.2.4 --output "$work/caddy"
test "$("$work/caddy" version | cut -d ' ' -f 1)" = "v$HOMELAB_UPGRADE_VERSION"
"$work/caddy" list-modules | grep -qx 'dns.providers.cloudflare'
chmod 0755 "$work/caddy"
systemd-run --quiet --wait --collect --pipe \
    -p User=caddy -p Group=caddy -p EnvironmentFile=/etc/caddy/cloudflare.env \
    "$work/caddy" validate --config /etc/caddy/Caddyfile --adapter caddyfile
cp -p /usr/local/bin/caddy "$work/previous"
cp -p --remove-destination "$work/previous" /usr/local/bin/caddy.homelab-previous
restore() {
    cp -p "$work/previous" "$work/restore"
    mv -f "$work/restore" /usr/local/bin/caddy
    systemctl restart caddy || true
}
trap 'restore; exit 1' HUP INT TERM
if ! mv -f "$work/caddy" /usr/local/bin/caddy || ! systemctl restart caddy \
    || ! systemctl is-active --quiet caddy; then
    restore
    exit 1
fi
trap - HUP INT TERM
