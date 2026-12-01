'use strict';

// Locating the bundled ffmpeg and building the encoder command line for RTMP
// (FLV on stdout) and SRT (MPEG-TS on fd 3). With both on, one encode feeds
// both through ffmpeg's tee muxer.

const fs = require('fs');
const path = require('path');

function isExecutable(p) {
  try {
    fs.accessSync(p, fs.constants.X_OK);
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

function findFfmpeg(preferred) {
  const candidates = [];
  if (preferred) candidates.push(preferred);
  if (process.resourcesPath) candidates.push(path.join(process.resourcesPath, 'bin', 'ffmpeg'));
  candidates.push(path.join(__dirname, '..', 'vendor', 'ffmpeg', `${process.platform}-${process.arch}`, 'ffmpeg'));
  candidates.push('/opt/homebrew/bin/ffmpeg', '/usr/local/bin/ffmpeg', '/usr/bin/ffmpeg');
  return candidates.find(isExecutable) || null;
}

// Hardware H.264 on macOS (VideoToolbox), with x264 as the fallback.
function encoderOrder() {
  return process.platform === 'darwin' ? ['h264_videotoolbox', 'libx264'] : ['libx264'];
}

// ~0.1 bit per pixel: 1080p30 ≈ 6 Mbps, 720p30 ≈ 2.8 Mbps, 4K60 capped at 50 Mbps.
function autoBitrateKbps(width, height, fpsN, fpsD) {
  const kbps = (width * height * (fpsN / fpsD) * 0.1) / 1000;
  return Math.max(1500, Math.min(50000, Math.round(kbps / 100) * 100));
}

function normalizeColor(input) {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(input || '').trim());
  return m ? `0x${m[1].toLowerCase()}` : '0x000000';
}

// MPEG-TS for SRT: PCR leads the timestamps by 0.2 s instead of ffmpeg's 0.7 s
// default, and every packet is flushed to the pipe as soon as it's muxed.
const TS_OPTIONS = { max_delay: '200000', flush_packets: '1' };

function outputArgs(flv, ts) {
  if (flv && ts) {
    const tsOpts = Object.entries(TS_OPTIONS).map(([k, v]) => `${k}=${v}`).join(':');
    return [
      // FLV wants codec headers out of band; the TS muxer puts them back in band itself.
      '-flags:v', '+global_header', '-flags:a', '+global_header',
      '-f', 'tee', `[f=flv:flvflags=no_duration_filesize]pipe:1|[f=mpegts:${tsOpts}]pipe:3`,
    ];
  }
  if (ts) return ['-f', 'mpegts', '-max_delay', TS_OPTIONS.max_delay, '-flush_packets', TS_OPTIONS.flush_packets, 'pipe:3'];
  return ['-f', 'flv', '-flvflags', 'no_duration_filesize', 'pipe:1'];
}

function buildArgs({ encoder, width, height, fpsN, fpsD, background, bitrateKbps, flv = true, ts = false }) {
  const fps = `${fpsN}/${fpsD}`;
  // SRT receivers can only start decoding at a keyframe, so send one every second
  // when SRT is on; RTMP players start from the server's GOP cache instead.
  const gop = String(Math.max(1, Math.round((fpsN / fpsD) * (ts ? 1 : 2))));
  const kbps = Math.round(bitrateKbps);
  const video = encoder === 'h264_videotoolbox'
    ? ['-c:v', 'h264_videotoolbox', '-realtime', '1', '-allow_sw', '1', '-profile:v', 'high',
      '-b:v', `${kbps}k`, '-g', gop, '-bf', '0']
    : ['-c:v', 'libx264', '-preset', 'veryfast', '-tune', 'zerolatency', '-profile:v', 'high',
      '-b:v', `${kbps}k`, '-maxrate', `${kbps}k`, '-bufsize', `${kbps * 2}k`,
      '-g', gop, '-keyint_min', gop, '-sc_threshold', '0', '-bf', '0'];
  return [
    '-hide_banner', '-loglevel', 'error', '-nostats',
    // the page, as straight-alpha BGRA frames timestamped on arrival
    '-f', 'rawvideo', '-pix_fmt', 'bgra', '-video_size', `${width}x${height}`, '-framerate', fps,
    '-use_wallclock_as_timestamps', '1', '-thread_queue_size', '32', '-i', 'pipe:0',
    // silent stereo audio: many RTMP players and SRT decoders expect an audio track
    '-f', 'lavfi', '-i', 'anullsrc=channel_layout=stereo:sample_rate=48000',
    // H.264 has no alpha: composite over the chosen background color
    '-filter_complex',
    `[0:v]setpts=PTS-STARTPTS[fg];color=c=${normalizeColor(background)}:s=${width}x${height}:r=${fps}[bg];`
      + `[bg][fg]overlay=format=auto:shortest=0:eof_action=repeat,fps=${fps},format=yuv420p[v]`,
    '-map', '[v]', '-map', '1:a',
    ...video,
    '-c:a', 'aac', '-b:a', '128k', '-ar', '48000', '-ac', '2',
    ...outputArgs(flv, ts),
  ];
}

module.exports = { findFfmpeg, encoderOrder, autoBitrateKbps, buildArgs, normalizeColor };
