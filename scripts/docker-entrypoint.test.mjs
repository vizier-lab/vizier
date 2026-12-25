import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

const entrypoint = fileURLToPath(new URL("../docker-entrypoint.sh", import.meta.url));
const root = mkdtempSync(join(tmpdir(), "vizier-entrypoint-"));
after(() => rmSync(root, { recursive: true, force: true }));

// Stands in for the binary: prints the secret it was given, then its arguments.
const bin = join(root, "bin");
mkdirSync(bin);
writeFileSync(join(bin, "vizier"), '#!/bin/sh\necho "secret=${VIZIER_JWT_SECRET-unset}"\necho "args=$*"\n');
chmodSync(join(bin, "vizier"), 0o755);

let homes = 0;
const home = () => {
  const dir = join(root, `home-${homes++}`);
  mkdirSync(dir);
  return dir;
};
const start = (HOME, env = {}, args = []) => {
  const run = spawnSync("bash", [entrypoint, ...args], { env: { PATH: `${bin}:${process.env.PATH}`, HOME, ...env }, encoding: "utf8" });
  return { ...run, secret: /^secret=(.*)$/m.exec(run.stdout)?.[1], args: /^args=(.*)$/m.exec(run.stdout)?.[1] };
};
const keyIn = (workspace) => join(workspace, ".runtime", "jwt.key");

test("without a secret, one is generated, kept private and used again", () => {
  const at = home();
  const first = start(at);
  assert.equal(first.status, 0, first.stderr);
  assert.match(first.secret, /^[0-9a-f]{64}$/);
  const key = keyIn(join(at, ".vizier"));
  assert.equal(readFileSync(key, "utf8"), first.secret);
  assert.equal(statSync(key).mode & 0o777, 0o600);
  assert.deepEqual(readdirSync(join(at, ".vizier", ".runtime")), ["jwt.key"]);
  assert.equal(start(at).secret, first.secret);
});

test("two servers never share a secret, and it is never printed", () => {
  const one = start(home());
  assert.notEqual(one.secret, start(home()).secret);
  assert.ok(!one.stderr.includes(one.secret));
});

test("an empty secret counts as none", () => {
  assert.match(start(home(), { VIZIER_JWT_SECRET: "" }).secret, /^[0-9a-f]{64}$/);
});

test("a secret of your own is used as it is and nothing is written", () => {
  const at = home();
  assert.equal(start(at, { VIZIER_JWT_SECRET: "mine" }).secret, "mine");
  assert.ok(!existsSync(join(at, ".vizier")));
});

test("the key is kept in the workspace the server uses", () => {
  const data = join(root, "data");
  const run = start(home(), { VIZIER_DATA_DIR: data });
  assert.equal(readFileSync(keyIn(data), "utf8"), run.secret);
  assert.equal(run.args, `run --data-dir ${data}`);

  const config = join(root, "config");
  mkdirSync(config);
  const configured = start(home(), { VIZIER_CONFIG: join(config, "vizier.yaml") });
  assert.equal(readFileSync(keyIn(join(config, ".vizier")), "utf8"), configured.secret);
});

test("a workspace that cannot be written still gets a random secret, and says so", () => {
  const file = join(root, "not-a-directory");
  writeFileSync(file, "");
  const run = start(home(), { VIZIER_DATA_DIR: file });
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.secret, /^[0-9a-f]{64}$/);
  assert.match(run.stderr, /sign in again after a restart/);
});

test("a key that cannot be read stops the start", { skip: process.getuid?.() === 0 }, () => {
  const at = home();
  start(at);
  chmodSync(keyIn(join(at, ".vizier")), 0o000);
  const run = start(at);
  assert.notEqual(run.status, 0);
  assert.equal(run.secret, undefined);
});

test("other commands pass through untouched", () => {
  const at = home();
  const run = start(at, {}, ["agent", "ps"]);
  assert.equal(run.args, "agent ps");
  assert.equal(run.secret, "unset");
  assert.ok(!existsSync(join(at, ".vizier")));
});
