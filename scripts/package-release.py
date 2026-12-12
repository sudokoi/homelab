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
    server = subprocess.Popen([str(package / "homelab"), "serve", "--no-open"], cwd=directory, env=environment, stdout=subprocess.PIPE, text=True)
    try:
        server.stdout.readline()
        launch = urllib.parse.urlsplit(server.stdout.readline().strip())
        assert launch.hostname == "127.0.0.1"
        origin = f"{launch.scheme}://{launch.netloc}"
        token = urllib.parse.parse_qs(launch.fragment)["token"][0]
        page = urllib.request.urlopen(origin, timeout=10).read().decode()
        assert 'nonce="' in page and "Homelab" in page
        script = re.search(r'src="(/assets/[^"]+\.js)"', page).group(1)
        assert urllib.request.urlopen(origin + script, timeout=10).read(1)
        management = urllib.request.urlopen(origin + "/manage/index.html", timeout=10).read().decode()
        wasm = re.search(r"'(/manage/[^']+\.wasm)'", management).group(1)
        assert urllib.request.urlopen(origin + wasm, timeout=10).read(4) == b"\0asm"
        request = urllib.request.Request(origin + "/api/session", data=json.dumps({"token": token}).encode(), headers={"Content-Type": "application/json", "Origin": origin})
        response = urllib.request.urlopen(request, timeout=10)
        cookie = response.headers["Set-Cookie"]
        assert "HttpOnly" in cookie
        request = urllib.request.Request(origin + "/api/profiles", headers={"Cookie": cookie.split(";")[0]})
        assert json.load(urllib.request.urlopen(request, timeout=10)) == []
    finally:
        server.send_signal(signal.SIGINT)
        server.wait(timeout=10)
    with tarfile.open(output / f"{name}.tar.gz", "w:gz") as archive:
        archive.add(package, arcname=name)
