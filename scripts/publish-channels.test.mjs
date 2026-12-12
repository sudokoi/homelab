import { test } from "node:test";
import assert from "node:assert/strict";
import { channels } from "./publish-channels.mjs";

function release(version, prerelease = false, overrides = {}) {
  return {
    tag_name: `v${version}`, prerelease, draft: false,
    assets: ["SHA256SUMS", ...[
      "aarch64-apple-darwin",
      "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu",
    ].map((target) => `homelab-${version}-${target}.tar.gz`)]
      .map((name) => ({ name, state: "uploaded", size: 123 })),
    ...overrides,
  };
}

test("channels select semantic versions and require complete published assets", () => {
  const data = [
    release("0.9.0"), release("0.10.0"),
    release("0.11.0", true),
    release("9.0.0", false, { draft: true }),
    release("8.0.0", false, { assets: [] }),
    release("7.0.0", false, { assets: release("7.0.0").assets.map((a) => ({ ...a, state: "new" })) }),
    release("6.0.0", false, { assets: release("6.0.0").assets.map((a) => ({ ...a, size: 0 })) }),
    release("1.0.0;bad"),
  ];
  assert.deepEqual(channels(data), { "stable.txt": "0.10.0\n", "preview.txt": "0.11.0\n" });
});

test("the release job rejects missing or incomplete tags without rolling channels back for older tags", () => {
  const latest = release("0.3.2");
  const older = release("0.3.1");
  assert.throws(() => channels([older], "v0.3.2"), /missing or incomplete/);
  assert.equal(channels([older, latest], "v0.3.1")["stable.txt"], "0.3.2\n");
  latest.assets.pop();
  assert.throws(() => channels([older, latest], "v0.3.2"), /missing or incomplete/);
});

test("an older Intel Mac archive cannot substitute for a required target", () => {
  const older = release("0.3.0");
  older.assets.push({ name: "homelab-0.3.0-x86_64-apple-darwin.tar.gz", state: "uploaded", size: 123 });
  const incomplete = release("0.4.0");
  incomplete.assets.pop();
  incomplete.assets.push({ name: "homelab-0.4.0-x86_64-apple-darwin.tar.gz", state: "uploaded", size: 123 });
  assert.equal(channels([older, incomplete])["stable.txt"], "0.3.0\n");
});

test("preview-only repositories never silently select a stable version", () => {
  assert.deepEqual(channels([release("0.2.0", true)]), {
    "stable.txt": "unavailable\n", "preview.txt": "0.2.0\n",
  });
  assert.deepEqual(channels([]), { "stable.txt": "unavailable\n", "preview.txt": "unavailable\n" });
});

test("prerelease ordering follows SemVer and stable releases take precedence", () => {
  assert.equal(channels([
    release("1.0.0-rc.2", true), release("1.0.0-rc.10", true),
    release("1.0.0-rc.01", true), release("1.0.0-beta", true),
  ])["preview.txt"], "1.0.0-rc.10\n");
  assert.deepEqual(channels([release("1.0.0-rc.10", true), release("1.0.0")]), {
    "stable.txt": "1.0.0\n", "preview.txt": "1.0.0\n",
  });
  assert.equal(channels([release("1.0.0-rc.1")])["stable.txt"], "unavailable\n");
});
