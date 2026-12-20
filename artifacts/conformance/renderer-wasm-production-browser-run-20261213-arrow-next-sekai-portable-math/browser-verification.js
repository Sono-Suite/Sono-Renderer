// src/lib/renderer/offline-audio.ts
var EXPORT_AUDIO_RATE = 48e3;
function pcmClip(buffer) {
  return { sampleRate: buffer.sampleRate, channels: Array.from({ length: buffer.numberOfChannels }, (_, index) => buffer.getChannelData(index)) };
}
function buildAudioPlan(frames, clips, volume, bgm, bgmOffset = 0, bgmVolume = 1) {
  const candidates = [];
  const stops = /* @__PURE__ */ new Map();
  const addStop = (id, time) => stops.set(id, [...stops.get(id) ?? [], time]);
  for (const frame of frames) {
    for (const event of frame.events) {
      if (event.type === "play") candidates.push({ clipId: event.clip_id, start: event.requested_at, distance: event.minimum_distance, loop: false });
      else if (event.type === "startLoop") candidates.push({ clipId: event.clip_id, start: event.requested_at, distance: 0, loop: true, instance: event.instance_id });
      else addStop(event.instance_id, event.requested_at);
    }
    for (const event of frame.scheduled) candidates.push({ clipId: event.clip_id, start: event.time, distance: event.minimum_distance, loop: false });
    for (const event of frame.loop_starts) candidates.push({ clipId: event.clip_id, start: event.start_time, distance: 0, loop: true, instance: event.instance_id });
    for (const event of frame.loop_stops) addStop(event.instance_id, event.end_time);
  }
  const voices = [];
  const last = /* @__PURE__ */ new Map();
  candidates.sort((a, b) => a.start - b.start);
  for (const event of candidates) {
    const clip = clips.get(event.clipId);
    if (!clip || !Number.isFinite(event.start) || !Number.isFinite(event.distance) || clip.channels.length === 0) continue;
    if (!event.loop && event.start - (last.get(clip) ?? -Infinity) < Math.max(0, event.distance)) continue;
    last.set(clip, event.start);
    const duration = clip.channels[0].length / clip.sampleRate;
    const end = event.loop ? Math.min(...(stops.get(event.instance) ?? []).filter((time) => time >= event.start), Infinity) : event.start + duration;
    voices.push({ clip, start: event.start, end, loop: event.loop, gain: volume });
  }
  if (bgm) voices.push({ clip: bgm, start: -bgmOffset, end: bgm.channels[0].length / bgm.sampleRate - bgmOffset, loop: false, gain: bgmVolume });
  return voices;
}
function mixAudioBlock(voices, watchStart, sampleStart, count) {
  const output = new Float32Array(count * 2);
  const blockStart = watchStart + sampleStart / EXPORT_AUDIO_RATE;
  const blockEnd = blockStart + count / EXPORT_AUDIO_RATE;
  for (const voice of voices) {
    if (voice.end <= blockStart || voice.start >= blockEnd || voice.gain === 0) continue;
    const length = voice.clip.channels[0].length;
    if (length === 0) continue;
    for (let index = 0; index < count; index++) {
      const time = watchStart + (sampleStart + index) / EXPORT_AUDIO_RATE;
      if (time < voice.start || time >= voice.end) continue;
      let position = (time - voice.start) * voice.clip.sampleRate;
      if (voice.loop) position %= length;
      const left = Math.floor(position);
      if (left < 0 || left >= length) continue;
      const right = voice.loop ? (left + 1) % length : Math.min(left + 1, length - 1);
      const fraction = position - left;
      for (let channel = 0; channel < 2; channel++) {
        const samples = voice.clip.channels[Math.min(channel, voice.clip.channels.length - 1)];
        output[index * 2 + channel] += (samples[left] * (1 - fraction) + samples[right] * fraction) * voice.gain;
      }
    }
  }
  for (let index = 0; index < output.length; index++) output[index] = Math.max(-1, Math.min(1, output[index]));
  return output;
}

