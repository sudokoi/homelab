LC_ALL=C
export LC_ALL
printf 'HOMELAB_PROBE_V1\n'
section() { printf '\n@@%s\n' "$1"; }
section cpu_before
head -n 1 /proc/stat 2>/dev/null
section hostname
hostname
section architecture
uname -m
section model
if [ -r /proc/device-tree/model ]; then tr -d '\000' </proc/device-tree/model; fi
section os_release
if [ -r /etc/os-release ]; then cat /etc/os-release; fi
section pi_os
if [ -r /etc/rpi-issue ]; then cat /etc/rpi-issue; fi
section uptime
if [ -r /proc/uptime ]; then cat /proc/uptime; fi
section load
if [ -r /proc/loadavg ]; then cat /proc/loadavg; fi
section memory
if [ -r /proc/meminfo ]; then cat /proc/meminfo; fi
section temperature
if [ -r /sys/class/thermal/thermal_zone0/temp ]; then cat /sys/class/thermal/thermal_zone0/temp; fi
section disk
df -Pk / 2>/dev/null
section throttled
if command -v vcgencmd >/dev/null 2>&1; then vcgencmd get_throttled 2>/dev/null; fi
