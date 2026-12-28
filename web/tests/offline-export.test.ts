import assert from 'node:assert/strict';
import test from 'node:test';
import { exportTimeline, waitForEncodeQueue } from '../src/lib/renderer/offline-export.ts';
import { buildAudioPlan, mixAudioBlock, type PcmClip } from '../src/lib/renderer/offline-audio.ts';
import { WebMMuxer, StreamingWebMMuxer, opusPacketSamples } from '../src/lib/renderer/webm.ts';
import type { FrameAudioEvents } from '../src/lib/renderer/client.ts';
import { PcmSpool } from '../src/lib/renderer/pcm-spool.ts';

test('offline export aligns to the frame grid with exact monotonic microsecond timestamps', () => {
  const t = exportTimeline(1.01, 2.01, 60);
  assert.equal(t.firstFrame, 61);
  assert.equal(t.endFrame, 121);
  assert.equal(t.count, 60);
  assert.equal(t.timestamp(60), 1000000);
  assert.equal(t.timestamp(1), 16667);
  assert.equal(t.timestamp(2), 33333);
  assert.throws(() => exportTimeline(2, 1, 60));
  assert.throws(() => exportTimeline(0, 601, 60));
});

test('whole-chart lead-in uses exact frame counts with an exclusive end', () => {
  const range = exportTimeline(0, 126.76666666666667, 60, 0.5);
  assert.equal(range.count, 7606); assert.equal(range.leadFrames, 30);
  assert.equal(range.outputCount, 7636); assert.equal(range.outputDuration, 7636 / 60);
  assert.equal(range.timestamp(range.outputCount), 127266667);
  assert.throws(() => exportTimeline(0, 1, 60, -1));
});

test('AAC compatibility PCM spool handles partial writes and releases its temporary file', async () => {
  const original=Object.getOwnPropertyDescriptor(globalThis,'navigator'),storage=new Uint8Array(8192);let length=0,removed=false,closed=false;
  const handle={createSyncAccessHandle:async()=>({write(bytes:Uint8Array,options:{at:number}){const count=Math.min(64,bytes.length);storage.set(bytes.subarray(0,count),options.at);length=Math.max(length,options.at+count);return count;},flush(){},close(){closed=true;}}),getFile:async()=>new File([storage.slice(0,length)],'audio.f32')};
  Object.defineProperty(globalThis,'navigator',{configurable:true,value:{storage:{getDirectory:async()=>({getFileHandle:async()=>handle,removeEntry:async()=>{removed=true;}})}}});
  const spool=new PcmSpool();
  try{await spool.start();spool.write(new Float32Array(960*2).fill(0.25));const file=await spool.file();assert.equal(file.size,960*2*4);assert.equal(new Float32Array(await file.arrayBuffer())[1919],0.25);assert.ok(closed);}finally{await spool.dispose();if(original)Object.defineProperty(globalThis,'navigator',original);else Reflect.deleteProperty(globalThis,'navigator');}
  assert.ok(removed);
});

test('incremental WebM finalizes finite segment size and removes its temporary spool', async () => {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  const storage = new Uint8Array(8192); let size = 0, removed = false, closed = false;
  const handle = { createSyncAccessHandle: async () => ({ write(bytes: Uint8Array, options: { at: number }) { storage.set(bytes, options.at); size = Math.max(size, options.at + bytes.length); return bytes.length; }, flush() {}, close() { closed = true; } }), getFile: async () => new File([storage.slice(0, size)], 'output.webm') };
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: { storage: { getDirectory: async () => ({ getFileHandle: async () => handle, removeEntry: async () => { removed = true; } }) } } });
  const mux = new StreamingWebMMuxer({ width: 320, height: 180, fps: 60, durationUs: 16667, codec: 'V_VP8', audio: false });
  try {
    await mux.start(); mux.add(1, { timestamp: 0, duration: 16667, type: 'key', byteLength: 3, copyTo: (bytes: Uint8Array) => bytes.set([1, 2, 3]) } as unknown as EncodedVideoChunk);
    const bytes = new Uint8Array(await (await mux.finish()).arrayBuffer());
    assert.deepEqual([...bytes.slice(0, 4)], [0x1a, 0x45, 0xdf, 0xa3]);
    const at = Buffer.from(bytes).indexOf(Buffer.from([0x18, 0x53, 0x80, 0x67]));
    let length = 0; for (const byte of bytes.slice(at + 5, at + 12)) length = length * 256 + byte;
    assert.equal(length, bytes.length - at - 12); assert.ok(closed);
  } finally { await mux.dispose(); if (original) Object.defineProperty(globalThis, 'navigator', original); else Reflect.deleteProperty(globalThis, 'navigator'); }
  assert.ok(removed);
});

