'use strict';
// Publish Release.command against a fake GitHub: the publisher script is cut
// out of the .command file exactly as the launcher does it, then run with
// Node. Covers a release going out, a failing run, a version that's already
// published, saying no, a token GitHub won't accept (it must be removed
// from the Keychain, which a stand-in `security` records), and a token saved
// under the app's old name (Overlay Relay), which moves to the new one.
const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const http = require('http');
const os = require('os');
const path = require('path');

const root = path.resolve(__dirname, '..');
const command = path.join(root, 'Publish Release.command');
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'or-publish-'));
const script = path.join(work, 'publish.js');
execFileSync('/bin/sh', ['-c', `sed -n '/^\\/\\/ ---- publisher ----$/,$p' "$1" > "$2"`, 'sh', command, script]);

// A stand-in for macOS's `security`, logging each call; "find" answers with
// $FAKE_SAVED_TOKEN (only for $FAKE_SAVED_SERVICE, when that's set).
const bin = path.join(work, 'bin');
fs.mkdirSync(bin);
fs.writeFileSync(path.join(bin, 'security'), `#!/bin/sh
echo "$@" >> "${work}/security.log"
if [ "$1" = "find-generic-password" ]; then
  if [ -n "$FAKE_SAVED_TOKEN" ] && { [ -z "$FAKE_SAVED_SERVICE" ] || [ "$3" = "$FAKE_SAVED_SERVICE" ]; }; then echo "$FAKE_SAVED_TOKEN"; exit 0; fi
  exit 44
fi
exit 0
`, { mode: 0o755 });

let failures = 0;
const check = (label, ok, extra = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'} ${label}${!ok && extra ? `\n     ${extra.split('\n').join('\n     ')}` : ''}`);
  if (!ok) failures++;
};

// ---- a fake GitHub ----------------------------------------------------------------

function fakeGitHub({ version = '1.1.0', published = [], outcome = 'success', badToken = false }) {
  const state = { version, releases: new Set(published), runs: [], dispatches: [], auth: [] };
  const STEP_NAMES = ['Set up job', 'Install dependencies', 'Build the app', 'Get the SRT tools', 'Test the RTMP and SRT servers and the scoreboard', 'Smoke test the packaged app', 'Publish the release'];
  const json = (res, status, obj) => {
    res.writeHead(status, { 'Content-Type': 'application/json' });
    res.end(obj === undefined ? '' : JSON.stringify(obj));
  };
  const server = http.createServer((req, res) => {
    state.auth.push(req.headers.authorization);
    if (badToken) return json(res, 401, { message: 'Bad credentials' });
    const u = new URL(req.url, 'http://x');
    const p = u.pathname;
    const base = '/repos/A/B';
    if (req.method === 'GET' && p === `${base}/contents/package.json`) {
      res.writeHead(200, { 'Content-Type': 'application/vnd.github.raw+json' });
      return res.end(JSON.stringify({ name: 'overlay-studio', version: state.version }));
    }
    if (req.method === 'GET' && p.startsWith(`${base}/releases/tags/`)) {
      const tag = p.split('/').pop();
      return state.releases.has(tag) ? json(res, 200, { tag_name: tag, html_url: `https://github.com/A/B/releases/tag/${tag}` }) : json(res, 404, { message: 'Not Found' });
    }
    if (req.method === 'GET' && p === `${base}/releases/latest`) return json(res, 200, { tag_name: 'v1.0.0' });
    if (req.method === 'GET' && p === `${base}/commits/main`) return json(res, 200, { sha: '95a13df0123456789', commit: { message: 'Merge pull request #2\n\nmore' } });
    if (req.method === 'GET' && p === `${base}/actions/workflows/release.yml/runs`) {
      return json(res, 200, { workflow_runs: state.runs.map((r) => ({ id: r.id, created_at: r.created_at, html_url: r.html_url })) });
    }
    if (req.method === 'POST' && p === `${base}/actions/workflows/release.yml/dispatches`) {
      let body = '';
      req.on('data', (d) => { body += d; });
      req.on('end', () => {
        state.dispatches.push(JSON.parse(body));
        state.runs.push({ id: 777, created_at: new Date().toISOString(), html_url: 'https://github.com/A/B/actions/runs/777', polls: 0 });
        res.writeHead(204);
        res.end();
      });
      return undefined;
    }
    const m = /^\/repos\/A\/B\/actions\/runs\/(\d+)(\/jobs)?$/.exec(p);
    if (req.method === 'GET' && m) {
      const run = state.runs.find((r) => r.id === Number(m[1]));
      if (!m[2]) run.polls++;
      // The run moves one step forward per poll.
      const done = run.polls > STEP_NAMES.length;
      const at = Math.min(run.polls, STEP_NAMES.length);
      const failAt = outcome === 'failure' ? 4 : 99;
      const steps = STEP_NAMES.map((name, i) => {
        if (outcome === 'failure' && i > failAt) return { name, status: 'completed', conclusion: 'skipped' };
        if (i < at || done) return { name, status: 'completed', conclusion: i === failAt ? 'failure' : 'success' };
        if (i === at) return { name, status: 'in_progress', conclusion: null };
        return { name, status: 'queued', conclusion: null };
      });
      if (m[2]) return json(res, 200, { jobs: [{ steps }] });
      const status = run.polls === 1 ? 'queued' : done ? 'completed' : 'in_progress';
      if (done && outcome === 'success') state.releases.add(`v${state.version}`);
      return json(res, 200, { id: run.id, status, conclusion: done ? outcome : null, html_url: run.html_url });
    }
    return json(res, 404, { message: `no route ${req.method} ${p}` });
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve({ server, state, url: `http://127.0.0.1:${server.address().port}` })));
}

