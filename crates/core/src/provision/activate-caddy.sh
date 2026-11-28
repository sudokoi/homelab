# Caddyfile and unit candidates are supplied through stdin, not credentials.
work=$(mktemp -d /etc/caddy/.homelab.XXXXXX)
trap 'rm -rf "$work"' EXIT
chmod 0755 "$work"
IFS= read -r lines
: > "$work/Caddyfile"
while [ "$lines" -gt 0 ]; do
    IFS= read -r line
    printf '%s\n' "$line" >> "$work/Caddyfile"
    lines=$((lines - 1))
done
cat > "$work/caddy.service"
chmod 0644 "$work/Caddyfile" "$work/caddy.service"
systemd-run --quiet --wait --collect --pipe \
    -p User=caddy -p Group=caddy -p EnvironmentFile=/etc/caddy/cloudflare.env \
    /usr/local/bin/caddy validate --config "$work/Caddyfile" --adapter caddyfile
was_active=no
was_enabled=no
systemctl is-active --quiet caddy && was_active=yes
systemctl is-enabled --quiet caddy && was_enabled=yes
unit=/etc/systemd/system/caddy.service
had_unit=no
if [ -e "$unit" ] || [ -L "$unit" ]; then
    cp -P "$unit" "$work/previous-unit"
    had_unit=yes
fi
cp -p /etc/caddy/Caddyfile /etc/caddy/Caddyfile.homelab-previous
if [ "$had_unit" = yes ]; then
    # A previous backup can be a mask symlink. Replace it instead of following it.
    cp -P --remove-destination "$unit" /etc/caddy/caddy.service.homelab-previous
fi
restore() {
    systemctl stop caddy || true
    cp -p /etc/caddy/Caddyfile.homelab-previous /etc/caddy/Caddyfile
    rm -f "$unit"
    if [ "$had_unit" = yes ]; then cp -P "$work/previous-unit" "$unit"; fi
    systemctl daemon-reload
    if [ "$was_enabled" = yes ]; then systemctl enable caddy; else systemctl disable caddy || true; fi
    if [ "$was_active" = yes ]; then systemctl start caddy || true; fi
}
trap 'restore; exit 1' HUP INT TERM
# Atomic rename replaces a mask symlink instead of following it.
if ! install -m 0644 "$work/Caddyfile" /etc/caddy/Caddyfile \
    || ! install -m 0644 "$work/caddy.service" /etc/systemd/system/.homelab-caddy.service \
    || ! mv -f /etc/systemd/system/.homelab-caddy.service "$unit" \
    || ! systemctl daemon-reload || ! systemctl enable caddy || ! systemctl restart caddy; then
    restore
    exit 1
fi
rm -f /etc/caddy/.homelab-initial-sha256
trap - HUP INT TERM
