"""Package a native runner build and prove it runs outside the source tree."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib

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
    with tarfile.open(output / f"{name}.tar.gz", "w:gz") as archive:
        archive.add(package, arcname=name)
