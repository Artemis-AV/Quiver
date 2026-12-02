#!/bin/zsh
# Publish Release: double-click in Finder to publish the version of Overlay
# Studio that's on main. GitHub builds it on a Mac, runs every test, and only
# then publishes the release; installed copies update themselves after that.
#
# The first run asks for a GitHub token (README: "Publishing a release") and
# keeps it in your Keychain as "Overlay Studio releases".
#
# The script runs on the Node that's built into Overlay Studio, so nothing else
# needs installing. The JavaScript at the end of this file is what it runs.

clear 2>/dev/null
# The app's built-in Node: Overlay Studio, or the app before it took that name
# (Overlay Relay, or an update to it that hasn't renamed itself yet).
for APP in "/Applications/Overlay Studio.app/Contents/MacOS/Overlay Studio" \
           "/Applications/Overlay Relay.app/Contents/MacOS/Overlay Studio" \
           "/Applications/Overlay Relay.app/Contents/MacOS/Overlay Relay"; do
  [[ -x "$APP" ]] && break
done
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
sed -n '/^\/\/ ---- publisher ----$/,$p' "$0" > "$WORK/publish.js"

if [[ -x "$APP" ]]; then
  ELECTRON_RUN_AS_NODE=1 "$APP" "$WORK/publish.js" "$@"
elif command -v node >/dev/null 2>&1; then
  node "$WORK/publish.js" "$@"
else
  echo "Put Overlay Studio in your Applications folder first: this script runs on the Node built into it."
  false
fi
STATUS=$?
echo
printf 'Press Return to close this window. '
read -r _
exit $STATUS

# Everything below is JavaScript; the shell stops at "exit" above.
// ---- publisher ----
'use strict';

const { execFileSync } = require('child_process');
const os = require('os');
const readline = require('readline');

const API = (process.env.OR_PUBLISH_API || 'https://api.github.com').replace(/\/+$/, '');
const REPO = process.env.OR_PUBLISH_REPO || 'Artemis-AV/overlay-studio';
const WORKFLOW = 'release.yml';
const KEYCHAIN = 'Overlay Studio releases';
const OLD_KEYCHAIN = 'Overlay Relay releases'; // where the token was kept before the rename
const POLL_MS = Number(process.env.OR_PUBLISH_POLL_MS) || 10000;
const TOKEN_HELP = `Make one at github.com/settings/personal-access-tokens/new:
  - Name: Overlay Studio releases
  - Repository access: Only select repositories, then overlay-studio
  - Repository permissions: Actions: Read and write, and Contents: Read-only`;

// What each step of the release workflow means, in the order it runs.
const STEPS = [
  [/^Install dependencies$/, 'Installing the build tools'],
  [/^Build the app$/, 'Building the app'],
  [/^Test the /, 'Running the tests'],
  [/^Smoke test /, 'Testing the built app: NDI, RTMP, SRT and the scoreboard'],
  [/^Publish the release$/, 'Publishing the release'],
];

class StopError extends Error {}
class TokenError extends StopError {}

let rl = null;
function ask(question) {
  if (!rl) rl = readline.createInterface({ input: process.stdin, terminal: false });
  process.stdout.write(question);
  return new Promise((resolve) => {
    const onClose = () => resolve('');
    rl.once('close', onClose);
    rl.once('line', (line) => {
      rl.off('close', onClose);
      resolve(line.trim());
    });
  });
}

async function askHidden(question) {
  const stty = (arg) => { try { execFileSync('stty', [arg], { stdio: ['inherit', 'ignore', 'ignore'] }); } catch { /* not a terminal */ } };
  stty('-echo');
  try {
    return await ask(question);
  } finally {
    stty('echo');
    process.stdout.write('\n');
  }
}

// ---- the token, kept in the Keychain ----------------------------------------------

