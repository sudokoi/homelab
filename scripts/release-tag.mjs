import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";

const run = (command, args) => execFileSync(command, args, { encoding: "utf8" }).trim();
const version = JSON.parse(readFileSync("package.json", "utf8")).version;
if (!/^\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?$/.test(version)) throw new Error("Invalid release version.");
const pending = readdirSync(".changeset").filter(name => name.endsWith(".md") && name !== "README.md");
if (pending.length) {
  console.log("Changesets are pending; the version PR owns the next release.");
  process.exit(0);
}
run("node", ["scripts/sync-version.mjs", "--check"]);
const previous = JSON.parse(run("git", ["show", "HEAD~1:package.json"])).version;
if (previous === version) {
  console.log("This commit does not change the application version.");
  process.exit(0);
}
if (!readFileSync("CHANGELOG.md", "utf8").includes(`## ${version}\n`)) throw new Error("The version needs a Changesets changelog entry.");
const tag = `v${version}`;
const existing = run("git", ["ls-remote", "--tags", "origin", `refs/tags/${tag}`]);
if (existing) {
  const tagged = run("git", ["rev-list", "-n", "1", tag]);
  if (tagged !== run("git", ["rev-parse", "HEAD"])) throw new Error("The release tag already points to another commit.");
} else {
  run("git", ["tag", tag]);
  run("git", ["push", "origin", tag]);
}
// GITHUB_TOKEN tag pushes do not emit another Actions run. Dispatch the same
// tag-based workflow explicitly, without a long-lived PAT.
run("gh", ["workflow", "run", "release.yml", "--ref", tag]);
console.log(`Published ${tag} and dispatched its release build.`);
