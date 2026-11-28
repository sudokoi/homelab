IFS= read -r token
case "$token" in
    ''|*[!a-zA-Z0-9_-]*) exit 1 ;;
esac
install -d -m 0755 /etc/caddy
file=$(mktemp /etc/caddy/.cloudflare.XXXXXX)
trap 'rm -f "$file"' EXIT
chmod 0600 "$file"
printf 'CF_API_TOKEN=%s\n' "$token" > "$file"
unset token
chown root:root "$file"
mv "$file" /etc/caddy/cloudflare.env
