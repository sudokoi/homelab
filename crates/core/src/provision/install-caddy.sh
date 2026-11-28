# Keep the default packaged site from ever starting on public interfaces.
if ! command -v caddy >/dev/null 2>&1; then
    systemctl mask caddy
    export DEBIAN_FRONTEND=noninteractive
    apt-get update
    apt-get install -y --no-install-recommends ca-certificates curl gnupg debian-keyring debian-archive-keyring
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 \
        https://dl.cloudsmith.io/public/caddy/stable/gpg.key -o "$work/key"
    gpg --batch --dearmor --output "$work/keyring" "$work/key"
    curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 \
        https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt -o "$work/list"
    install -m 0644 "$work/keyring" /usr/share/keyrings/caddy-stable-archive-keyring.gpg
    install -m 0644 "$work/list" /etc/apt/sources.list.d/caddy-stable.list
    apt-get update
    apt-get install -y --no-install-recommends caddy
    sha256sum /etc/caddy/Caddyfile | cut -d ' ' -f 1 > /etc/caddy/.homelab-initial-sha256
    chmod 0644 /etc/caddy/.homelab-initial-sha256
    rm -rf "$work"
    trap - EXIT
fi
if caddy list-modules | grep -qx 'dns.providers.cloudflare'; then
    # Copy an adopted custom build outside package ownership. Do not upgrade it.
    if [ "$(command -v caddy)" != /usr/local/bin/caddy ]; then
        install -m 0755 "$(command -v caddy)" /usr/local/bin/caddy
    fi
    exit 0
fi
export DEBIAN_FRONTEND=noninteractive
apt-get install -y --no-install-recommends golang-go
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export GOTOOLCHAIN=auto GOMAXPROCS=2 GOFLAGS=-p=1
export GOPROXY=https://proxy.golang.org GOSUMDB=sum.golang.org
go run github.com/caddyserver/xcaddy/cmd/xcaddy@v0.4.7 build v2.11.9 \
    --with github.com/caddy-dns/cloudflare@v0.2.4 --output "$work/caddy"
"$work/caddy" list-modules | grep -qx 'dns.providers.cloudflare'
install -m 0755 "$work/caddy" /usr/local/bin/caddy