// src/lib/renderer/webm.ts
var utf8 = new TextEncoder();
function opusPacketSamples(bytes) {
  if (!bytes.length) throw new Error("Opus encoder returned an empty packet.");
  const configuration = bytes[0] >> 3;
  const frameSamples = configuration >= 16 ? 120 * 2 ** (configuration & 3) : configuration >= 12 ? 480 * 2 ** (configuration & 1) : [480, 960, 1920, 2880][configuration & 3];
  const code = bytes[0] & 3;
  if (code === 3 && bytes.length < 2) throw new Error("Truncated Opus frame-count header.");
  const frames = code === 0 ? 1 : code === 3 ? bytes[1] & 63 : 2;
  const samples = frames * frameSamples;
  if (frames === 0 || samples > 5760) throw new Error("Invalid Opus packet duration.");
  return samples;
}
function join(parts) {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}
function uint(value) {
  if (!Number.isSafeInteger(value) || value < 0) throw new Error("Invalid EBML unsigned integer.");
  const bytes = [];
  do {
    bytes.unshift(value % 256);
    value = Math.floor(value / 256);
  } while (value);
  return new Uint8Array(bytes);
}
function size(value) {
  for (let length = 1; length <= 8; length++) {
    if (value < 2 ** (7 * length) - 1) {
      const out = new Uint8Array(length);
      for (let i = length - 1; i >= 0; i--) {
        out[i] = value % 256;
        value = Math.floor(value / 256);
      }
      out[0] |= 1 << 8 - length;
      return out;
    }
  }
  throw new Error("WebM element is too large.");
}
function el(id, data) {
  const body = Array.isArray(data) ? join(data) : data;
  return join([uint(id), size(body.length), body]);
}
var number = (id, value) => el(id, uint(value));
var string = (id, value) => el(id, utf8.encode(value));
function float(id, value) {
  const buffer = new ArrayBuffer(8);
  new DataView(buffer).setFloat64(0, value);
  return el(id, new Uint8Array(buffer));
}
function videoColour(space) {
  if (!space) return new Uint8Array();
  const values = [];
  const matrix = { rgb: 0, bt709: 1, bt470bg: 5, smpte170m: 6, "bt2020-ncl": 9 };
  const primaries = { bt709: 1, bt470bg: 5, smpte170m: 6, bt2020: 9 };
  const transfer = { bt709: 1, smpte170m: 6, linear: 8, "iec61966-2-1": 13, "smpte2084": 16, "arib-std-b67": 18 };
  if (space.matrix && space.matrix in matrix) values.push(number(21937, matrix[space.matrix]));
  if (space.primaries && space.primaries in primaries) values.push(number(21947, primaries[space.primaries]));
  if (space.transfer && space.transfer in transfer) values.push(number(21946, transfer[space.transfer]));
  if (typeof space.fullRange === "boolean") values.push(number(21945, space.fullRange ? 2 : 1));
  return values.length ? el(21936, values) : new Uint8Array();
}
var WebMMuxer = class {
  videoSpace;
  setVideoConfig(config) {
    this.videoSpace = config.colorSpace;
  }
  packets = [];
  totalBytes = 0;
  opusHead;
  audioSamples = 0;
  options;
  constructor(options) {
    this.options = options;
  }
  add(track, chunk, description) {
    if (!Number.isFinite(chunk.timestamp) || track === 1 && chunk.timestamp < 0) throw new Error("Invalid encoded timestamp.");
    this.totalBytes += chunk.byteLength;
    if (this.totalBytes > (this.options.maxBytes ?? 512 * 1024 * 1024)) throw new Error("Encoded export exceeds the 512 MiB memory limit. Reduce duration, resolution, or bitrate.");
    const bytes = new Uint8Array(chunk.byteLength);
    chunk.copyTo(bytes);
    let timestamp = chunk.timestamp, duration = chunk.duration ?? 0;
    if (track === 2) {
      const samples = opusPacketSamples(bytes);
      timestamp = Math.round(this.audioSamples * 1e6 / 48e3);
      this.audioSamples += samples;
      duration = Math.round(this.audioSamples * 1e6 / 48e3) - timestamp;
    }
    this.packets.push({ track, timestamp, duration, key: chunk.type === "key" || track === 2, bytes });
    if (track === 2 && description) {
      this.opusHead = ArrayBuffer.isView(description) ? new Uint8Array(description.buffer, description.byteOffset, description.byteLength).slice() : new Uint8Array(description).slice();
    }
  }
  finish() {
    const o = this.options;
    if (!this.packets.some((p) => p.track === 1)) throw new Error("Video encoder produced no frames.");
    if (o.audio && !this.packets.some((p) => p.track === 2)) throw new Error("Audio encoder produced no packets.");
    const header = el(440786851, [number(17030, 1), number(17143, 1), number(17138, 4), number(17139, 8), string(17026, "webm"), number(17031, 4), number(17029, 2)]);
    const info = el(357149030, [number(2807729, 1e3), string(19840, "Sono-Renderer Web"), string(22337, "Sono-Renderer Web"), float(17545, o.durationUs)]);
    const tracks = [el(174, [number(215, 1), number(29637, 1), number(131, 1), number(2352003, Math.round(1e9 / o.fps)), string(134, o.codec), el(224, [number(176, o.width), number(186, o.height), videoColour(this.videoSpace)])])];
    let preSkip = 0;
    if (o.audio) {
      const head = this.opusHead;
      if (!head || head.length < 19 || new TextDecoder().decode(head.subarray(0, 8)) !== "OpusHead" || head[9] !== 2 || head[18] !== 0) throw new Error("The Opus encoder supplied no supported stereo identification header; exact audio timing cannot be guaranteed.");
      preSkip = head.length >= 12 ? head[10] | head[11] << 8 : 0;
      tracks.push(el(174, [number(215, 2), number(29637, 2), number(131, 2), string(134, "A_OPUS"), el(25506, head), number(22186, Math.round(preSkip * 1e9 / 48e3)), number(22203, 8e7), el(225, [float(181, 48e3), number(159, 2)])]));
    }
    const parts = [info, el(374648427, tracks)];
    this.packets.sort((a, b) => a.timestamp - b.timestamp || a.track - b.track);
    let lastAudio;
    for (const packet of this.packets) if (packet.track === 2) lastAudio = packet;
    let segmentBytes = parts.reduce((sum, part) => sum + part.byteLength, 0);
    for (const packet of this.packets) {
      const block = join([new Uint8Array([128 | packet.track, 0, 0, packet.key ? 128 : 0]), packet.bytes]);
      let content = el(163, block);
      if (packet === lastAudio) {
        const wantedSamples = o.audioSampleFrames ?? Math.ceil(o.durationUs * 48e3 / 1e6 - 1e-8);
        const paddingSamples = this.audioSamples - preSkip - wantedSamples;
        if (paddingSamples < 0) throw new Error("Opus output is shorter than the requested PCM interval.");
        const padding = Math.round(paddingSamples * 1e9 / 48e3);
        if (padding > 0) {
          block[3] = 0;
          let signedPadding = uint(padding);
          if (signedPadding[0] & 128) signedPadding = join([new Uint8Array([0]), signedPadding]);
          content = el(160, [el(161, block), el(30114, signedPadding)]);
        }
      }
      const cluster = el(524531317, [number(231, Math.round(packet.timestamp)), content]);
      parts.push(cluster);
      segmentBytes += cluster.byteLength;
    }
    const blob = new Blob([header, uint(408125543), size(segmentBytes), ...parts], { type: "video/webm" });
    this.packets = [];
    return blob;
  }
};

