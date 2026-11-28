file=/etc/sysctl.d/99-zz-homelab-forwarding.conf
v4=$(cat /proc/sys/net/ipv4/ip_forward)
v6=$(cat /proc/sys/net/ipv6/conf/all/forwarding)
existed=no
if [ -e "$file" ]; then
    cp -p "$file" "$file.homelab-previous"
    existed=yes
fi
work=$(mktemp /etc/sysctl.d/.homelab-forwarding.XXXXXX)
restore() {
    rm -f "$work"
    if [ "$existed" = yes ]; then cp -p "$file.homelab-previous" "$file"; else rm -f "$file"; fi
    sysctl -w "net.ipv4.ip_forward=$v4" "net.ipv6.conf.all.forwarding=$v6" >/dev/null
}
trap 'restore' HUP INT TERM
printf 'net.ipv4.ip_forward = 1\nnet.ipv6.conf.all.forwarding = 1\n' > "$work"
chmod 0644 "$work"
mv "$work" "$file"
if ! sysctl -p "$file"; then
    restore
    exit 1
fi
trap - HUP INT TERM
