// Minimal finite WebM muxer for WebCodecs VP8/VP9 + optional Opus output.
// Compressed packets are bounded; raw frames are never retained by this muxer.
const utf8 = new TextEncoder();
type Packet = { track: number; timestamp: number; duration: number; key: boolean; bytes: Uint8Array };
type WebMOptions = { width: number; height: number; fps: number; durationUs: number; codec: 'V_VP8' | 'V_VP9'; audio: boolean; audioSampleFrames?: number; maxBytes?: number };

/** RFC 6716 §3.1/§3.2: decoded packet length on Opus's 48 kHz clock. */
export function opusPacketSamples(bytes: Uint8Array): number {
  if (!bytes.length) throw new Error('Opus encoder returned an empty packet.');
  const configuration = bytes[0] >> 3;
  const frameSamples = configuration >= 16 ? 120 * 2 ** (configuration & 3) : configuration >= 12 ? 480 * 2 ** (configuration & 1) : [480,960,1920,2880][configuration & 3];
  const code = bytes[0] & 3;
  if (code === 3 && bytes.length < 2) throw new Error('Truncated Opus frame-count header.');
  const frames = code === 0 ? 1 : code === 3 ? bytes[1] & 63 : 2;
  const samples = frames * frameSamples;
  if (frames === 0 || samples > 5760) throw new Error('Invalid Opus packet duration.');
  return samples;
}
function join(parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) { out.set(part, offset); offset += part.length; }
  return out;
}
function uint(value: number): Uint8Array {
  if (!Number.isSafeInteger(value) || value < 0) throw new Error('Invalid EBML unsigned integer.');
  const bytes: number[] = [];
  do { bytes.unshift(value % 256); value = Math.floor(value / 256); } while (value);
  return new Uint8Array(bytes);
}
function size(value: number): Uint8Array {
  for (let length = 1; length <= 8; length++) {
    if (value < 2 ** (7 * length) - 1) {
      const out = new Uint8Array(length);
      for (let i = length - 1; i >= 0; i--) { out[i] = value % 256; value = Math.floor(value / 256); }
      out[0] |= 1 << (8 - length);
      return out;
    }
  }
  throw new Error('WebM element is too large.');
}
function el(id: number, data: Uint8Array | Uint8Array[]): Uint8Array {
  const body = Array.isArray(data) ? join(data) : data;
  return join([uint(id), size(body.length), body]);
}
const number = (id: number, value: number) => el(id, uint(value));
const string = (id: number, value: string) => el(id, utf8.encode(value));
function float(id: number, value: number): Uint8Array {
  const buffer = new ArrayBuffer(8);
  new DataView(buffer).setFloat64(0, value);
  return el(id, new Uint8Array(buffer));
}

function videoColour(space?: VideoColorSpaceInit): Uint8Array {
  if (!space) return new Uint8Array();
  const values: Uint8Array[] = [];
  const matrix: Record<string, number> = { rgb: 0, bt709: 1, bt470bg: 5, smpte170m: 6, 'bt2020-ncl': 9 };
  const primaries: Record<string, number> = { bt709: 1, bt470bg: 5, smpte170m: 6, bt2020: 9 };
  const transfer: Record<string, number> = { bt709: 1, smpte170m: 6, linear: 8, 'iec61966-2-1': 13, 'smpte2084': 16, 'arib-std-b67': 18 };
  if (space.matrix && space.matrix in matrix) values.push(number(0x55b1, matrix[space.matrix]));
  if (space.primaries && space.primaries in primaries) values.push(number(0x55bb, primaries[space.primaries]));
  if (space.transfer && space.transfer in transfer) values.push(number(0x55ba, transfer[space.transfer]));
  if (typeof space.fullRange === 'boolean') values.push(number(0x55b9, space.fullRange ? 2 : 1));
  return values.length ? el(0x55b0, values) : new Uint8Array();
}

export class WebMMuxer {
  private videoSpace?: VideoColorSpaceInit;
  setVideoConfig(config: VideoDecoderConfig) { this.videoSpace = config.colorSpace; }
  private packets: Packet[] = [];
  private totalBytes = 0;
  private opusHead?: Uint8Array;
  private audioSamples = 0;
  private readonly options: WebMOptions;
  constructor(options: WebMOptions) { this.options = options; }