test('PCM mixing preserves pre-roll schedules, loop stops, offsets, and bounded block consistency', () => {
  const clip: PcmClip = { sampleRate: 24000, channels: [new Float32Array(24000).fill(0.25)] };
  const frame: FrameAudioEvents = {
    frame_index: 0, time_seconds: 0, events: [],
    scheduled: [{ clip_id: 1, time: 0, minimum_distance: 0, requested_at: 0, has_required_lead_time: true }],
    loop_starts: [{ instance_id: 2, clip_id: 1, start_time: 0, requested_at: 0, has_required_lead_time: true }],
    loop_stops: [{ instance_id: 2, end_time: 0.5, requested_at: 0, has_required_lead_time: true }]
  };
  const voices = buildAudioPlan([frame], new Map([[1, clip]]), 1, clip, -0.25, 1);
  assert.equal(voices.length, 3);
  const whole = mixAudioBlock(voices, 0.4, 0, 9600);
  assert.equal(whole[0], 0.75);
  assert.equal(whole[9598], 0.75);
  assert.equal(whole[9602], 0.5);
  const split = new Float32Array(whole.length);
  split.set(mixAudioBlock(voices, 0.4, 0, 4800));
  split.set(mixAudioBlock(voices, 0.4, 4800, 4800), 9600);
  assert.deepEqual(split, whole);
});

test('WebM muxer rejects empty output, bounds compressed storage, and emits an EBML container', async () => {
  const options = { width: 320, height: 180, fps: 60, durationUs: 1000000, codec: 'V_VP8' as const, audio: false };
  assert.throws(() => new WebMMuxer(options).finish(), /no frames/);
  const mux = new WebMMuxer(options);
  mux.add(1, { timestamp: 0, byteLength: 3, type: 'key', copyTo: (out) => out.set([1, 2, 3]) });
  const data = new Uint8Array(await mux.finish().arrayBuffer());
  assert.deepEqual([...data.slice(0, 4)], [0x1a, 0x45, 0xdf, 0xa3]);
  assert.ok(new TextDecoder().decode(data).includes('V_VP8'));
  assert.throws(() => new WebMMuxer({ ...options, maxBytes: 1 }).add(1, { timestamp: 0, byteLength: 3, copyTo() {} }), /memory limit/);
});

test('Opus duration uses the coded TOC clock rather than browser priming timestamps', () => {
  for (const [bytes, samples] of [ [[0],480], [[24],2880], [[96],480], [[104],960], [[128],120], [[152],960], [[248],960], [[249],1920], [[251,3],2880] ] as [number[],number][]) assert.equal(opusPacketSamples(new Uint8Array(bytes)),samples);
  assert.throws(()=>opusPacketSamples(new Uint8Array()));
  assert.throws(()=>opusPacketSamples(new Uint8Array([251])));
  assert.throws(()=>opusPacketSamples(new Uint8Array([251,0])));
  assert.throws(()=>opusPacketSamples(new Uint8Array([251,7])));
});

