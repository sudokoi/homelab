"""Package a native runner build and prove it runs outside the source tree."""
import os
import json
import re
import signal
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.parse
import urllib.request

root = Path(__file__).resolve().parent.parent
target = sys.argv[1]
version = tomllib.loads((root / "Cargo.toml").read_text())["workspace"]["package"]["version"]
binary = root / "target" / target / "release" / "homelab"
name = f"homelab-{version}-{target}"
output = root / "artifacts"
output.mkdir(exist_ok=True)


def check_dashboard(executable, directory, environment, hostname, *flags):
    server = subprocess.Popen([str(executable), "serve", "--no-open", *flags], cwd=directory, env=environment, stdout=subprocess.PIPE, text=True)
    try:
        server.stdout.readline()
        launch = urllib.parse.urlsplit(server.stdout.readline().strip())
        assert launch.scheme == "http" and launch.hostname == hostname and launch.port
        origin = f"http://{launch.netloc}"
        token = urllib.parse.parse_qs(launch.fragment)["token"][0]

        # Unlike browsers, runner resolvers may not map *.localhost to loopback.
        # Connect directly while preserving the browser's Host and Origin.
        client = urllib.request.build_opener(urllib.request.ProxyHandler({}))

        def fetch(path, data=None, **headers):
            request = urllib.request.Request(
                f"http://127.0.0.1:{launch.port}{path}", data=data,
                headers={"Host": launch.netloc, **headers},
            )
            return client.open(request, timeout=10)

        page = fetch("/").read().decode()
        assert 'nonce="' in page and "Homelab" in page
        script = re.search(r'src="(/assets/[^"]+\.js)"', page).group(1)
        assert fetch(script).read(1)
        stylesheet = re.search(r'href="(/assets/[^"]+\.css)"', page).group(1)
        assert fetch(stylesheet).read(1)
        response = fetch("/api/session", json.dumps({"token": token}).encode(),
                         **{"Content-Type": "application/json", "Origin": origin})
        cookie = response.headers["Set-Cookie"]
        assert "HttpOnly" in cookie
        assert json.load(fetch("/api/profiles", Cookie=cookie.split(";")[0])) == []
    finally:
        server.send_signal(signal.SIGINT)
        server.wait(timeout=10)


with tempfile.TemporaryDirectory() as temporary:
    directory = Path(temporary)
    package = directory / name
    package.mkdir()
    shutil.copy2(binary, package / "homelab")
    shutil.copy2(root / "LICENSE", package / "LICENSE")
    shutil.copy2(root / "examples/homelab.toml", package / "homelab.example.toml")
    environment = {**os.environ, "XDG_CONFIG_HOME": str(directory / "config"), "XDG_STATE_HOME": str(directory / "state")}
    actual = subprocess.check_output([str(package / "homelab"), "--version"], cwd=directory, env=environment, text=True).strip()
    assert actual == f"homelab {version}", actual
    subprocess.run([str(package / "homelab"), "--help"], cwd=directory, env=environment, check=True)
    subprocess.run([str(package / "homelab"), "--config", str(package / "homelab.example.toml"), "check"], cwd=directory, env=environment, check=True)
    check_dashboard(package / "homelab", directory, environment, "homelab.localhost")
    check_dashboard(package / "homelab", directory, environment, "127.0.0.1", "--use-ip")
    with tarfile.open(output / f"{name}.tar.gz", "w:gz") as archive:
        archive.add(package, arcname=name)