function publish(api, { input = 'y\n', env = {} } = {}) {
  return new Promise((resolve) => {
    const p = spawn(process.execPath, [script], {
      env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, OR_PUBLISH_API: api, OR_PUBLISH_REPO: 'A/B', OR_PUBLISH_POLL_MS: '30', GITHUB_TOKEN: 'test-token', ...env },
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    let out = '';
    p.stdout.on('data', (d) => { out += d; });
    p.stderr.on('data', (d) => { out += d; });
    p.stdin.end(input);
    const timer = setTimeout(() => p.kill('SIGKILL'), 20000);
    p.on('exit', (code) => { clearTimeout(timer); resolve({ code, out }); });
  });
}

(async () => {
  {
    const out = execFileSync(process.execPath, [script, '--self-test']).toString();
    check('self-test runs', /^ok: Node \d+/.test(out) && /fetch function/.test(out), out);
  }

  {
    const gh = await fakeGitHub({});
    const r = await publish(gh.url);
    check('publishes: asks GitHub to run the release workflow on main with publish on',
      gh.state.dispatches.length === 1 && JSON.stringify(gh.state.dispatches[0]) === JSON.stringify({ ref: 'main', inputs: { publish: 'true' } }), JSON.stringify(gh.state.dispatches));
    check('publishes: sends the token', gh.state.auth.every((a) => a === 'Bearer test-token'));
    check('publishes: shows what it will publish', /Ready to publish Overlay Studio 1\.1\.0/.test(r.out) && /95a13df “Merge pull request #2”/.test(r.out) && /latest release is 1\.0\.0/.test(r.out), r.out);
    check('publishes: follows the steps in order', /Building the app[\s\S]*Running the tests[\s\S]*Testing the built app[\s\S]*Publishing the release/.test(r.out), r.out);
    check('publishes: reports the release and exits 0', r.code === 0 && /Published Overlay Studio 1\.1\.0\n {2}https:\/\/github\.com\/A\/B\/releases\/tag\/v1\.1\.0/.test(r.out), `exit ${r.code}\n${r.out}`);
    gh.server.close();
  }

  {
    const gh = await fakeGitHub({ outcome: 'failure' });
    const r = await publish(gh.url);
    check('a failing run: says where it stopped, that nothing was published, exits 1',
      r.code === 1 && /stopped at “Test the RTMP and SRT servers and the scoreboard”\. Nothing was published\./.test(r.out) && !/Publishing the release/.test(r.out), `exit ${r.code}\n${r.out}`);
    gh.server.close();
  }

  {
    const gh = await fakeGitHub({ published: ['v1.1.0'] });
    const r = await publish(gh.url);
    check('already published: says so and starts nothing', r.code === 0 && /1\.1\.0 is already published/.test(r.out) && gh.state.dispatches.length === 0, `exit ${r.code}\n${r.out}`);
    gh.server.close();
  }

  {
    const gh = await fakeGitHub({});
    const r = await publish(gh.url, { input: 'n\n' });
    check('answering no: nothing is started', r.code === 0 && /Nothing was published/.test(r.out) && gh.state.dispatches.length === 0, `exit ${r.code}\n${r.out}`);
    gh.server.close();
  }

  {
    fs.rmSync(path.join(work, 'security.log'), { force: true });
    const gh = await fakeGitHub({ badToken: true });
    const r = await publish(gh.url, { env: { GITHUB_TOKEN: '', FAKE_SAVED_TOKEN: 'expired-token' } });
    const log = fs.existsSync(path.join(work, 'security.log')) ? fs.readFileSync(path.join(work, 'security.log'), 'utf8') : '';
    check('a rejected token: used the saved one, removed it, explains, exits 1',
      r.code === 1 && gh.state.auth[0] === 'Bearer expired-token' && /delete-generic-password -s Overlay Studio releases/.test(log) && /didn’t accept the saved token/.test(r.out), `exit ${r.code}\nsecurity: ${log}\n${r.out}`);
    gh.server.close();
  }

  {
    fs.rmSync(path.join(work, 'security.log'), { force: true });
    const gh = await fakeGitHub({ published: ['v1.1.0'] });
    const r = await publish(gh.url, { input: 'new-token\n', env: { GITHUB_TOKEN: '' } });
    const log = fs.existsSync(path.join(work, 'security.log')) ? fs.readFileSync(path.join(work, 'security.log'), 'utf8') : '';
    check('no saved token: asks for one, keeps it in the Keychain and uses it',
      r.code === 0 && /Paste the token/.test(r.out) && /add-generic-password -s Overlay Studio releases -a \S+ -w new-token -U/.test(log) && gh.state.auth[0] === 'Bearer new-token', `exit ${r.code}\nsecurity: ${log}\n${r.out}`);
    gh.server.close();
  }

  {
    fs.rmSync(path.join(work, 'security.log'), { force: true });
    const gh = await fakeGitHub({ published: ['v1.1.0'] });
    const r = await publish(gh.url, { env: { GITHUB_TOKEN: '', FAKE_SAVED_TOKEN: 'old-token', FAKE_SAVED_SERVICE: 'Overlay Relay releases' } });
    const log = fs.existsSync(path.join(work, 'security.log')) ? fs.readFileSync(path.join(work, 'security.log'), 'utf8') : '';
    check('a token saved before the rename: used, and moved to the new name',
      r.code === 0 && gh.state.auth[0] === 'Bearer old-token' && !/Paste the token/.test(r.out)
        && /add-generic-password -s Overlay Studio releases -a \S+ -w old-token -U/.test(log) && /delete-generic-password -s Overlay Relay releases/.test(log),
      `exit ${r.code}\nsecurity: ${log}\n${r.out}`);
    gh.server.close();
  }

  fs.rmSync(work, { recursive: true, force: true });
  console.log(failures ? `${failures} failure(s)` : 'all passed');
  process.exit(failures ? 1 : 0);
})();
