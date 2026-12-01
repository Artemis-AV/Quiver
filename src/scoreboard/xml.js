'use strict';

// Reading scoreboard data feeds: a small XML parser, plus flattening of XML
// and JSON documents into named fields.
//
// ScoreSight's feed (http://localhost:18099/xml) looks like
//   <data><result name="Home Score" result="33" result_state="SameNoChange" x=.. /></data>
// and becomes { "Home Score": { value: "33", state: "SameNoChange" }, ... }.
// Other XML becomes path-named fields ("scoreboard/home/score",
// "scoreboard/clock@running"), and any element with a name or id attribute
// also gets a field under that name, so most "list of fields" feeds map by name.

const ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" };

function decodeEntities(s) {
  if (s.indexOf('&') < 0) return s;
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e) => {
    if (e[0] === '#') {
      const code = e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      return Number.isFinite(code) && code > 0 && code < 0x110000 ? String.fromCodePoint(code) : m;
    }
    return ENTITIES[e] !== undefined ? ENTITIES[e] : m;
  });
}

const NAME = /[A-Za-z_:][-A-Za-z0-9_:.]*/y;
const ATTR = /\s*([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*("([^"]*)"|'([^']*)')/y;

// Parses a document into { name, attrs, children, text }. Throws on malformed input.
function parseXml(input) {
  const src = String(input).replace(/^﻿/, '');
  const root = { name: '#document', attrs: {}, children: [], text: '' };
  const stack = [root];
  let i = 0;
  const top = () => stack[stack.length - 1];
  const fail = (why) => { throw new Error(`${why} at character ${i}`); };

  while (i < src.length) {
    const lt = src.indexOf('<', i);
    const textEnd = lt < 0 ? src.length : lt;
    if (textEnd > i) {
      const text = src.slice(i, textEnd);
      if (stack.length > 1) top().text += decodeEntities(text);
      else if (text.trim()) fail('text outside the root element');
    }
    if (lt < 0) break;
    i = lt;
    if (src.startsWith('<!--', i)) {
      const end = src.indexOf('-->', i + 4);
      if (end < 0) fail('unclosed comment');
      i = end + 3;
    } else if (src.startsWith('<![CDATA[', i)) {
      const end = src.indexOf(']]>', i + 9);
      if (end < 0) fail('unclosed CDATA');
      top().text += src.slice(i + 9, end);
      i = end + 3;
    } else if (src.startsWith('<?', i)) {
      const end = src.indexOf('?>', i + 2);
      if (end < 0) fail('unclosed processing instruction');
      i = end + 2;
    } else if (src.startsWith('<!', i)) {
      // DOCTYPE and friends: skip, including an internal subset in [ ... ]
      let depth = 0;
      let j = i + 2;
      for (; j < src.length; j++) {
        if (src[j] === '[') depth++;
        else if (src[j] === ']') depth--;
        else if (src[j] === '>' && depth <= 0) break;
      }
      if (j >= src.length) fail('unclosed declaration');
      i = j + 1;
    } else if (src[i + 1] === '/') {
      NAME.lastIndex = i + 2;
      const m = NAME.exec(src);
      if (!m) fail('bad closing tag');
      const gt = src.indexOf('>', NAME.lastIndex);
      if (gt < 0) fail('unclosed closing tag');
      if (stack.length < 2 || top().name !== m[0]) fail(`unexpected </${m[0]}>`);
      stack.pop();
      i = gt + 1;
    } else {
      NAME.lastIndex = i + 1;
      const m = NAME.exec(src);
      if (!m) fail('bad tag');
      const el = { name: m[0], attrs: {}, children: [], text: '' };
      let j = NAME.lastIndex;
      for (;;) {
        ATTR.lastIndex = j;
        const a = ATTR.exec(src);
        if (!a) break;
        el.attrs[a[1]] = decodeEntities(a[3] !== undefined ? a[3] : a[4]);
        j = ATTR.lastIndex;
      }
      while (j < src.length && /\s/.test(src[j])) j++;
      if (src.startsWith('/>', j)) {
        top().children.push(el);
        i = j + 2;
      } else if (src[j] === '>') {
        top().children.push(el);
        stack.push(el);
        i = j + 1;
      } else {
        fail(`bad attributes in <${el.name}>`);
      }
      if (stack.length > 64) fail('nested too deeply');
    }
  }
  if (stack.length > 1) throw new Error(`unclosed <${top().name}>`);
  const elements = root.children;
  if (elements.length !== 1) throw new Error(elements.length ? 'more than one root element' : 'no root element');
  return elements[0];
}

const NAME_ATTRS = ['name', 'id', 'key', 'field', 'label'];
const VALUE_ATTRS = ['result', 'value', 'text', 'val'];

// ScoreSight: <data><result name=".." result=".." result_state=".."/>...</data>
function isScoreSight(el) {
  return el.children.length > 0 && el.children.every((c) => c.name === 'result' && 'name' in c.attrs && 'result' in c.attrs);
}

function flattenXml(root) {
  const fields = {};
  const set = (key, value, state) => {
    if (!key || key in fields) return;
    fields[key] = state ? { value, state } : { value };
  };
  if (isScoreSight(root)) {
    for (const r of root.children) set(r.attrs.name, r.attrs.result, r.attrs.result_state || '');
    return { format: 'scoresight', fields };
  }
  const walk = (el, pathName) => {
    const text = el.text.trim();
    if (!el.children.length) set(pathName, text);
    for (const [k, v] of Object.entries(el.attrs)) set(`${pathName}@${k}`, v);
    const nameAttr = NAME_ATTRS.find((a) => typeof el.attrs[a] === 'string' && el.attrs[a].trim());
    if (nameAttr) {
      const valueAttr = VALUE_ATTRS.find((a) => a in el.attrs);
      const state = el.attrs.state || el.attrs.result_state || '';
      if (valueAttr) set(el.attrs[nameAttr].trim(), el.attrs[valueAttr], state);
      else if (!el.children.length) set(el.attrs[nameAttr].trim(), text, state);
    }
    const counts = {};
    for (const c of el.children) counts[c.name] = (counts[c.name] || 0) + 1;
    const seen = {};
    for (const c of el.children) {
      const n = (seen[c.name] = (seen[c.name] || 0) + 1);
      walk(c, `${pathName}/${c.name}${counts[c.name] > 1 ? `[${n}]` : ''}`);
    }
  };
  walk(root, root.name);
  return { format: 'xml', fields };
}

// ScoreSight's /json is [{ name, text, state }]; other JSON is flattened by path.
function flattenJson(data) {
  const fields = {};
  const set = (key, value, state) => {
    if (!key || key in fields) return;
    fields[key] = state ? { value: String(value), state } : { value: String(value) };
  };
  if (Array.isArray(data) && data.length && data.every((d) => d && typeof d === 'object' && 'name' in d && ('text' in d || 'value' in d))) {
    for (const d of data) set(String(d.name), d.text !== undefined ? d.text : d.value, d.state || '');
    return { format: Array.isArray(data) && data.some((d) => 'rect' in d) ? 'scoresight' : 'json', fields };
  }
  const walk = (v, p) => {
    if (v === null || typeof v !== 'object') {
      set(p, v === null ? '' : v);
      return;
    }
    if (Array.isArray(v)) v.forEach((x, i) => walk(x, p ? `${p}[${i + 1}]` : `[${i + 1}]`));
    else for (const [k, x] of Object.entries(v)) walk(x, p ? `${p}.${k}` : k);
  };
  walk(data, '');
  return { format: 'json', fields };
}

// Parse a feed body of either kind.
function parseFeed(body, contentType = '') {
  const text = Buffer.isBuffer(body) ? body.toString('utf8') : String(body);
  const trimmed = text.trim();
  if (!trimmed) throw new Error('the feed is empty');
  if (/json/i.test(contentType) || trimmed[0] === '[' || trimmed[0] === '{') return flattenJson(JSON.parse(trimmed));
  return flattenXml(parseXml(trimmed));
}

module.exports = { parseXml, flattenXml, flattenJson, parseFeed, decodeEntities };