// src/lib/renderer/offline-export.ts
function exportTimeline(start, end, fps, leadIn = 0) {
  if (!Number.isFinite(start) || !Number.isFinite(end) || start < 0 || end <= start || end - start > 600) throw new Error("Choose a finite export interval of up to 600 seconds.");
  if (!Number.isInteger(fps) || fps < 1 || fps > 240) throw new Error("Export FPS must be an integer from 1 to 240.");
  const firstFrame = Math.ceil(start * fps - 1e-8);
  const endFrame = Math.ceil(end * fps - 1e-8);
  const count = endFrame - firstFrame;
  if (!Number.isFinite(leadIn) || leadIn < 0 || leadIn > 30) throw new Error("Lead-in must be between 0 and 30 seconds.");
  const leadFrames = Math.ceil(leadIn * fps - 1e-8);
  if (count < 1 || count > 12e4 || endFrame > 1e6) throw new Error("The selected export frame range exceeds the browser limit.");
  if (count + leadFrames > 12e4) throw new Error("Lead-in plus output exceeds the browser frame limit.");
  return { firstFrame, endFrame, count, leadFrames, outputCount: count + leadFrames, outputDuration: (count + leadFrames) / fps, watchStart: firstFrame / fps, duration: count / fps, timestamp: (index) => Math.round(index * 1e6 / fps) };
}
async function exportOffline(o) {
  if (typeof VideoEncoder === "undefined" || typeof VideoFrame === "undefined") throw new Error("Offline export requires WebCodecs. Choose the explicitly labeled real-time recording fallback in this browser.");
  const timeline = exportTimeline(o.start, o.end, o.fps);
  if (!Number.isInteger(o.width) || !Number.isInteger(o.height) || o.width < 1 || o.height < 1 || o.width > 4096 || o.height > 4096 || o.width * o.height > 16777216) throw new Error("Export resolution exceeds the browser limit.");
  if (!Number.isFinite(o.bitrate) || o.bitrate < 1e5 || o.bitrate > 1e8) throw new Error("Choose a video bitrate between 100 kbps and 100 Mbps.");
  let config;
  for (const codec of ["vp09.00.10.08", "vp8"]) {
    const candidate = { codec, width: o.width, height: o.height, framerate: o.fps, bitrate: o.bitrate, latencyMode: "quality" };
    if ((await VideoEncoder.isConfigSupported(candidate)).supported) {
      config = candidate;
      break;
    }
  }
  if (!config) throw new Error("This browser has no supported VP8/VP9 encoder at the selected resolution.");
  const bindings = await o.client.effectClipBindings();
  const withAudio = !!o.bgm || o.sfxVolume > 0 && bindings.some((binding) => binding.available);
  const audioConfig = { codec: "opus", sampleRate: EXPORT_AUDIO_RATE, numberOfChannels: 2, bitrate: 128e3 };
  if (withAudio && (typeof AudioEncoder === "undefined" || typeof AudioData === "undefined" || !(await AudioEncoder.isConfigSupported(audioConfig)).supported)) throw new Error("Offline audio export requires a browser Opus AudioEncoder. Real-time recording remains available.");
  const audioSampleFrames = Math.ceil(timeline.duration * EXPORT_AUDIO_RATE - 1e-8);
  const muxer = new WebMMuxer({ width: o.width, height: o.height, fps: o.fps, durationUs: timeline.timestamp(timeline.count), codec: config.codec.startsWith("vp09") ? "V_VP9" : "V_VP8", audio: withAudio, audioSampleFrames });
  let failure;
  const check = () => {
    o.signal.throwIfAborted();
    if (failure) throw failure;
  };
  const video = new VideoEncoder({
    output: (chunk) => {
      try {
        muxer.add(1, chunk);
      } catch (error) {
        failure = error;
      }
    },
    error: (error) => {
      failure = error;
    }
  });
  let audio;
  const events = [];
  let eventCount = 0;
  const collect = (frames) => {
    if (!withAudio) return;
    for (const frame of frames) {
      const count = frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length;
      if (count) {
        events.push(frame);
        eventCount += count;
      }
    }
    if (eventCount > 2e5) throw new Error("Watch audio event count exceeds the export memory limit.");
  };
  const warnings = [];
  try {
    video.configure(config);
    await o.client.reset();
    for (let frame = 0; frame < timeline.firstFrame; ) {
      check();
      const target = frame === 0 ? 0 : Math.min(frame + 31, timeline.firstFrame - 1);
      collect(await o.client.evaluateFrame(target, o.fps, o.width, o.height));
      frame = target + 1;
      o.progress(`Preparing Watch timeline: frame ${frame} of ${timeline.firstFrame}\u2026`);
    }
    for (let index = 0; index < timeline.count; index++) {
      check();
      const rendered = await o.render(timeline.firstFrame + index);
      check();
      collect(rendered.audioEvents);
      const frame = new VideoFrame(o.canvas, { timestamp: timeline.timestamp(index), duration: timeline.timestamp(index + 1) - timeline.timestamp(index) });
      try {
        video.encode(frame, { keyFrame: index % Math.max(1, o.fps * 2) === 0 });
      } finally {
        frame.close();
      }
      if (video.encodeQueueSize >= 4) {
        await video.flush();
        check();
      }
      o.progress(`Encoding offline video: frame ${index + 1} of ${timeline.count}\u2026`);
    }
    await video.flush();
    check();
    if (withAudio) {
      const decoder = new OfflineAudioContext(2, 1, EXPORT_AUDIO_RATE);
      let retainedBytes = 0;
      const decode = async (bytes) => {
        check();
        const buffer = await decoder.decodeAudioData(bytes);
        if (buffer.numberOfChannels > 2) throw new Error("Offline audio mixing currently supports mono and stereo sources.");
        const bytesUsed = buffer.length * buffer.numberOfChannels * 4;
        if (retainedBytes + bytesUsed > 128 * 1024 * 1024) throw new Error("Decoded audio exceeds the 128 MiB limit. Use a shorter local music file.");
        retainedBytes += bytesUsed;
        return pcmClip(buffer);
      };
      const byName = /* @__PURE__ */ new Map();
      const clips = /* @__PURE__ */ new Map();
      const requestedIds = new Set(events.flatMap((frame) => [...frame.events.filter((event) => event.type !== "stopLoop").map((event) => event.clip_id), ...frame.scheduled.map((event) => event.clip_id), ...frame.loop_starts.map((event) => event.clip_id)]));
      for (const binding of bindings.filter((binding2) => binding2.available && requestedIds.has(binding2.id))) {
        check();
        try {
          let clip = byName.get(binding.name);
          if (!clip) {
            clip = await decode(await o.client.effectClipBytes(binding.name));
            byName.set(binding.name, clip);
          }
          clips.set(binding.id, clip);
        } catch (error) {
          check();
          warnings.push(`Cannot decode Watch sound ${binding.name}: ${String(error)}`);
        }
      }
      const bgm = o.bgm ? await decode(await o.bgm.arrayBuffer()) : void 0;
      const voices = buildAudioPlan(events, clips, o.sfxVolume, bgm, o.bgmOffset, o.bgmVolume);
      audio = new AudioEncoder({ output: (chunk, metadata) => {
        try {
          muxer.add(2, chunk, metadata?.decoderConfig?.description);
        } catch (error) {
          failure = error;
        }
      }, error: (error) => {
        failure = error;
      } });
      audio.configure(audioConfig);
      const samples = audioSampleFrames;
      for (let sample = 0; sample < samples; sample += 960) {
        check();
        const count = Math.min(960, samples - sample);
        const data = new AudioData({ format: "f32", sampleRate: EXPORT_AUDIO_RATE, numberOfChannels: 2, numberOfFrames: count, timestamp: Math.round(sample * 1e6 / EXPORT_AUDIO_RATE), data: mixAudioBlock(voices, timeline.watchStart, sample, count) });
        try {
          audio.encode(data);
        } finally {
          data.close();
        }
        while (audio.encodeQueueSize >= 16) {
          await new Promise((resolve) => setTimeout(resolve, 0));
          check();
        }
        o.progress(`Mixing offline audio: ${Math.min(samples, sample + count)} of ${samples} samples\u2026`);
      }
      await audio.flush();
      check();
    }
    return { blob: muxer.finish(), warnings, frames: timeline.count, duration: timeline.duration, codec: config.codec, audio: withAudio };
  } finally {
    if (video.state !== "closed") video.close();
    if (audio && audio.state !== "closed") audio.close();
  }
}

