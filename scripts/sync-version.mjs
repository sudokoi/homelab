import { readFileSync, writeFileSync } from "node:fs";

const version = JSON.parse(readFileSync("package.json", "utf8")).version;
if (!/^\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?$/.test(version)) throw new Error("Invalid application version.");
const check = process.argv.includes("--check");
const cargo = readFileSync("Cargo.toml", "utf8");
const updated = cargo.replace(/(\[workspace\.package\]\s*\nversion = ")[^"]+(")/, `$1${version}$2`);
if (updated === cargo && !cargo.includes(`version = "${version}"`)) throw new Error("Workspace version is missing.");
const names = ["homelab", "homelab-core", "homelab-model", "homelab-monitor"];
let lock = readFileSync("Cargo.lock", "utf8");
let nextLock = lock;
for (const name of names) {
  const pattern = new RegExp(`(\\[\\[package\\]\\]\\nname = "${name}"\\nversion = ")[^"]+(")`);
  if (!pattern.test(nextLock)) throw new Error(`Missing workspace crate: ${name}`);
  nextLock = nextLock.replace(pattern, `$1${version}$2`);
}
if (check) {
  if (cargo !== updated || lock !== nextLock) throw new Error("Changesets and Cargo versions differ. Run pnpm version-packages.");
} else {
  writeFileSync("Cargo.toml", updated);
  writeFileSync("Cargo.lock", nextLock);
}
