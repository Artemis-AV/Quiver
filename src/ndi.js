'use strict';

// Locating and binding the NDI runtime (libndi) through koffi, a C FFI.
// Nothing is compiled: we load whichever libndi the user has installed.

const fs = require('fs');
const os = require('os');
const path = require('path');

const LIB_NAME = process.platform === 'darwin' ? 'libndi.dylib'
  : process.platform === 'win32' ? 'Processing.NDI.Lib.x64.dll'
    : 'libndi.so';

// Where an NDI runtime usually lives. Order matters: the official runtime first,
// then SDKs, then the copy that ships inside the NDI Tools apps.
function candidatePaths(preferred) {
  const list = [];
  if (preferred) list.push(preferred);
  for (const env of ['NDI_RUNTIME_DIR_V6', 'NDI_RUNTIME_DIR_V5']) {
    if (process.env[env]) list.push(path.join(process.env[env], LIB_NAME));
  }
  if (process.platform === 'darwin') {
    if (process.resourcesPath) list.push(path.join(process.resourcesPath, '..', 'Frameworks', 'libndi.dylib'));
    list.push(
      path.join(os.homedir(), 'Library', 'Application Support', 'Overlay Studio', 'libndi.dylib'),
      path.join(os.homedir(), 'Library', 'Application Support', 'Overlay Relay', 'libndi.dylib'), // before the rename
      '/usr/local/lib/libndi.dylib',
      '/usr/local/lib/libndi.6.dylib',
      '/usr/local/lib/libndi.5.dylib',
      '/opt/homebrew/lib/libndi.dylib',
      '/Library/NDI SDK for Apple/lib/macOS/libndi.dylib',
      '/Library/NDI 6 SDK for Apple/lib/macOS/libndi.dylib',
      '/Library/NDI Advanced SDK for Apple/lib/macOS/libndi_advanced.dylib',
    );
    for (const app of findNdiApps()) {
      const fw = path.join(app, 'Contents', 'Frameworks');
      list.push(path.join(fw, 'libndi.dylib'), path.join(fw, 'libndi_advanced.dylib'));
    }
  } else if (process.platform === 'linux') {
    list.push('/usr/lib/libndi.so', '/usr/local/lib/libndi.so', '/usr/lib/x86_64-linux-gnu/libndi.so',
      '/usr/lib/aarch64-linux-gnu/libndi.so', '/usr/local/lib/libndi.so.6', '/usr/lib/libndi.so.6');
  }
  return [...new Set(list.filter(Boolean))];
}

// NDI Tools for Mac installs apps such as "NDI Video Monitor.app" that carry libndi.
function findNdiApps() {
  const apps = [];
  const roots = ['/Applications', path.join(os.homedir(), 'Applications')];
  for (const root of roots) {
    let entries = [];
    try { entries = fs.readdirSync(root); } catch { continue; }
    for (const entry of entries) {
      if (!/^ndi/i.test(entry)) continue;
      const full = path.join(root, entry);
      if (entry.endsWith('.app')) { apps.push(full); continue; }
      // e.g. /Applications/NDI Tools/NDI Video Monitor.app
      let inner = [];
      try { inner = fs.readdirSync(full); } catch { continue; }
      for (const sub of inner) if (sub.endsWith('.app')) apps.push(path.join(full, sub));
    }
  }
  return apps;
}

function findLibrary(preferred) {
  for (const p of candidatePaths(preferred)) {
    try {
      if (fs.statSync(p).isFile()) return p;
    } catch { /* keep looking */ }
  }
  return null;
}

// ---- koffi bindings -------------------------------------------------------

let koffi = null;
let types = null;
const loaded = new Map();

function defineTypes() {
  if (types) return types;
  koffi = require('koffi');
  types = {
    SendCreate: koffi.struct('NDIlib_send_create_t', {
      p_ndi_name: 'const char *',
      p_groups: 'const char *',
      clock_video: 'bool',
      clock_audio: 'bool',
    }),
    VideoFrame: koffi.struct('NDIlib_video_frame_v2_t', {
      xres: 'int',
      yres: 'int',
      FourCC: 'uint32_t',
      frame_rate_N: 'int',
      frame_rate_D: 'int',
      picture_aspect_ratio: 'float',
      frame_format_type: 'int',
      timecode: 'int64_t',
      p_data: 'const uint8_t *',
      line_stride_in_bytes: 'int',
      p_metadata: 'const char *',
      timestamp: 'int64_t',
    }),
    Tally: koffi.struct('NDIlib_tally_t', {
      on_program: 'bool',
      on_preview: 'bool',
    }),
  };
  return types;
}

function bind(libPath) {
  if (loaded.has(libPath)) return loaded.get(libPath);
  defineTypes();
  const lib = koffi.load(libPath);
  const api = {
    path: libPath,
    version: lib.func('const char *NDIlib_version(void)'),
    isSupportedCPU: lib.func('bool NDIlib_is_supported_CPU(void)'),
    initialize: lib.func('bool NDIlib_initialize(void)'),
    destroy: lib.func('void NDIlib_destroy(void)'),
    sendCreate: lib.func('void *NDIlib_send_create(const NDIlib_send_create_t *p_create_settings)'),
    sendDestroy: lib.func('void NDIlib_send_destroy(void *p_instance)'),
    sendVideo: lib.func('void NDIlib_send_send_video_v2(void *p_instance, const NDIlib_video_frame_v2_t *p_video_data)'),
    getConnections: lib.func('int NDIlib_send_get_no_connections(void *p_instance, uint32_t timeout_in_ms)'),
    getTally: lib.func('bool NDIlib_send_get_tally(void *p_instance, _Out_ NDIlib_tally_t *p_tally, uint32_t timeout_in_ms)'),
  };
  loaded.set(libPath, api);
  return api;
}

// Quick check used by the UI: can we load it, and what version is it?
function probe(preferred) {
  const libPath = findLibrary(preferred);
  if (!libPath) return { ok: false, path: null, error: 'not-found' };
  try {
    const api = bind(libPath);
    return { ok: true, path: libPath, version: cleanVersion(api.version()), cpu: api.isSupportedCPU() };
  } catch (err) {
    return { ok: false, path: libPath, error: String(err && err.message || err) };
  }
}

// "NDI SDK APPLE 14:40:05 Dec  3 2024 6.1.1.0" -> "6.1.1"
function cleanVersion(raw) {
  const m = /(\d+\.\d+\.\d+)(?:\.\d+)?\s*$/.exec(String(raw || ''));
  return m ? m[1] : String(raw || '').trim();
}

const FOURCC_BGRA = (0x42) | (0x47 << 8) | (0x52 << 16) | (0x41 << 24); // 'B','G','R','A'
const FRAME_PROGRESSIVE = 1;
const TIMECODE_SYNTHESIZE = 9223372036854775807n; // INT64_MAX: let NDI fill in the timecode

module.exports = {
  findLibrary, candidatePaths, bind, probe, cleanVersion,
  FOURCC_BGRA: FOURCC_BGRA >>> 0, FRAME_PROGRESSIVE, TIMECODE_SYNTHESIZE,
};
