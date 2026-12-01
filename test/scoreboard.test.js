'use strict';
// Scoreboard data layer: XML/JSON feeds, ScoreSight's format, cleaning OCR
// readings, the stable-read filter, manual fields and the manual clock, and
// polling a live feed over HTTP and from a file.
const assert = require('assert');
const fs = require('fs');
const http = require('http');
const os = require('os');
const path = require('path');
const { parseXml, parseFeed } = require('../src/scoreboard/xml');
const { clean } = require('../src/scoreboard/fields');
const { Scoreboard, normalize, msToClock, clockToMs } = require('../src/scoreboard/model');
const { DataSource } = require('../src/scoreboard/source');

let failures = 0;
const results = [];
async function test(name, fn) {
  try {
    await fn();
    results.push(`PASS ${name}`);
  } catch (err) {
    failures++;
    results.push(`FAIL ${name}: ${err.message}`);
  }
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ScoreSight's feed, exactly as it serves it.
const SCORESIGHT_XML = '<data><result name="Home Score" result="33" result_state="SameNoChange" x="534.0" y="443.0" width="234.0" height="168.0" /><result name="Away Score" result="59" result_state="SameNoChange" x="1312.0" y="448.0" width="243.0" height="169.0" /><result name="Time" result="5:58" result_state="SameNoChange" x="808.0" y="334.0" width="459.0" height="179.0" /><result name="Period" result="3rd" result_state="SameNoChange" x="1194.7301006404393" y="581.0" width="82.26989935956067" height="123.0" /></data>';
const SCORESIGHT_JSON = '[{"name":"Home Score","text":"35","state":"SameNoChange","rect":{"x":534.0,"y":443.0,"width":234.0,"height":168.0}},{"name":"Time","text":"5:56","state":"Success","rect":{"x":808.0,"y":334.0,"width":459.0,"height":179.0}}]';

(async () => {
  await test('XML: elements, attributes, text, entities, CDATA, comments', () => {
    const doc = parseXml('<?xml version="1.0"?>\n<!DOCTYPE x>\n<a b="1" c=\'x &amp; y\'><!-- note --><d>Tom &lt;3 &#65;&#x42;</d><e><![CDATA[<raw>]]></e><f/></a>');
    assert.strictEqual(doc.name, 'a');
    assert.deepStrictEqual(doc.attrs, { b: '1', c: 'x & y' });
    assert.strictEqual(doc.children[0].text, 'Tom <3 AB');
    assert.strictEqual(doc.children[1].text, '<raw>');
    assert.strictEqual(doc.children[2].name, 'f');
  });

  await test('XML: malformed documents are rejected', () => {
    for (const bad of ['', '<a>', '<a></b>', '<a><b></a>', '<a x=1/>', 'text', '<a/><b/>', '<data><result name="Home']) {
      assert.throws(() => parseXml(bad), undefined, `accepted ${JSON.stringify(bad)}`);
    }
  });

  await test('ScoreSight XML becomes fields by box name', () => {
    const doc = parseFeed(SCORESIGHT_XML, 'text/xml; charset=utf-8');
    assert.strictEqual(doc.format, 'scoresight');
    assert.deepStrictEqual(Object.keys(doc.fields), ['Home Score', 'Away Score', 'Time', 'Period']);
    assert.deepStrictEqual(doc.fields['Home Score'], { value: '33', state: 'SameNoChange' });
    assert.strictEqual(doc.fields.Period.value, '3rd');
  });

  await test('ScoreSight JSON works too', () => {
    const doc = parseFeed(SCORESIGHT_JSON, 'application/json');
    assert.strictEqual(doc.format, 'scoresight');
    assert.deepStrictEqual(doc.fields.Time, { value: '5:56', state: 'Success' });
  });

  await test('other XML becomes path fields, plus fields by name attribute', () => {
    const doc = parseFeed('<sb><home><score>12</score></home><away score="9"/><clock running="1">4:00</clock><field name="Shot Clock">14</field><p>1</p><p>2</p></sb>');
    assert.strictEqual(doc.format, 'xml');
    assert.strictEqual(doc.fields['sb/home/score'].value, '12');
    assert.strictEqual(doc.fields['sb/away@score'].value, '9');
    assert.strictEqual(doc.fields['sb/clock'].value, '4:00');
    assert.strictEqual(doc.fields['sb/clock@running'].value, '1');
    assert.strictEqual(doc.fields['Shot Clock'].value, '14');
    assert.strictEqual(doc.fields['sb/p[2]'].value, '2');
  });

  await test('cleaning: game clock readings', () => {
    const ok = { '5:58': '5:58', '05:58': '5:58', '12:00': '12:00', ':45': '0:45', '0:07': '0:07', '45.3': '45.3', '4.5': '4.5', '5.58': '5:58', '558': '5:58', '1200': '12:00', '45': '0:45', ' 7 : 30 ': '7:30', '7;30': '7:30' };
    for (const [raw, want] of Object.entries(ok)) assert.deepStrictEqual(clean('clock', raw), { ok: true, value: want }, raw);
    for (const raw of ['', '12:75', 'ab:cd', '1:2:3', '99.99', '5:5', '875']) assert.strictEqual(clean('clock', raw).ok, false, raw);
  });

  await test('cleaning: scores, fouls, period, shot clock', () => {
    assert.deepStrictEqual(clean('score', '33'), { ok: true, value: 33 });
    assert.deepStrictEqual(clean('score', ' 7'), { ok: true, value: 7 });
    assert.strictEqual(clean('score', '').ok, false);
    assert.strictEqual(clean('score', 'B8').ok, true); // one stray character is tolerated
    assert.strictEqual(clean('score', 'abc').ok, false);
    assert.strictEqual(clean('score', '1234').ok, false);
    assert.strictEqual(clean('count', '45').ok, false);
    assert.deepStrictEqual(clean('period', '3rd'), { ok: true, value: '3rd' });
    assert.deepStrictEqual(clean('period', '3RD'), { ok: true, value: '3rd' });
    assert.deepStrictEqual(clean('period', '2'), { ok: true, value: '2nd' });
    assert.deepStrictEqual(clean('period', '5'), { ok: true, value: 'OT' });
    assert.deepStrictEqual(clean('period', '6'), { ok: true, value: '2OT' });
    assert.deepStrictEqual(clean('period', 'ot'), { ok: true, value: 'OT' });
    assert.deepStrictEqual(clean('period', 'Half'), { ok: true, value: 'HALF' });
    assert.strictEqual(clean('period', '0').ok, false);
    assert.strictEqual(clean('period', '3r#d!').ok, false);
    assert.deepStrictEqual(clean('shot', ''), { ok: true, value: '' });
    assert.deepStrictEqual(clean('shot', '07'), { ok: true, value: '7' });
    assert.deepStrictEqual(clean('shot', '4.2'), { ok: true, value: '4.2' });
    assert.strictEqual(clean('shot', 'x9').ok, false);
  });

  await test('scoreboard: feed values go on air, junk readings are ignored', () => {
    const sb = new Scoreboard({});
    sb.applyFeed(parseFeed(SCORESIGHT_XML));
    let d = sb.display();
    assert.strictEqual(d.home.score, 33);
    assert.strictEqual(d.away.score, 59);
    assert.strictEqual(d.clock, '5:58');
    assert.strictEqual(d.period, '3rd');
    sb.applyFeed(parseFeed('<data><result name="Time" result="5:#" result_state="Success"/><result name="Period" result="2" result_state="FailedFilter"/></data>'));
    d = sb.display();
    assert.strictEqual(d.clock, '5:58', 'unreadable clock kept the last good value');
    assert.strictEqual(d.period, '3rd', 'a failed reading was skipped');
    assert.strictEqual(sb.control().fields.clock.ignored, 1);
  });

  await test('scoreboard: a score must read the same twice before it changes', () => {
    const sb = new Scoreboard({});
    const feed = (home) => parseFeed(`<data><result name="Home Score" result="${home}" result_state="Success"/></data>`);
    sb.applyFeed(feed(10));
    assert.strictEqual(sb.display().home.score, 10, 'first reading is taken as is');
    sb.applyFeed(feed(18)); // OCR flicker
    assert.strictEqual(sb.display().home.score, 10);
    sb.applyFeed(feed(12));
    assert.strictEqual(sb.display().home.score, 10);
    sb.applyFeed(feed(12));
    assert.strictEqual(sb.display().home.score, 12);
    sb.update({ source: { stableReads: 1 } });
    sb.applyFeed(feed(14));
    assert.strictEqual(sb.display().home.score, 14, 'with 1 read, changes are immediate');
  });

  await test('scoreboard: a clock counting down goes straight on air, a jump needs a second reading', () => {
    const sb = new Scoreboard({});
    const feed = (t) => parseFeed(`<data><result name="Time" result="${t}" result_state="Success"/><result name="Period" result="3" result_state="Success"/></data>`);
    sb.applyFeed(feed('5:58'));
    assert.strictEqual(sb.display().clock, '5:58');
    sb.applyFeed(feed('5:57'));
    assert.strictEqual(sb.display().clock, '5:57', 'one second down: immediate');
    sb.applyFeed(feed('3:57')); // misread
    assert.strictEqual(sb.display().clock, '5:57');
    sb.applyFeed(feed('5:56'));
    assert.strictEqual(sb.display().clock, '5:56');
    sb.applyFeed(feed('8:00')); // new quarter: confirmed on the next reading
    assert.strictEqual(sb.display().clock, '5:56');
    sb.applyFeed(feed('8:00'));
    assert.strictEqual(sb.display().clock, '8:00');
    sb.applyFeed(feed('59.9'));
    sb.applyFeed(feed('59.9'));
    sb.applyFeed(feed('59.8'));
    assert.strictEqual(sb.display().clock, '59.8', 'tenths count down too');
  });

  await test('scoreboard: manual fields, fallback, bonus and actions', () => {
    const sb = new Scoreboard({});
    sb.applyFeed(parseFeed(SCORESIGHT_XML));
    // fouls aren't in this feed: they fall back to the manual values
    assert.strictEqual(sb.control().fields.homeFouls.source, 'fallback');
    sb.act({ type: 'fouls', team: 'away', delta: 1 });
    for (let i = 0; i < 4; i++) sb.act({ type: 'fouls', team: 'away', delta: 1 });
    let d = sb.display();
    assert.strictEqual(d.away.fouls, 5);
    assert.strictEqual(d.home.bonus, true, 'home is in the bonus at 5 away fouls');
    assert.strictEqual(d.away.bonus, false);
    sb.update({ bonusAt: 0 });
    assert.strictEqual(sb.display().home.bonus, false);
    // switch the home score to manual
    sb.update({ mode: { homeScore: 'manual' }, manual: { homeScore: '40' } });
    sb.act({ type: 'score', team: 'home', delta: 3 });
    d = sb.display();
    assert.strictEqual(d.home.score, 43);
    assert.strictEqual(d.away.score, 59, 'away still from the feed');
    sb.act({ type: 'period', delta: 1 });
    sb.update({ mode: { period: 'manual' } });
    assert.strictEqual(sb.display().period, '2nd');
    sb.update({ teams: { home: { name: 'Hornets', color: '#8F37A5', logo: 'evil.png' } } });
    assert.deepStrictEqual(sb.display().home.name, 'Hornets');
    assert.strictEqual(sb.cfg.teams.home.color, '#8f37a5');
    assert.strictEqual(sb.cfg.teams.home.logo, '', 'logos only change through upload');
    sb.update({ show: { caption: true } });
    assert.strictEqual(sb.display().show.caption, false, 'no caption text: nothing to show');
    sb.update({ caption: 'HORNET STUDIOS BASKETBALL COVERAGE' });
    assert.strictEqual(sb.display().show.caption, true);
    assert.strictEqual(sb.act({ type: 'bogus' }).ok, false);
    sb.dispose();
  });

  await test('scoreboard: swapping teams swaps names, scores and feed mapping', () => {
    const sb = new Scoreboard({ teams: { home: { name: 'Hornets' }, away: { name: 'Tigers' } } });
    sb.applyFeed(parseFeed(SCORESIGHT_XML));
    sb.act({ type: 'swap-teams' });
    const d = sb.display();
    assert.strictEqual(d.home.name, 'Tigers');
    assert.strictEqual(d.home.score, 59);
    assert.strictEqual(d.away.score, 33);
    assert.strictEqual(sb.cfg.map.homeScore, 'Away Score');
    sb.applyFeed(parseFeed(SCORESIGHT_XML));
    assert.strictEqual(sb.display().home.score, 59, 'still right after the next reading');
  });

  await test('manual clock: runs, shows tenths under a minute, stops at zero', async () => {
    assert.strictEqual(msToClock(480000), '8:00');
    assert.strictEqual(msToClock(479999), '7:59');
    assert.strictEqual(msToClock(60000), '1:00');
    assert.strictEqual(msToClock(59999), '59.9');
    assert.strictEqual(msToClock(0), '0.0');
    assert.strictEqual(clockToMs('7:30'), 450000);
    assert.strictEqual(clockToMs('9.5'), 9500);
    const sb = new Scoreboard({ mode: { clock: 'manual' } });
    const seen = [];
    sb.on('display', (d) => seen.push(d.clock));
    assert.strictEqual(sb.act({ type: 'clock', op: 'set', value: '0:01' }).ok, true);
    assert.strictEqual(sb.display().clock, '1.0');
    sb.act({ type: 'clock', op: 'start' });
    await sleep(1300);
    assert.strictEqual(sb.display().clock, '0.0');
    assert.strictEqual(sb.clock.running, false);
    assert.ok(seen.includes('0.5') && seen.length >= 8, `pushed ${seen.join(' ')}`);
    assert.strictEqual(sb.act({ type: 'clock', op: 'set', value: 'nope' }).ok, false);
    sb.act({ type: 'clock', op: 'set', value: '8:00' });
    sb.act({ type: 'clock', op: 'start' });
    await sleep(1100);
    sb.act({ type: 'clock', op: 'stop' });
    assert.strictEqual(sb.display().clock, '7:58');
    sb.act({ type: 'clock', op: 'adjust', seconds: 2 });
    assert.strictEqual(sb.display().clock, '8:00');
    sb.dispose();
  });

  await test('config normalizing clamps and fills in', () => {
    const c = normalize({ port: 'x', source: { intervalMs: 5 }, layout: { position: 'sideways', scale: 999 }, teams: { home: { color: 'red' } }, manual: { homeScore: '-4' } });
    assert.strictEqual(c.port, 18120);
    assert.strictEqual(c.source.intervalMs, 100);
    assert.strictEqual(c.layout.position, 'bottom');
    assert.strictEqual(c.layout.scale, 150);
    assert.strictEqual(c.teams.home.color, '#9038a6');
    assert.strictEqual(c.manual.homeScore, 4, 'the minus sign is OCR-style noise');
    assert.ok(/^[0-9a-f]{24}$/.test(c.key));
    assert.strictEqual(normalize({ key: c.key }).key, c.key);
  });

  await test('data source: polls HTTP, reports errors, recovers', async () => {
    let home = 20;
    let up = true;
    const server = http.createServer((req, res) => {
      if (!up) { res.destroy(); return; }
      res.writeHead(200, { 'Content-Type': 'text/xml; charset=utf-8' });
      res.end(`<data><result name="Home Score" result="${home}" result_state="Success"/></data>`);
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const src = new DataSource();
    const got = [];
    const states = [];
    src.on('data', (d) => got.push(d.fields['Home Score'].value));
    src.on('status', (s) => states.push(s.state));
    src.configure({ enabled: true, url: `http://127.0.0.1:${server.address().port}/xml`, intervalMs: 100 });
    await sleep(350);
    home = 22;
    await sleep(300);
    assert.ok(got.includes('20') && got.includes('22'), `got ${got.join(',')}`);
    assert.strictEqual(src.status.state, 'ok');
    up = false;
    await sleep(300);
    assert.strictEqual(src.status.state, 'error');
    up = true;
    await sleep(1600);
    assert.strictEqual(src.status.state, 'ok', `states ${states.join(' > ')}`);
    src.configure({ enabled: true, url: 'http://127.0.0.1:1/xml', intervalMs: 100 });
    await sleep(300);
    assert.ok(/ScoreSight running/.test(src.status.error), src.status.error);
    src.configure({ enabled: false, url: '' });
    assert.strictEqual(src.status.state, 'off');
    server.close();
  });

  await test('data source: reads a file another app keeps rewriting', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'sb-'));
    const file = path.join(dir, 'score.xml');
    fs.writeFileSync(file, '<data><result name="Away Score" result="5" result_state="Success"/></data>');
    const src = new DataSource();
    const got = [];
    src.on('data', (d) => got.push(d.fields['Away Score'].value));
    src.configure({ enabled: true, url: file, intervalMs: 100 });
    await sleep(250);
    fs.writeFileSync(file, '<data><result name="Away Score" result="7" result_state="Success"/></data>');
    await sleep(300);
    assert.deepStrictEqual(got, ['5', '7'], 'unchanged file is not re-read');
    src.configure({ enabled: false });
    fs.rmSync(dir, { recursive: true, force: true });
  });

  console.log(results.join('\n'));
  console.log(failures ? `${failures} failure(s)` : 'all passed');
  process.exit(failures ? 1 : 0);
})();
