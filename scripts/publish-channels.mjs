import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const repository = "sudokoi/homelab";
const branch = "release-channels";
const targets = [
  "aarch64-apple-darwin",
  "aarch64-unknown-linux-gnu",
  "x86_64-unknown-linux-gnu",
];

function version(tag) {
  const match = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/.exec(tag);
  if (!match) return null;
  const pre = match[4]?.split(".") ?? [];
  if (pre.some((part) => /^\d+$/.test(part) && part.length > 1 && part.startsWith("0"))) return null;
  return { text: tag.slice(1), core: match.slice(1, 4).map(BigInt), pre };
}

function compare(a, b) {
  for (let index = 0; index < 3; index++) {
    if (a.core[index] !== b.core[index]) return a.core[index] > b.core[index] ? 1 : -1;
  }
  if (!a.pre.length || !b.pre.length) return Number(!a.pre.length) - Number(!b.pre.length);
  for (let index = 0; index < Math.max(a.pre.length, b.pre.length); index++) {
    const left = a.pre[index], right = b.pre[index];
    if (left === right) continue;
    if (left === undefined) return -1;
    if (right === undefined) return 1;
    const ln = /^\d+$/.test(left), rn = /^\d+$/.test(right);
    if (ln && rn) return BigInt(left) > BigInt(right) ? 1 : -1;
    if (ln !== rn) return ln ? -1 : 1;
    return left > right ? 1 : -1;
  }
  return 0;
}

export function channels(releases, requiredTag) {
  const candidates = releases.flatMap((release) => {
    const parsed = version(release.tag_name ?? "");
    if (!parsed || release.draft !== false || typeof release.prerelease !== "boolean") return [];
    const assets = new Set((release.assets ?? [])
      .filter((asset) => asset.state === "uploaded" && asset.size > 0)
      .map((asset) => asset.name));
    if (!["SHA256SUMS", ...targets.map((target) => `homelab-${parsed.text}-${target}.tar.gz`)]
      .every((name) => assets.has(name))) return [];
    return [{ ...parsed, preview: release.prerelease || parsed.pre.length > 0 }];
  }).sort((a, b) => compare(b, a));
  if (requiredTag && !candidates.some(candidate => `v${candidate.text}` === requiredTag)) {
    throw new Error(`Release ${requiredTag} is missing or incomplete. Retry the channel job after its assets are available.`);
  }
  return {
    "stable.txt": `${candidates.find((candidate) => !candidate.preview)?.text ?? "unavailable"}\n`,
    "preview.txt": `${candidates[0]?.text ?? "unavailable"}\n`,
  };
}

function api(path, body, allowMissing = false) {
  const args = ["api", `repos/${repository}/${path}`];
  if (body !== undefined) args.push("--input", "-");
  const result = spawnSync("gh", args, {
    input: body === undefined ? undefined : JSON.stringify(body),
    encoding: "utf8", maxBuffer: 32 * 1024 * 1024,
  });
  if (result.status !== 0) {
    if (allowMissing && result.stderr.includes("(HTTP 404)")) return null;
    throw new Error(`GitHub request failed: ${path}\n${result.stderr}`);
  }
  return JSON.parse(result.stdout);
}

function publish() {
  const releases = [];
  for (let page = 1; ; page++) {
    const batch = api(`releases?per_page=100&page=${page}`);
    releases.push(...batch);
    if (batch.length < 100) break;
  }
  const files = channels(releases, process.env.RELEASE_TAG);
  if (process.argv.includes("--dry-run")) {
    console.log(JSON.stringify(files, null, 2));
    return;
  }
  const previous = api(`git/ref/heads/${branch}`, undefined, true);
  const tree = api("git/trees", {
    tree: Object.entries(files).map(([path, content]) => ({ path, content, mode: "100644", type: "blob" })),
  });
  if (previous) {
    const commit = api(`git/commits/${previous.object.sha}`);
    if (commit.tree.sha === tree.sha) {
      console.log("Release channels already match published assets.");
      return;
    }
  }
  const commit = api("git/commits", {
    message: "chore: update published release channels",
    tree: tree.sha,
    parents: previous ? [previous.object.sha] : [],
  });
  if (previous) {
    // A concurrent change is rejected because this commit must fast-forward the branch.
    const result = spawnSync("gh", ["api", "--method", "PATCH",
      `repos/${repository}/git/refs/heads/${branch}`, "--input", "-"], {
      input: JSON.stringify({ sha: commit.sha, force: false }), encoding: "utf8",
    });
    if (result.status !== 0) throw new Error(`Cannot advance release channels: ${result.stderr}`);
  } else {
    api("git/refs", { ref: `refs/heads/${branch}`, sha: commit.sha });
  }
  const published = api(`git/ref/heads/${branch}`);
  if (published.object.sha !== commit.sha) throw new Error("Installer channel verification failed.");
  console.log(`Published channels: ${JSON.stringify(files)}`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) publish();