// tests/browser-renderer.ts
async function run() {
  const config = await fetch("/__test__/config").then((response) => response.json());
  const worker = new Worker(config.worker, { type: "module" });
  let nextId = 1;
  const pending = /* @__PURE__ */ new Map();
  worker.onmessage = ({ data }) => {
    if (data.progress) return;
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if (data.ok) request.resolve(data.result);
    else request.reject(new Error(data.error));
  };
  const rpc = (type, payload = {}, transfer = []) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, type, ...payload }, transfer);
  });
  const canvas = document.createElement("canvas");
  const base64 = (blob) => new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result.split(",")[1]);
    reader.onerror = reject;
    reader.readAsDataURL(blob);
  });
  document.body.append(canvas);
  const render = async (frameIndex, backend = "cpu", width = 320, height = 180) => {
    const frame = await rpc("render_frame", { frameIndex, fps: 60, width, height, backend });
    const presentationStarted = performance.now();
    if (canvas.width !== frame.width) canvas.width = frame.width;
    if (canvas.height !== frame.height) canvas.height = frame.height;
    const context = canvas.getContext("2d");
    if (frame.bitmap) {
      context.drawImage(frame.bitmap, 0, 0);
      frame.bitmap.close();
    } else {
      const rgb = new Uint8Array(frame.rgb);
      const rgba = new Uint8ClampedArray(width * height * 4);
      for (let index = 0; index < width * height; index++) {
        rgba.set(rgb.subarray(index * 3, index * 3 + 3), index * 4);
        rgba[index * 4 + 3] = 255;
      }
      context.putImageData(new ImageData(rgba, width, height), 0, 0);
    }
    if (frame.timings) frame.timings.presentationMs = performance.now() - presentationStarted;
    return frame;
  };
  const metrics = (a, b) => {
    let pixelMismatchCount = 0, maximumChannelError = 0, absoluteError = 0, pixelsOverTwo = 0;
    for (let pixel = 0; pixel < a.length / 4; pixel++) {
      let maximum = 0;
      for (let channel = 0; channel < 3; channel++) {
        const error = Math.abs(a[pixel * 4 + channel] - b[pixel * 4 + channel]);
        maximum = Math.max(maximum, error);
        absoluteError += error;
      }
      if (maximum) pixelMismatchCount++;
      if (maximum > 2) pixelsOverTwo++;
      maximumChannelError = Math.max(maximumChannelError, maximum);
    }
    return { pixelMismatchCount, maximumChannelError, meanAbsoluteError: absoluteError / (a.length / 4 * 3), pixelsOverTwo };
  };
  const referencePixels = async (file, hud = false) => {
    const image = await createImageBitmap(await fetch(`/__test__/${hud ? "hud-reference" : "reference"}/${file}`).then((response) => response.blob()));
    const referenceCanvas = new OffscreenCanvas(320, 180);
    referenceCanvas.getContext("2d").drawImage(image, 0, 0);
    image.close();
    return referenceCanvas.getContext("2d").getImageData(0, 0, 320, 180).data;
  };
  try {
    await rpc("initialize");
    const packageProbe = config.packageProbe;
    const fixtureFiles = packageProbe ? [["load_engine", packageProbe.files.engine], ["load_level", packageProbe.files.level], ["load_resources", packageProbe.files.resources]] : [["load_engine", "Horizon.zip"], ["load_level", "dreamer.json.gz"], ["load_resources", "project(1).scp"]];
    for (const [type, name] of fixtureFiles) {
      const url = packageProbe ? `/__test__/package/${encodeURIComponent(name)}` : `/__test__/fixture/${encodeURIComponent(name)}`;
      const bytes = await fetch(url).then((response) => {
        if (!response.ok) throw new Error(`Renderer fixture returned HTTP ${response.status}: ${url}`);
        return response.arrayBuffer();
      });
      await rpc(type, { bytes, ...packageProbe && type === "load_resources" ? { skinName: "" } : {} }, [bytes]);
    }
    if (packageProbe) {
      const sha256 = async (bytes) => {
        const copied = new Uint8Array(bytes.length);
        copied.set(bytes);
        return Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", copied.buffer))).map((byte) => byte.toString(16).padStart(2, "0")).join("");
      };
      const samples = [];
      const diagnosticPngs = [];
      let packageError;
      try {
        for (const skin of packageProbe.skins) {
          if (skin.name !== null) {
            const bytes = await fetch(`/__test__/package/${encodeURIComponent(packageProbe.files.resources)}`).then((response) => response.arrayBuffer());
            await rpc("load_resources", { bytes, skinName: skin.name }, [bytes]);
          }
          for (const sample of packageProbe.samples) {
            const frame = await render(sample.frameIndex, "cpu", packageProbe.width, packageProbe.height);
            const rgba = canvas.getContext("2d").getImageData(0, 0, packageProbe.width, packageProbe.height).data;
            const rgb = new Uint8Array(packageProbe.width * packageProbe.height * 3);
            for (let pixel = 0; pixel < packageProbe.width * packageProbe.height; pixel++) {
              rgb.set(rgba.subarray(pixel * 4, pixel * 4 + 3), pixel * 3);
            }
            const actualSha256 = await sha256(rgb);
            const response = await fetch(`/__test__/package/${encodeURIComponent(sample.references[skin.key])}`);
            if (!response.ok) throw new Error(`Native package reference returned HTTP ${response.status}.`);
            const ppm = new Uint8Array(await response.arrayBuffer());
            const header = new TextEncoder().encode(`P6
${packageProbe.width} ${packageProbe.height}
255
`);
            if (ppm.length !== header.length + rgb.length || header.some((byte, index) => ppm[index] !== byte)) {
              throw new Error(`Native PPM reference has an unexpected header or size for ${skin.key} at frame ${sample.frameIndex}.`);
            }
            const expectedSha256 = await sha256(ppm.subarray(header.length));
            const expectedRgb = ppm.subarray(header.length);
            let pixelMismatchCount = 0;
            let maximumChannelError = 0;
            let absoluteChannelError = 0;
            let firstMismatch;
            for (let pixel = 0; pixel < packageProbe.width * packageProbe.height; pixel++) {
              let different = false;
              for (let channel = 0; channel < 3; channel++) {
                const actual = rgb[pixel * 3 + channel];
                const expected = expectedRgb[pixel * 3 + channel];
                const error = Math.abs(actual - expected);
                maximumChannelError = Math.max(maximumChannelError, error);
                absoluteChannelError += error;
                different ||= error !== 0;
              }
              if (different) {
                pixelMismatchCount++;
                firstMismatch ??= {
                  pixel,
                  actual: Array.from(rgb.subarray(pixel * 3, pixel * 3 + 3)),
                  expected: Array.from(expectedRgb.subarray(pixel * 3, pixel * 3 + 3))
                };
              }
            }
            if (frame.summary.skin_draws <= 0) throw new Error(`No skin sprites rendered for ${skin.key} at frame ${sample.frameIndex}.`);
            if (pixelMismatchCount) diagnosticPngs.push({ name: `${skin.key}-${sample.frameIndex}`, data: canvas.toDataURL("image/png").split(",")[1] });
            samples.push({
              skin: skin.key,
              skinName: skin.name,
              frameIndex: sample.frameIndex,
              timeSeconds: frame.summary.time_seconds,
              entities: frame.summary.entities,
              activeEntities: frame.summary.active_entities,
              skinDraws: frame.summary.skin_draws,
              drawSha1: frame.summary.draw_sha1,
              skinRgbaSha1: frame.summary.skin_rgba_sha1,
              backgroundRgbaSha1: frame.summary.background_rgba_sha1,
              runtimeSkinTransform: frame.summary.runtime_skin_transform,
              runtimeBackgroundQuad: frame.summary.runtime_background_quad,
              particleInstances: frame.summary.particle_instances,
              particleInstanceSha1: frame.summary.particle_instance_sha1,
              particleDraws: frame.summary.particle_draws,
              particleDrawSha1: frame.summary.particle_draw_sha1,
              particleDrawCornersSha1: frame.summary.particle_draw_corners_sha1,
              particleDrawAlphaSha1: frame.summary.particle_draw_alpha_sha1,
              particleDrawSpriteColorSha1: frame.summary.particle_draw_sprite_color_sha1,
              particleDrawOrderSha1: frame.summary.particle_draw_order_sha1,
              particleRgbaSha1: frame.summary.particle_rgba_sha1,
              runtimeParticleTransform: frame.summary.runtime_particle_transform,
              backend: frame.backend,
              actualRgbSha256: actualSha256,
              expectedRgbSha256: expectedSha256,
              pixelExactNativeParity: pixelMismatchCount === 0,
              pixelMismatchCount,
              maximumChannelError,
              meanAbsoluteChannelError: absoluteChannelError / rgb.length,
              firstMismatch
            });
          }
        }
      } catch (error) {
        packageError = error instanceof Error ? error.message : String(error);
      }
      const status = packageError || samples.some((sample) => !sample.pixelExactNativeParity) ? "FAIL" : "PASS";
      return {
        browser: navigator.userAgent,
        packageProbe: {
          status,
          error: packageError,
          package: packageProbe.package,
          engine: packageProbe.files.engine,
          level: packageProbe.files.level,
          resources: packageProbe.files.resources,
          dimensions: { width: packageProbe.width, height: packageProbe.height },
          samples,
          diagnosticPngs
        }
      };
    }
    const comparisons = [];
    for (const reference of [...config.references, ...config.endReferences.map((entry) => ({ ...entry, tail: true })), config.references[0], config.references[1]]) {
      const started2 = performance.now();
      const frame = await render(reference.frame_index);
      const elapsedMs = performance.now() - started2;
      const actual = canvas.getContext("2d").getImageData(0, 0, 320, 180).data;
      const image = await createImageBitmap(await fetch(`/__test__/${reference.tail ? "end-reference" : "reference"}/${reference.png_file}`).then((response) => response.blob()));
      const referenceCanvas = new OffscreenCanvas(320, 180);
      referenceCanvas.getContext("2d").drawImage(image, 0, 0);
      image.close();
      const expected = referenceCanvas.getContext("2d").getImageData(0, 0, 320, 180).data;
      let pixelMismatchCount = 0, maximumChannelError = 0, absoluteError = 0;
      for (let pixel = 0; pixel < 320 * 180; pixel++) {
        let different = false;
        for (let channel = 0; channel < 3; channel++) {
          const error = Math.abs(actual[pixel * 4 + channel] - expected[pixel * 4 + channel]);
          if (error) different = true;
          maximumChannelError = Math.max(maximumChannelError, error);
          absoluteError += error;
        }
        if (different) pixelMismatchCount++;
      }
      comparisons.push({ frame: reference.frame_index, pixelMismatchCount, maximumChannelError, meanAbsoluteError: absoluteError / (320 * 180 * 3), elapsedMs, entities: frame.summary.entities, activeEntities: frame.summary.active_entities, skinDraws: frame.summary.skin_draws, particleDraws: frame.summary.particle_draws });
    }
    const gpuComparisons = [];
    let gpuAdapter;
    let gpuBlocked;
    for (const reference of config.references) {
      const frame = await render(reference.frame_index, "webgpu");
      if (frame.backend !== "webgpu") {
        gpuBlocked = frame.backendReason ?? "GPU backend did not render";
        break;
      }
      gpuAdapter = frame.adapterInfo;
      gpuComparisons.push({ frame: reference.frame_index, ...metrics(canvas.getContext("2d").getImageData(0, 0, 320, 180).data, await referencePixels(reference.png_file)), timings: frame.timings });
    }
    let mvBackend;
    if (config.mvVideo) {
      const mvBytes = await fetch(config.mvVideo).then((response) => {
        if (!response.ok) throw new Error(`MV browser fixture returned HTTP ${response.status}.`);
        return response.arrayBuffer();
      });
      await rpc("load_mv", { source: new File([mvBytes], "mv-color-clock.mp4", { type: "video/mp4" }) });
      const bgmOffsetSeconds = await rpc("bgm_offset");
      const setMvBrightness = (brightnessPercent) => rpc("set_mv_options", { enabled: true, brightnessPercent, followRuntimeBackground: false, mediaOffsetSeconds: bgmOffsetSeconds });
      const colorCounts = (pixels2) => {
        let blue = 0, red = 0, sum = 0;
        for (let index = 0; index < pixels2.length; index += 4) {
          const r = pixels2[index], g = pixels2[index + 1], b = pixels2[index + 2];
          if (b > 70 && b > g * 1.4 && b > r * 1.4) blue++;
          if (r > 70 && r > g * 1.6 && r > b * 1.6) red++;
          sum += r + g + b;
        }
        return { blueRatio: blue / (pixels2.length / 4), redRatio: red / (pixels2.length / 4), meanBrightness: sum / (pixels2.length / 4) };
      };
      await setMvBrightness(100);
      const mvCpuFrame = await render(255, "cpu");
      const mvCpuPixels = canvas.getContext("2d").getImageData(0, 0, 320, 180).data.slice();
      const mvCpu = colorCounts(mvCpuPixels);
      if (mvCpuFrame.summary.frame_index !== 255 || mvCpu.blueRatio < 0.65 || mvCpu.redRatio > 0.2) throw new Error(`Timestamped MV CPU frame did not select the expected blue 4.25-second sample: ${JSON.stringify(mvCpu)}`);
      await setMvBrightness(0);
      const mvDarkFrame = await render(256, "cpu");
      const mvDark = colorCounts(canvas.getContext("2d").getImageData(0, 0, 320, 180).data);
      if (mvDark.blueRatio > 0.05) throw new Error(`MV brightness 0% did not darken the video background: ${JSON.stringify(mvDark)}`);
      await setMvBrightness(200);
      const mvBrightFrame = await render(257, "cpu");
      const mvBright = colorCounts(canvas.getContext("2d").getImageData(0, 0, 320, 180).data);
      if (mvBright.meanBrightness < mvCpu.meanBrightness + 100) throw new Error(`MV brightness 200% did not brighten the video background: ${JSON.stringify({ mvCpu, mvBright })}`);
      const mvGpuFrame = await render(255, "webgpu");
      const mvGpu = mvGpuFrame.backend === "webgpu" ? metrics(canvas.getContext("2d").getImageData(0, 0, 320, 180).data, mvCpuPixels) : void 0;
      if (mvGpu && mvGpu.pixelsOverTwo > 0) throw new Error(`CPU/WebGPU MV frame parity exceeds the existing two-channel tolerance: ${JSON.stringify(mvGpu)}`);
      mvBackend = { mediaTimeSeconds: 255 / 60 + bgmOffsetSeconds, expectedVideoColor: "blue", cpu: mvCpu, brightness0: mvDark, brightness200: mvBright, gpuRequestedBackend: mvGpuFrame.backend, gpuFallback: mvGpuFrame.backendReason, gpuParity: mvGpu, adapter: mvGpuFrame.adapterInfo };
      await rpc("clear_mv");
    }
    const packageBytes = await fetch("/__test__/presentation.zip").then((response) => response.arrayBuffer());
    await rpc("load_presentation", { bytes: packageBytes }, [packageBytes]);
    await rpc("set_presentation_options", { enabled: true, animate: true, duration: 12 });
    const hudComparisons = [];
    for (const reference of config.hudReferences) {
      const frame = await render(reference.frame_index);
      const expected = await referencePixels(reference.png_file, true);
      const cpu = metrics(canvas.getContext("2d").getImageData(0, 0, 320, 180).data, expected);
      let gpu;
      if (!gpuBlocked) {
        await render(reference.frame_index, "webgpu");
        gpu = metrics(canvas.getContext("2d").getImageData(0, 0, 320, 180).data, expected);
      }
      hudComparisons.push({ frame: reference.frame_index, cpu, gpu, state: frame.presentationState });
    }
    const hudImage = canvas.toDataURL("image/png").split(",")[1];
    const client = {
      reset: () => rpc("reset"),
      effectClipBindings: () => rpc("effect_clip_bindings"),
      effectClipBytes: (name) => rpc("effect_clip", { name }),
      evaluateFrame: (frameIndex, fps, width, height) => rpc("evaluate_frame", { frameIndex, fps, width, height })
    };
    let gpuExport;
    let encodedGpu;
    if (!gpuBlocked) {
      const started2 = performance.now();
      const result = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 0.5, bitrate: 2e6, bgmOffset: 0, bgmVolume: 0, sfxVolume: 0, signal: new AbortController().signal, render: async (index) => {
        const frame = await render(index, "webgpu");
        if (frame.backend !== "webgpu") throw new Error("GPU export fell back unexpectedly");
        return frame;
      }, progress: () => void 0 });
      gpuExport = { frames: result.frames, duration: result.duration, bytes: result.blob.size, exportMs: performance.now() - started2, hud: true };
      encodedGpu = await base64(result.blob);
    }
    await rpc("set_presentation_options", { enabled: false, animate: true, duration: 12 });
    const benchmarks = [];
    for (const [width, height] of [[1920, 1080], [3840, 2160]]) {
      for (const backend of gpuBlocked ? ["cpu"] : ["cpu", "webgpu"]) {
        await render(59, backend, width, height);
        for (const index of [60, 61, 62]) {
          const frame = await render(index, backend, width, height);
          benchmarks.push({ width, height, frame: index, requestedBackend: backend, backend: frame.backend, timings: frame.timings });
        }
      }
    }
    let deviceLossFallback;
    if (!gpuBlocked) {
      await rpc("lose_device");
      const recovered = await render(0, "auto");
      deviceLossFallback = { backend: recovered.backend, diagnostic: recovered.backendReason };
      if (recovered.backend !== "cpu") throw new Error("Device loss did not fall back to CPU.");
    }
    let longSeekCancelled = false;
    const longSeek = rpc("evaluate_frame", { frameIndex: 5e5, fps: 60, width: 320, height: 180 });
    setTimeout(() => worker.postMessage({ id: 0, type: "cancel" }), 20);
    try {
      await longSeek;
    } catch (error) {
      longSeekCancelled = String(error).includes("cancel");
    }
    if (!longSeekCancelled) throw new Error("Long seek was not cancelled.");
    await render(0);
    const bgm = new File([await fetch("/__test__/fixture/dreamer.mp3").then((response) => response.arrayBuffer())], "dreamer.mp3");
    const bgmOffset = await rpc("bgm_offset");
    const started = performance.now();
    const video = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 2, bitrate: 2e6, bgm, bgmOffset, bgmVolume: 0.5, sfxVolume: 0.5, signal: new AbortController().signal, render, progress: (message) => {
      document.title = message;
    } });
    const exportMs = performance.now() - started;
    const source = document.createElement("video");
    source.muted = true;
    source.src = URL.createObjectURL(video.blob);
    document.body.append(source);
    let mediaTimeout;
    try {
      const firstFrame = new Promise((resolve, reject) => {
        source.onloadeddata = () => resolve();
        source.onerror = () => reject(new Error(`Browser could not decode exported WebM (readyState=${source.readyState}, networkState=${source.networkState}, mediaError=${source.error?.code ?? "none"}).`));
      });
      await Promise.race([
        Promise.all([source.play(), firstFrame]),
        new Promise((_, reject) => {
          mediaTimeout = setTimeout(() => reject(new Error(`Timed out decoding exported WebM (readyState=${source.readyState}, networkState=${source.networkState}, mediaError=${source.error?.code ?? "none"}).`)), 15e3);
        })
      ]);
    } finally {
      if (mediaTimeout) clearTimeout(mediaTimeout);
    }
    source.currentTime = 1;
    await new Promise((resolve) => {
      source.onseeked = () => resolve();
    });
    const decodedCanvas = new OffscreenCanvas(320, 180);
    const context = decodedCanvas.getContext("2d");
    context.drawImage(source, 0, 0);
    const pixels = context.getImageData(0, 0, 320, 180).data;
    const nonBlackPixels = Array.from({ length: 320 * 180 }, (_, index) => pixels[index * 4] + pixels[index * 4 + 1] + pixels[index * 4 + 2] > 0).filter(Boolean).length;
    const encoded = await base64(video.blob);
    const trimmed = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0.5, end: 1.5, bitrate: 2e6, bgm, bgmOffset, bgmVolume: 0.5, sfxVolume: 0.5, signal: new AbortController().signal, render, progress: () => void 0 });
    const wav = new ArrayBuffer(44 + 48e3 * 2);
    const view = new DataView(wav);
    const text = (offset, value) => {
      [...value].forEach((character, index) => view.setUint8(offset + index, character.charCodeAt(0)));
    };
    text(0, "RIFF");
    view.setUint32(4, wav.byteLength - 8, true);
    text(8, "WAVEfmt ");
    view.setUint32(16, 16, true);
    view.setUint16(20, 1, true);
    view.setUint16(22, 1, true);
    view.setUint32(24, 48e3, true);
    view.setUint32(28, 96e3, true);
    view.setUint16(32, 2, true);
    view.setUint16(34, 16, true);
    text(36, "data");
    view.setUint32(40, 96e3, true);
    for (let sample = 12e3; sample < 16800; sample++) view.setInt16(44 + sample * 2, Math.round(Math.sin(2 * Math.PI * 1e3 * sample / 48e3) * 16e3), true);
    const sync = await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 1, bitrate: 2e6, bgm: new File([wav], "clock-pulse.wav"), bgmOffset: 0.1, bgmVolume: 1, sfxVolume: 0, signal: new AbortController().signal, render, progress: () => void 0 });
    const abort = new AbortController();
    let cancelled = false;
    try {
      await exportOffline({ client, canvas, width: 320, height: 180, fps: 60, start: 0, end: 10, bitrate: 2e6, bgmOffset, bgmVolume: 1, sfxVolume: 0, signal: abort.signal, render, progress: () => abort.abort() });
    } catch {
      cancelled = abort.signal.aborted;
    }
    await render(0);
    return { browser: navigator.userAgent, comparisons, gpu: { adapter: gpuAdapter, blocked: gpuBlocked, comparisons: gpuComparisons, deviceLossFallback, export: gpuExport }, mvBackend, hudComparisons, benchmarks, longSeekCancelled, video: { bytes: video.blob.size, frames: video.frames, duration: video.duration, codec: video.codec, audio: video.audio, warnings: video.warnings, bgmOffset, exportMs, decodedWidth: source.videoWidth, decodedHeight: source.videoHeight, decodedDuration: source.duration, nonBlackPixels }, trimmedVideo: { frames: trimmed.frames, duration: trimmed.duration, audio: trimmed.audio }, syncVideo: { frames: sync.frames, duration: sync.duration, expectedPulseStart: 0.15, expectedPulseEnd: 0.25 }, cancelledAndRecovered: cancelled, encoded, encodedTrim: await base64(trimmed.blob), encodedSync: await base64(sync.blob), encodedGpu, hudImage };
  } finally {
    worker.terminate();
  }
}
globalThis.rendererVerification = run();
