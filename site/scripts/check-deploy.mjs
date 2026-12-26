// Runs deploy.sh against a local folder: ssh and rsync are stubs on PATH and a
// small HTTP server serves the live release, so no real target is touched.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'deploy.sh');
const scratch = [];
after(() => scratch.forEach((dir) => rmSync(dir, { recursive: true, force: true })));

function write(path, text, mode) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
  if (mode) chmodSync(path, mode);
}

async function target() {
  const dir = mkdtempSync(join(tmpdir(), 'deploy-'));
  scratch.push(dir);
  const root = join(dir, 'root');
  const seen = [];
  const server = createServer((request, response) => {
    let path = request.url.split('?')[0];
    seen.push(path);
    if (path.endsWith('/')) path += 'index.html';
    const file = join(root, 'current', path);
    if (!existsSync(file)) return response.writeHead(404).end();
    response.writeHead(200).end(readFileSync(file));
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  server.unref();

  // ssh: drop the options and the host, run the rest in a local shell.
  write(join(dir, 'bin/ssh'), '#!/bin/sh\nwhile [ "$1" = -o ]; do shift 2; done\nshift\nexec sh -c "$*"\n', 0o755);
  // rsync: copy the last-but-one argument into the path after the colon.
  write(
    join(dir, 'bin/rsync'),
    '#!/usr/bin/env bash\nsrc="${@: -2:1}"; dst="${@: -1}"\ncp -a "$src." "${dst#*:}"\n',
    0o755,
  );
  write(join(dir, 'env'), '');
  write(join(dir, 'site/index.html'), '<h1>site</h1>');
  write(join(dir, 'demo/index.html'), '<script src="app-0123456789abcdef.js"></script> app-0123456789abcdef_bg.wasm');
  write(join(dir, 'demo/app-0123456789abcdef.js'), 'export {};');
  write(join(dir, 'demo/app-0123456789abcdef_bg.wasm'), '\0asm' + 'x'.repeat(300));

  const deploy = (version, extra = {}) =>
    new Promise((done) => {
      const child = spawn('bash', [script, 'deploy'], {
        env: {
          PATH: `${join(dir, 'bin')}:${process.env.PATH}`,
          DEPLOY_ENV_FILE: join(dir, 'env'),
          DEPLOY_SSH_TARGET: 'stub',
          DEPLOY_REMOTE_ROOT: root,
          DEPLOY_CHECK_URL: `http://127.0.0.1:${server.address().port}`,
          DEPLOY_DIST: join(dir, 'site'),
          DEPLOY_VERSION: version,
          ...extra,
        },
      });
      let output = '';
      child.stdout.on('data', (chunk) => (output += chunk));
      child.stderr.on('data', (chunk) => (output += chunk));
      child.on('close', (code) => done({ code, output }));
    });
  const live = (path) => join(root, 'current', path);
  return { dir, seen, deploy, live, withDemo: { DEPLOY_DEMO_DIST: join(dir, 'demo') } };
}

test('a deploy without a demo bundle keeps the live demo and checks it', async () => {
  const t = await target();
  const first = await t.deploy('one', t.withDemo);
  assert.equal(first.code, 0, first.output);
  const headers = readFileSync(t.live('demo/_headers'), 'utf8');

  t.seen.length = 0;
  const second = await t.deploy('two');
  assert.equal(second.code, 0, second.output);
  assert.equal(readFileSync(t.live('version.txt'), 'utf8'), 'two\n');
  assert.ok(existsSync(t.live('demo/app-0123456789abcdef_bg.wasm')));
  assert.equal(readFileSync(t.live('demo/_headers'), 'utf8'), headers);
  assert.match(readFileSync(t.live('MANIFEST.sha256'), 'utf8'), /\.\/demo\/_headers/);
  assert.ok(t.seen.includes('/demo/app-0123456789abcdef_bg.wasm'), t.seen.join(' '));
});

test('a damaged live demo stops the switch', async () => {
  const t = await target();
  assert.equal((await t.deploy('one', t.withDemo)).code, 0);
  write(t.live('demo/app-0123456789abcdef.js'), 'damaged');

  const second = await t.deploy('two');
  assert.notEqual(second.code, 0, second.output);
  assert.equal(readFileSync(t.live('version.txt'), 'utf8'), 'one\n');
});

test('a first deploy without a demo ships the site alone', async () => {
  const t = await target();
  const only = await t.deploy('one');
  assert.equal(only.code, 0, only.output);
  assert.ok(!existsSync(t.live('demo')));
  assert.ok(!t.seen.some((path) => path.startsWith('/demo')));
});