test('Firefox priming-adjusted Opus chunks mux on a continuous packet timeline', async () => {
  const mux = new WebMMuxer({width:320,height:180,fps:60,durationUs:40000,codec:'V_VP8',audio:true,audioSampleFrames:1920});
  const head = new Uint8Array([79,112,117,115,72,101,97,100,1,2,56,1,128,187,0,0,0,0,0]);
  mux.add(1,{timestamp:0,byteLength:1,type:'key',copyTo:(out)=>out.set([1])});
  for(const timestamp of [0,13500,33500])mux.add(2,{timestamp,duration:20000,byteLength:2,copyTo:(out)=>out.set([248,0])},head);
  const bytes = new Uint8Array(await mux.finish().arrayBuffer());
  const elements = (begin: number, end: number) => {
    const result: {id:number;begin:number;end:number}[]=[];
    for(let offset=begin;offset<end;){
      let idLength=1;while(!(bytes[offset]&(1<<(8-idLength))))idLength++;
      let id=0;for(let i=0;i<idLength;i++)id=id*256+bytes[offset++];
      let sizeLength=1;while(!(bytes[offset]&(1<<(8-sizeLength))))sizeLength++;
      let length=bytes[offset++]&((1<<(8-sizeLength))-1);for(let i=1;i<sizeLength;i++)length=length*256+bytes[offset++];
      result.push({id,begin:offset,end:offset+length});offset+=length;
    }
    return result;
  };
  const segment=elements(0,bytes.length).find((element)=>element.id===0x18538067)!;
  const timestamps=elements(segment.begin,segment.end).filter((element)=>element.id===0x1f43b675).map((cluster)=>{
    const time=elements(cluster.begin,cluster.end).find((element)=>element.id===0xe7)!;
    return bytes.subarray(time.begin,time.end).reduce((value,byte)=>value*256+byte,0);
  });
  assert.deepEqual(timestamps,[0,0,20000,40000]);
});

test('offline video backpressure waits for dequeue events instead of flushing the encoder', async () => {
  class FakeEncoder extends EventTarget {
    encodeQueueSize = 4;
    flushCalls = 0;
    flush() { this.flushCalls++; return Promise.resolve(); }
    drainOne() {
      this.encodeQueueSize--;
      this.dispatchEvent(new Event('dequeue'));
    }
  }
  const encoder = new FakeEncoder();
  let checks = 0;
  const pending = waitForEncodeQueue(encoder, 4, () => { checks++; });
  encoder.drainOne();
  await pending;
  assert.equal(encoder.encodeQueueSize, 3);
  assert.equal(encoder.flushCalls, 0, 'backpressure must not drain the encoder with flush()');
  assert.ok(checks >= 1);
});

test('offline video backpressure surfaces cancellation or encoder failure while waiting', async () => {
  class StalledEncoder extends EventTarget {
    encodeQueueSize = 9;
  }
  const encoder = new StalledEncoder();
  let rechecks = 0;
  await assert.rejects(
    waitForEncodeQueue(encoder, 4, () => {
      rechecks++;
      if (rechecks === 3) throw new Error('Export cancelled.');
    }),
    /Export cancelled/,
  );
  assert.equal(rechecks, 3);
});

test('offline video backpressure returns immediately below the queue limit', async () => {
  const encoder = Object.assign(new EventTarget(), { encodeQueueSize: 3 });
  let checks = 0;
  await waitForEncodeQueue(encoder, 4, () => { checks++; });
  assert.equal(checks, 0);
});

test('offline video backpressure keeps a simulated slow encoder bounded and still finishes', async () => {
  class SlowEncoder extends EventTarget {
    encodeQueueSize = 0;
    maxQueue = 0;
    encode() {
      this.encodeQueueSize++;
      this.maxQueue = Math.max(this.maxQueue, this.encodeQueueSize);
      // The encoder completes one frame every 2 ms, emitting dequeue as the browser does.
      setTimeout(() => { this.encodeQueueSize--; this.dispatchEvent(new Event('dequeue')); }, 2);
    }
  }
  const encoder = new SlowEncoder();
  const frames = 60;
  for (let index = 0; index < frames; index++) {
    encoder.encode();
    await waitForEncodeQueue(encoder, 4, () => {});
  }
  while (encoder.encodeQueueSize > 0) await new Promise((resolve) => setTimeout(resolve, 1));
  assert.ok(encoder.maxQueue <= 4, `queue reached ${encoder.maxQueue}, above the limit of 4`);
});

test('offline video backpressure makes progress when the browser drains the queue without dequeue events', async () => {
  // Some browsers can drop the dequeue event for a drained frame; the bounded timer must notice the lower queue size.
  class SilentEncoder extends EventTarget {
    encodeQueueSize = 8;
    drainAfter = 3;
  }
  const encoder = new SilentEncoder();
  let rechecks = 0;
  const pending = waitForEncodeQueue(encoder, 4, () => { rechecks++; });
  setTimeout(() => { encoder.encodeQueueSize = 3; }, 25);
  await pending;
  assert.equal(encoder.encodeQueueSize, 3);
  assert.ok(rechecks >= 1);
});
