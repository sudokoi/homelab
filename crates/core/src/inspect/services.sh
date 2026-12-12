section monitor_service
systemctl show homelab-monitor.service -p LoadState -p ActiveState -p UnitFileState 2>/dev/null
section interfaces
ip -j -4 addr show up 2>/dev/null
section ipv4_forwarding
cat /proc/sys/net/ipv4/ip_forward 2>/dev/null
section ipv6_forwarding
cat /proc/sys/net/ipv6/conf/all/forwarding 2>/dev/null
section persistent_forwarding
systemd-analyze cat-config sysctl.d 2>/dev/null | awk '
    /^[[:space:]]*[#;]/ { next }
    {
        gsub(/[[:space:]]/, "")
        split($0, a, "=")
        gsub(/\//, ".", a[1])
        sub(/^-/, "", a[1])
        if (a[1] == "net.ipv4.ip_forward") v4=a[2]
        if (a[1] == "net.ipv6.conf.all.forwarding") v6=a[2]
    }
    END { if (v4 == "1" && v6 == "1") print "yes"; else print "no" }'
section tailscale_installed
if command -v tailscale >/dev/null 2>&1; then
    printf 'yes\n'
    section tailscale_service
    systemctl show tailscaled -p LoadState -p ActiveState -p UnitFileState 2>/dev/null
    section tailscale_version
    timeout 5 tailscale version 2>/dev/null | head -n 1
    section tailscale_status
    timeout 5 tailscale status --json 2>/dev/null
    section tailscale_prefs
    timeout 5 tailscale debug prefs 2>/dev/null
else
    printf 'no\n'
fi
section caddy_installed
if command -v caddy >/dev/null 2>&1; then
    printf 'yes\n'
    section caddy_service
    systemctl show caddy -p LoadState -p ActiveState -p UnitFileState 2>/dev/null
    section caddy_version
    timeout 5 caddy version 2>/dev/null
    section caddy_modules
    timeout 5 caddy list-modules 2>/dev/null
    section caddy_config
    if [ -r /etc/caddy/Caddyfile ]; then head -c 65537 /etc/caddy/Caddyfile; fi
    section caddy_credentials
    if [ -x /etc/caddy ]; then
        if [ -s /etc/caddy/cloudflare.env ]; then printf 'yes\n'; else printf 'no\n'; fi
    fi
    section caddy_unit_hash
    if [ -f /etc/systemd/system/caddy.service ]; then sha256sum /etc/systemd/system/caddy.service | cut -d ' ' -f 1; fi
    section caddy_dropins
    systemctl show caddy -p DropInPaths --value 2>/dev/null
    section caddy_incomplete
    if [ -r /etc/caddy/.homelab-initial-sha256 ]; then
        actual=$(sha256sum /etc/caddy/Caddyfile | cut -d ' ' -f 1)
        if [ "$actual" = "$(cat /etc/caddy/.homelab-initial-sha256)" ]; then printf 'yes\n'; fi
    fi
fi
section web_listeners
ss -H -lntu 2>/dev/null
section connect_installed
if command -v rpi-connect >/dev/null 2>&1; then
    printf 'yes\n'
    section connect_status
    timeout 5 rpi-connect status 2>/dev/null
else
    printf 'no\n'
fi
section linger
loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null
section cpu_after
sleep 1
head -n 1 /proc/stat 2>/dev/null
section end
exit 0
