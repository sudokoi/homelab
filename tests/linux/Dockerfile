FROM debian:13
RUN apt-get update && apt-get install -y --no-install-recommends python3 util-linux
COPY tests/linux/systemctl /usr/local/bin/systemctl
COPY tests/linux/systemd-run /usr/local/bin/systemd-run
RUN chmod +x /usr/local/bin/systemctl /usr/local/bin/systemd-run && mkdir -p /test
COPY crates/core/src/provision/install-caddy.sh /test/install-caddy.sh
RUN sh -eu /test/install-caddy.sh
COPY crates/core/src/provision /test/provision
COPY crates/core/tests/fixtures/Caddyfile /test/Caddyfile
COPY tests/linux/check.sh /test/check.sh
COPY crates/core/src/inspect/preflight.sh /test/preflight.sh
COPY tests/linux/preflight.py /test/preflight.py
CMD ["sh", "-eu", "/test/check.sh"]
