FROM homelab-provisioning

# Prevent package hooks from starting services during image construction.
RUN printf '#!/bin/sh\nexit 101\n' > /usr/sbin/policy-rc.d && \
    chmod +x /usr/sbin/policy-rc.d && \
    apt-get update && \
    apt-get install -y --no-install-recommends systemd systemd-sysv dbus iproute2 curl && \
    rm -f /usr/local/bin/systemctl /usr/local/bin/systemd-run /usr/sbin/policy-rc.d

COPY tests/systemd/check.py /test/check-systemd.py
ENV container=docker
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
