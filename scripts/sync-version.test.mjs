import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { spawnSync } from "node:child_process";

test("one Changesets version updates every Cargo workspace package and detects drift", () => {
  const directory = mkdtempSync(join(tmpdir(), "homelab-version-"));
  const script = resolve("scripts/sync-version.mjs");
  try {
    for (const path of ["Cargo.toml", "Cargo.lock"]) writeFileSync(join(directory, path), readFileSync(path));
    writeFileSync(join(directory, "package.json"), JSON.stringify({ version: "9.8.7" }));
    const run = (...args) => spawnSync(process.execPath, [script, ...args], { cwd: directory, encoding: "utf8" });
    assert.notEqual(run("--check").status, 0);
    assert.equal(run().status, 0);
    assert.equal(run("--check").status, 0);
    const lock = readFileSync(join(directory, "Cargo.lock"), "utf8");
    for (const name of ["homelab", "homelab-core", "homelab-model", "homelab-monitor"]) {
      assert.ok(lock.includes(`name = "${name}"\nversion = "9.8.7"`));
    }
    writeFileSync(join(directory, "package.json"), JSON.stringify({ version: "bad version" }));
    assert.notEqual(run().status, 0);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});
