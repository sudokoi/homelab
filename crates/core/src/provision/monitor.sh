#!/bin/sh
# The controller supplies action, digest and service as shell variables.
# shellcheck disable=SC2154
set -eu
: "${action:?}" "${service:?}" "${digest?}"
case "$action" in install|upgrade|uninstall) ;; *) exit 1 ;; esac
name=homelab-monitor
unit=/etc/systemd/system/$name.service
bin=/usr/local/bin/$name
log=/etc/systemd/journald@$name.conf
marker='# Managed by Homelab Monitor'
umask 077

for path in "$unit" "$bin" "$log"; do
    test ! -L "$path"
done
test -z "$(systemctl show "$name" -p DropInPaths --value)"
if [ "$action" = install ]; then
    test ! -e "$unit" && test ! -e "$bin" && test ! -e "$log" || exit 1
    test "$(systemctl show "$name" -p LoadState --value)" = not-found
    listeners=$(ss -H -ltn 'sport = :9100')
    test -z "$listeners"
else
    test "$(head -n 1 "$unit")" = "$marker"
    test "$(head -n 1 "$log")" = "$marker"
    test "$(systemctl show "$name" -p FragmentPath --value)" = "$unit"
    test -f "$bin"
fi
if [ "$action" = uninstall ]; then
    systemctl disable --now "$name"
    rm "$unit" "$bin" "$log"
    systemctl daemon-reload
    exit 0
fi

stage=$(mktemp -d /usr/local/bin/.homelab-monitor.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
cat > "$stage/new"
printf '%s  %s\n' "$digest" "$stage/new" | sha256sum -c -
chmod 755 "$stage/new"

# A distinct name lets us verify D-Bus access while the old dynamic user is live.
# Keep the same StateDirectory so systemd migrates its private directory on restart.
account=homelab-metrics
if ! getent passwd "$account" >/dev/null; then
    if getent group "$account" >/dev/null; then exit 1; fi
    systemd-sysusers --inline 'u homelab-metrics - "Homelab Pi monitor" /nonexistent /usr/sbin/nologin'
fi
entry=$(getent passwd "$account")
uid=$(id -u "$account")
gid=$(id -g "$account")
test "$uid" -gt 0
test "$gid" -gt 0
test "$entry" = "$account:x:$uid:$gid:Homelab Pi monitor:/nonexistent:/usr/sbin/nologin"
test "$(id -G "$account")" = "$gid"
test "$(id -gn "$account")" = "$account"
runuser -u "$account" -- timeout 5 systemctl show --property=ActiveState --value caddy.service >/dev/null

if [ "$action" = upgrade ]; then
    cp -p "$bin" "$stage/old"
    cp -p "$unit" "$stage/unit"
    cp -p "$log" "$stage/log"
fi
rollback() {
    trap - EXIT
    systemctl disable --now "$name" || :
    if [ "$action" = upgrade ]; then
        mv "$stage/old" "$bin"
        cp -p "$stage/unit" "$unit"
        cp -p "$stage/log" "$log"
    else
        rm -f "$bin" "$unit" "$log"
    fi
    systemctl daemon-reload
    if [ "$action" = upgrade ]; then systemctl enable --now "$name"; fi
    rm -rf "$stage"
    exit 1
}
trap rollback EXIT
mv "$stage/new" "$bin"
printf '%s\n' "$service" > "$unit"
cat > "$log" <<'EOF'
# Managed by Homelab Monitor
[Journal]
SystemMaxUse=50M
RuntimeMaxUse=50M
MaxRetentionSec=30day
MaxFileSec=1day
EOF
chmod 644 "$unit" "$log"
systemctl daemon-reload
systemctl enable "$name"
systemctl restart "$name"
curl -fsS --noproxy '*' --retry 5 --retry-connrefused --retry-delay 1 --max-time 5 \
    http://127.0.0.1:9100/api/history/1 >/dev/null
systemctl is-active --quiet "$name"
trap 'rm -rf "$stage"' EXIT