  add(track: 1 | 2, chunk: { timestamp: number; duration?: number | null; type?: string; byteLength: number; copyTo(destination: Uint8Array): void }, description?: AllowSharedBufferSource): void {
    if (!Number.isFinite(chunk.timestamp) || (track === 1 && chunk.timestamp < 0)) throw new Error('Invalid encoded timestamp.');
    this.totalBytes += chunk.byteLength;
    if (this.totalBytes > (this.options.maxBytes ?? 512 * 1024 * 1024)) throw new Error('Encoded export exceeds the 512 MiB memory limit. Reduce duration, resolution, or bitrate.');
    const bytes = new Uint8Array(chunk.byteLength);
    chunk.copyTo(bytes);
    let timestamp = chunk.timestamp, duration = chunk.duration ?? 0;
    if (track === 2) {
      // Chromium/Firefox expose different priming-adjusted chunk timestamps.
      // Our input is one continuous zero-based PCM stream. Derive its coded
      // clock from actual Opus packet lengths, then apply pre-skip exactly once.
      const samples = opusPacketSamples(bytes);
      timestamp = Math.round(this.audioSamples * 1e6 / 48000);
      this.audioSamples += samples;
      duration = Math.round(this.audioSamples * 1e6 / 48000) - timestamp;
    }
    this.packets.push({ track, timestamp, duration, key: chunk.type === 'key' || track === 2, bytes });
    if (track === 2 && description) {
      this.opusHead = ArrayBuffer.isView(description)
        ? new Uint8Array(description.buffer, description.byteOffset, description.byteLength).slice()
        : new Uint8Array(description).slice();
    }
  }

  finish(): Blob {
    const o = this.options;
    if (!this.packets.some((p) => p.track === 1)) throw new Error('Video encoder produced no frames.');
    if (o.audio && !this.packets.some((p) => p.track === 2)) throw new Error('Audio encoder produced no packets.');
    const header = el(0x1a45dfa3, [number(0x4286, 1), number(0x42f7, 1), number(0x42f2, 4), number(0x42f3, 8), string(0x4282, 'webm'), number(0x4287, 4), number(0x4285, 2)]);
    const info = el(0x1549a966, [number(0x2ad7b1, 1000), string(0x4d80, 'Sono-Renderer Web'), string(0x5741, 'Sono-Renderer Web'), float(0x4489, o.durationUs)]);
    const tracks = [el(0xae, [number(0xd7, 1), number(0x73c5, 1), number(0x83, 1), number(0x23e383, Math.round(1e9 / o.fps)), string(0x86, o.codec), el(0xe0, [number(0xb0, o.width), number(0xba, o.height), videoColour(this.videoSpace)])])];
    let preSkip = 0;
    if (o.audio) {
      const head = this.opusHead;
      if (!head || head.length < 19 || new TextDecoder().decode(head.subarray(0,8)) !== 'OpusHead' || head[9] !== 2 || head[18] !== 0) throw new Error('The Opus encoder supplied no supported stereo identification header; exact audio timing cannot be guaranteed.');
      preSkip = head.length >= 12 ? head[10] | (head[11] << 8) : 0;
      tracks.push(el(0xae, [number(0xd7, 2), number(0x73c5, 2), number(0x83, 2), string(0x86, 'A_OPUS'), el(0x63a2, head), number(0x56aa, Math.round(preSkip * 1e9 / 48000)), number(0x56bb, 80000000), el(0xe1, [float(0xb5, 48000), number(0x9f, 2)])]));
    }
    const parts: BlobPart[] = [info as BlobPart, el(0x1654ae6b, tracks) as BlobPart];
    this.packets.sort((a, b) => a.timestamp - b.timestamp || a.track - b.track);
    let lastAudio: Packet | undefined;
    for (const packet of this.packets) if (packet.track === 2) lastAudio = packet;
    let segmentBytes = parts.reduce((sum, part) => sum + (part as Uint8Array).byteLength, 0);
    for (const packet of this.packets) {
      const block = join([new Uint8Array([0x80 | packet.track, 0, 0, packet.key ? 0x80 : 0]), packet.bytes]);
      let content = el(0xa3, block);
      if (packet === lastAudio) {
        const wantedSamples = o.audioSampleFrames ?? Math.ceil(o.durationUs * 48000 / 1e6 - 1e-8);
        const paddingSamples = this.audioSamples - preSkip - wantedSamples;
        if (paddingSamples < 0) throw new Error('Opus output is shorter than the requested PCM interval.');
        const padding = Math.round(paddingSamples * 1e9 / 48000);
        if (padding > 0) {
          block[3] = 0;
          let signedPadding = uint(padding);
          if (signedPadding[0] & 0x80) signedPadding = join([new Uint8Array([0]), signedPadding]);
          content = el(0xa0, [el(0xa1, block), el(0x75a2, signedPadding)]);
        }
      }
      const cluster = el(0x1f43b675, [number(0xe7, Math.round(packet.timestamp)), content]);
      parts.push(cluster as BlobPart);
      segmentBytes += cluster.byteLength;
    }
    const blob = new Blob([header as BlobPart, uint(0x18538067) as BlobPart, size(segmentBytes) as BlobPart, ...parts], { type: 'video/webm' });
    this.packets = [];
    return blob;
  }
}