function keychainToken(service = KEYCHAIN) {
  try {
    return execFileSync('security', ['find-generic-password', '-s', service, '-w'], { stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim();
  } catch {
    return '';
  }
}

function saveToken(token) {
  try {
    execFileSync('security', ['add-generic-password', '-s', KEYCHAIN, '-a', os.userInfo().username, '-w', token, '-U'], { stdio: 'ignore' });
    return true;
  } catch {
    console.log('(The token couldn’t be saved in your Keychain, so you’ll be asked again next time.)');
    return false;
  }
}

function deleteKeychainItem(service) {
  try { execFileSync('security', ['delete-generic-password', '-s', service], { stdio: 'ignore' }); } catch { /* wasn't there */ }
}

function forgetToken() {
  if (process.env.GITHUB_TOKEN) return;
  deleteKeychainItem(KEYCHAIN);
  deleteKeychainItem(OLD_KEYCHAIN);
}

async function getToken() {
  if (process.env.GITHUB_TOKEN) return process.env.GITHUB_TOKEN;
  const saved = keychainToken();
  if (saved) return saved;
  // A token saved before the rename still works (GitHub tokens follow a renamed
  // repository): keep it under the new name.
  const old = keychainToken(OLD_KEYCHAIN);
  if (old) {
    if (saveToken(old)) deleteKeychainItem(OLD_KEYCHAIN);
    return old;
  }
  console.log(`This needs a GitHub token that can start the release workflow.\n${TOKEN_HELP}\n`);
  const token = await askHidden('Paste the token and press Return (it won’t show): ');
  if (!token) throw new StopError('No token, so nothing was published.');
  saveToken(token);
  return token;
}

// ---- GitHub --------------------------------------------------------------------------------

let TOKEN = '';

async function github(method, path, { body, raw = false, allow = [] } = {}) {
  let res;
  try {
    res = await fetch(`${API}${path}`, {
      method,
      headers: {
        Accept: raw ? 'application/vnd.github.raw+json' : 'application/vnd.github+json',
        Authorization: `Bearer ${TOKEN}`,
        'X-GitHub-Api-Version': '2022-11-28',
        'User-Agent': 'overlay-studio-publish',
        ...(body ? { 'Content-Type': 'application/json' } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
    });
  } catch (err) {
    throw new StopError(`Couldn’t reach GitHub (${err.cause ? err.cause.code || err.cause.message : err.message}). Check the internet connection and run this again.`);
  }
  if (allow.includes(res.status)) return { status: res.status, data: null };
  const text = await res.text();
  if (res.status === 401) {
    forgetToken();
    throw new TokenError('GitHub didn’t accept the saved token (it may have expired), so it was removed. Run this again to enter a new one.');
  }
  if (res.status === 403 && res.headers.get('x-ratelimit-remaining') === '0') {
    throw new StopError('GitHub is limiting requests right now. Try again in a few minutes.');
  }
  if (res.status === 403 || (res.status === 404 && method !== 'GET')) {
    forgetToken();
    throw new TokenError(`The token isn’t allowed to do that (GitHub said ${res.status}), so it was removed. Make a new one and run this again.\n${TOKEN_HELP}`);
  }
  if (res.status < 200 || res.status >= 300) {
    let msg = text;
    try { msg = JSON.parse(text).message || text; } catch { /* plain text */ }
    throw new StopError(`GitHub answered ${res.status} for ${path}: ${String(msg).slice(0, 200)}`);
  }
  if (raw) return { status: res.status, data: text };
  return { status: res.status, data: text ? JSON.parse(text) : null };
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const minutes = (ms) => {
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
};

async function workflowRuns() {
  const { data } = await github('GET', `/repos/${REPO}/actions/workflows/${WORKFLOW}/runs?event=workflow_dispatch&branch=main&per_page=20`);
  return data.workflow_runs || [];
}

// ---- publishing ----------------------------------------------------------------------------

async function main() {
  if (process.argv.includes('--self-test')) {
    console.log(`ok: Node ${process.versions.node}${process.versions.electron ? ` in Electron ${process.versions.electron}` : ''}, fetch ${typeof fetch}`);
    return 0;
  }

  console.log('Publish Overlay Studio\n');
  TOKEN = await getToken();

  const pkg = JSON.parse((await github('GET', `/repos/${REPO}/contents/package.json?ref=main`, { raw: true })).data);
  const version = String(pkg.version || '').trim();
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new StopError(`package.json on main has no usable version (“${version}”).`);
  const tag = `v${version}`;

  const existing = await github('GET', `/repos/${REPO}/releases/tags/${tag}`, { allow: [404] });
  if (existing.status !== 404) {
    console.log(`Overlay Studio ${version} is already published:\n  ${existing.data.html_url}\n`);
    console.log('To publish again, merge a pull request that raises the version in package.json first.');
    return 0;
  }

  const head = (await github('GET', `/repos/${REPO}/commits/main`)).data;
  const subject = String(head.commit.message || '').split('\n')[0];
  const latest = await github('GET', `/repos/${REPO}/releases/latest`, { allow: [404] });
  console.log(`Ready to publish Overlay Studio ${version}`);
  console.log(`  from main: ${head.sha.slice(0, 7)} “${subject}”`);
  console.log(`  ${latest.status === 404 ? 'first release' : `the latest release is ${latest.data.tag_name.replace(/^v/, '')}`}`);
  console.log('');

  const answer = process.env.OR_PUBLISH_YES ? 'y' : await ask('Publish it? Type y and press Return: ');
  if (!/^y(es)?$/i.test(answer)) {
    console.log('Nothing was published.');
    return 0;
  }

  const before = new Set((await workflowRuns()).map((r) => r.id));
  const askedAt = Date.now();
  await github('POST', `/repos/${REPO}/actions/workflows/${WORKFLOW}/dispatches`, { body: { ref: 'main', inputs: { publish: 'true' } }, allow: [204] });

  // GitHub doesn't say which run it started: find the new one.
  let run = null;
  for (let i = 0; i < 40 && !run; i++) {
    await sleep(Math.min(POLL_MS, 3000));
    run = (await workflowRuns()).find((r) => !before.has(r.id) && Date.parse(r.created_at) >= askedAt - 120000) || null;
  }
  if (!run) throw new StopError(`GitHub accepted the request, but the run didn’t show up. Check https://github.com/${REPO}/actions`);
  const runId = run.id;
  const runUrl = run.html_url || `https://github.com/${REPO}/actions/runs/${runId}`;

  console.log(`\nGitHub is building and testing ${version} on a Mac. This takes about 6 minutes.`);
  console.log('You can close this window: the release still goes out once the tests pass.\n');
  console.log(`  ${runUrl}\n`);

  const shown = new Set();
  let waitingShown = false;
  const started = Date.now();
  for (;;) {
    run = (await github('GET', `/repos/${REPO}/actions/runs/${runId}`)).data;
    if (run.status === 'queued' || run.status === 'waiting' || run.status === 'pending') {
      if (!waitingShown) {
        console.log('  Waiting for a Mac (another build of main may be finishing first)…');
        waitingShown = true;
      }
    } else {
      const jobs = (await github('GET', `/repos/${REPO}/actions/runs/${runId}/jobs`)).data.jobs || [];
      for (const step of jobs.flatMap((j) => j.steps || [])) {
        if (step.status === 'queued' || step.conclusion === 'skipped') continue;
        const label = (STEPS.find(([re]) => re.test(step.name)) || [])[1];
        if (label && !shown.has(label)) {
          shown.add(label);
          console.log(`  ${minutes(Date.now() - started)}  ${label}…`);
        }
      }
    }
    if (run.status === 'completed') break;
    if (Date.now() - started > 60 * 60 * 1000) throw new StopError(`Still going after an hour. Check ${runUrl}`);
    await sleep(POLL_MS);
  }

  console.log('');
  if (run.conclusion === 'success') {
    const rel = await github('GET', `/repos/${REPO}/releases/tags/${tag}`, { allow: [404] });
    if (rel.status === 404) throw new StopError(`The run finished, but there’s no ${tag} release. Check ${runUrl}`);
    console.log(`Published Overlay Studio ${version}`);
    console.log(`  ${rel.data.html_url}`);
    console.log('\nInstalled copies offer the update within six hours, or right away from Settings → Updates → Check now.');
    return 0;
  }
  const jobs = (await github('GET', `/repos/${REPO}/actions/runs/${runId}/jobs`)).data.jobs || [];
  const failed = jobs.flatMap((j) => j.steps || []).find((s) => s.conclusion === 'failure');
  if (run.conclusion === 'cancelled') console.log('The run was cancelled. Nothing was published.');
  else console.log(`The run stopped${failed ? ` at “${failed.name}”` : ''}. Nothing was published.`);
  console.log(`  ${runUrl}`);
  return 1;
}

// Exit right away (open connections to GitHub would otherwise keep Node up for a while).
const finish = (code) => {
  if (rl) rl.close();
  process.stdout.write('', () => process.exit(code));
};
main().then(finish, (err) => {
  console.log(err instanceof StopError ? err.message : `Something went wrong: ${err && err.stack ? err.stack : err}`);
  finish(1);
});
