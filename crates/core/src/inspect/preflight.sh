# Read-only upgrade inputs. Do not invoke sudo or open package lock files.
section upgrade_apt
df -Pk /var/lib/apt/lists 2>/dev/null
section upgrade_archives
df -Pk /var/cache/apt/archives 2>/dev/null
section upgrade_temporary
df -Pk /tmp 2>/dev/null
section upgrade_build
df -Pk /usr/local/bin 2>/dev/null
section upgrade_locks
if locks=$(lslocks --json --output MAJ:MIN,INODE 2>/dev/null); then
    # util-linux can exit successfully without output when /proc/locks is empty.
    if [ -n "$locks" ]; then printf '%s\n' "$locks"; else printf '{"locks":[]}\n'; fi
else
    printf 'unavailable\n'
fi
section upgrade_lock_files
for path in /var/lib/dpkg/lock /var/lib/dpkg/lock-frontend /var/lib/apt/lists/lock /var/cache/apt/archives/lock; do
    if [ -x "${path%/*}" ] && [ ! -e "$path" ]; then
        printf 'absent\n'
    else
        stat -c '%Hd:%Ld %i' "$path" 2>/dev/null || printf 'unknown\n'
    fi
done
section upgrade_tools
for tool in apt-get dpkg-query curl tar systemctl systemd-run go; do
    if command -v "$tool" >/dev/null 2>&1; then printf '%s\n' "$tool"; fi
done
section upgrade_ssh
printf '%s\n' "${SSH_CONNECTION:-}"