type SyncFile = { write(bytes: Uint8Array, options?: { at: number }): number; flush(): void; close(): void };
/** Worker-only incremental WebM spool. Keeps one final Opus packet for padding
 * and a small interleave window; raw frames and whole encoded files are absent. */
export class StreamingWebMMuxer {
  private videoSpace?: VideoColorSpaceInit;
  setVideoConfig(config: VideoDecoderConfig) { this.videoSpace = config.colorSpace; }
  private file?: SyncFile;
  private directory?: FileSystemDirectoryHandle;
  private handle?: FileSystemFileHandle;
  private name = `sono-export-${crypto.randomUUID()}.webm`;
  get temporaryName(): string { return this.name; }
  private position = 0;
  private segmentSizeAt = 0;
  private seekHeadAt = 0;
  private cues: Array<{ time: number; position: number }> = [];
  private queue: Packet[] = [];
  private bufferedBytes = 0;
  private lastAudio?: Packet;
  private videoTime = -Infinity;
  private audioTime = -Infinity;
  private audioSamples = 0;
  private head?: Uint8Array;
  private headerWritten = false;
  private options: WebMOptions;
  constructor(options: WebMOptions) { this.options = options; }
  async start(): Promise<void> {
    this.directory = await navigator.storage.getDirectory();
    this.handle = await this.directory.getFileHandle(this.name, { create: true });
    this.file = await (this.handle as unknown as { createSyncAccessHandle(): Promise<SyncFile> }).createSyncAccessHandle();
  }
  private write(bytes: Uint8Array) {
    if (this.position + bytes.length > (this.options.maxBytes ?? 512 * 1024 * 1024)) throw new Error('WebM output exceeds its compressed file budget.');
    let offset = 0;
    while (offset < bytes.length) { const count = this.file!.write(bytes.subarray(offset), { at: this.position }); if (!count) throw new Error('Temporary export storage stopped accepting bytes.'); this.position += count; offset += count; }
  }
  private writeHeader() {
    const o = this.options;
    this.write(el(0x1a45dfa3, [number(0x4286,1),number(0x42f7,1),number(0x42f2,4),number(0x42f3,8),string(0x4282,'webm'),number(0x4287,4),number(0x4285,2)]));
    this.segmentSizeAt=this.position+4;
    this.write(join([uint(0x18538067),new Uint8Array([1,255,255,255,255,255,255,255])]));
    this.seekHeadAt=this.position;this.write(el(0xec,new Uint8Array(62)));
    this.write(el(0x1549a966,[number(0x2ad7b1,1000),string(0x4d80,'Sono-Renderer Web'),string(0x5741,'Sono-Renderer Web'),float(0x4489,o.durationUs)]));
    const tracks = [el(0xae,[number(0xd7,1),number(0x73c5,1),number(0x83,1),number(0x23e383,Math.round(1e9/o.fps)),string(0x86,o.codec),el(0xe0,[number(0xb0,o.width),number(0xba,o.height),videoColour(this.videoSpace)])])];
    if (o.audio) {
      const head=this.head!;
      if(head.length<19||new TextDecoder().decode(head.subarray(0,8))!=='OpusHead'||head[9]!==2||head[18]!==0)throw new Error('Missing supported stereo Opus header.');
      const preSkip=head[10]|head[11]<<8;
      tracks.push(el(0xae,[number(0xd7,2),number(0x73c5,2),number(0x83,2),string(0x86,'A_OPUS'),el(0x63a2,head),number(0x56aa,Math.round(preSkip*1e9/48000)),number(0x56bb,80000000),el(0xe1,[float(0xb5,48000),number(0x9f,2)])]));
    }
    this.write(el(0x1654ae6b,tracks));this.headerWritten=true;
  }
  add(track: 1 | 2, chunk: EncodedVideoChunk | EncodedAudioChunk, description?: AllowSharedBufferSource) {
    const bytes=new Uint8Array(chunk.byteLength);chunk.copyTo(bytes);
    let timestamp=chunk.timestamp,duration=chunk.duration??0;
    if(track===2){timestamp=Math.round(this.audioSamples*1e6/48000);this.audioSamples+=opusPacketSamples(bytes);duration=Math.round(this.audioSamples*1e6/48000)-timestamp;
      if(description)this.head=ArrayBuffer.isView(description)?new Uint8Array(description.buffer,description.byteOffset,description.byteLength).slice():new Uint8Array(description).slice();
      if(!this.headerWritten&&this.head&&this.videoTime!==-Infinity)this.writeHeader();
      if(this.lastAudio){this.queue.push(this.lastAudio);this.bufferedBytes+=this.lastAudio.bytes.length;this.audioTime=this.lastAudio.timestamp;}
      this.lastAudio={track,timestamp,duration,key:true,bytes};
    }else{this.videoTime=timestamp;this.queue.push({track,timestamp,duration,key:chunk.type==='key',bytes});this.bufferedBytes+=bytes.length;if(!this.headerWritten&&(!this.options.audio||this.head))this.writeHeader();}
    if(this.bufferedBytes>16*1024*1024)throw new Error('WebM interleave queue exceeded 16 MiB. Reduce bitrate or resolution.');
    this.drain(false);
  }
  private drain(final: boolean) {
    if(!this.headerWritten)return;
    this.queue.sort((a,b)=>a.timestamp-b.timestamp||a.track-b.track);
    const until=final?Infinity:this.options.audio?Math.min(this.videoTime,this.audioTime):this.videoTime;
    while(this.queue.length&&this.queue[0].timestamp<=until){const packet=this.queue.shift()!;this.bufferedBytes-=packet.bytes.length;this.writePacket(packet,final&&packet===this.lastAudio);}
  }
  private writePacket(packet: Packet, last: boolean){
    if(packet.track===1&&packet.key)this.cues.push({time:Math.round(packet.timestamp),position:this.position-this.segmentSizeAt-8});
    const block=join([new Uint8Array([0x80|packet.track,0,0,packet.key?0x80:0]),packet.bytes]);let content=el(0xa3,block);
    if(last){const preSkip=this.head![10]|this.head![11]<<8;const wanted=this.options.audioSampleFrames??Math.ceil(this.options.durationUs*48000/1e6-1e-8);const samples=this.audioSamples-preSkip-wanted;if(samples<0)throw new Error('Opus stream shorter than selected interval.');if(samples){block[3]=0;let padding=uint(Math.round(samples*1e9/48000));if(padding[0]&128)padding=join([new Uint8Array([0]),padding]);content=el(0xa0,[el(0xa1,block),el(0x75a2,padding)]);}}
    this.write(el(0x1f43b675,[number(0xe7,Math.round(packet.timestamp)),content]));
  }
  async finish(fileHandle?: FileSystemFileHandle): Promise<Blob> {
    if(!this.headerWritten||this.videoTime===-Infinity)throw new Error('Encoder produced no complete WebM stream.');
    if(this.options.audio&&!this.lastAudio)throw new Error('Audio encoder produced no packets.');
    if(this.lastAudio){this.queue.push(this.lastAudio);this.bufferedBytes+=this.lastAudio.bytes.length;}
    this.drain(true);
    const cuesPosition=this.position-this.segmentSizeAt-8;
    this.write(el(0x1c53bb6b,this.cues.map(cue=>el(0xbb,[number(0xb3,cue.time),el(0xb7,[number(0xf7,1),number(0xf1,cue.position)])]))));
    const seekHead=el(0x114d9b74,el(0x4dbb,[el(0x53ab,uint(0x1c53bb6b)),number(0x53ac,cuesPosition)]));
    this.file!.write(join([seekHead,el(0xec,new Uint8Array(64-seekHead.length-2))]),{at:this.seekHeadAt});
    // A finite segment size is needed for reliable HTML video seeking. Patch
    // only this eight-byte field after streaming all clusters to disk.
    const encodedSize=new Uint8Array(8);encodedSize[0]=1;let remaining=this.position-this.segmentSizeAt-8;
    for(let index=7;index>0;index--){encodedSize[index]=remaining%256;remaining=Math.floor(remaining/256);}
    this.file!.write(encodedSize,{at:this.segmentSizeAt});
    this.file!.flush();this.file!.close();this.file=undefined;
    const file=await this.handle!.getFile();
    if(fileHandle){const writable=await fileHandle.createWritable();try{await file.stream().pipeTo(writable);}catch(error){await writable.abort().catch(()=>{});throw error;}return new Blob([],{type:'video/webm'});}
    // Only compressed output is materialized for a browser download. The spool
    // is removed after copying; no File snapshot points to a deleted OPFS path.
    return new Blob([await file.arrayBuffer()],{type:'video/webm'});
  }
  async dispose(){this.file?.close();this.file=undefined;this.queue=[];this.lastAudio=undefined;if(this.directory)await this.directory.removeEntry(this.name).catch(()=>{});}
}
