// Test-only native decoders validate browser-created artifacts. The application
// never invokes these tools and does not require a backend or FFmpeg.
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';
const root = fileURLToPath(new URL('../', import.meta.url));
const tools = path.resolve(root, '../dependencies/ffmpeg/8.1');
const artifacts = path.join(root, 'artifacts');
const references = JSON.parse(readFileSync(path.join(artifacts, 'desktop-horizon/reference.json'), 'utf8')).modes[0].frames;
function run(binary, args) {
  const result = spawnSync(path.join(tools, binary + '.exe'), args, { cwd: root, maxBuffer: 128 * 1024 * 1024, windowsHide: true, env: { ...process.env, TEMP: path.join(root, 'target'), TMP: path.join(root, 'target') } });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${binary}: ${result.stderr.toString()}`);
  return result.stdout;
}
const reports = [];
const prefix = process.argv[2] ?? '';
if (!['','firefox-'].includes(prefix)) throw new Error('Expected an empty or firefox- artifact prefix.');
const cases = [['horizon-offline.webm',120,2,0],['horizon-trimmed.webm',60,1,30],['horizon-sync.webm',60,1,0]];
if(existsSync(path.join(artifacts,prefix+'horizon-webgpu.webm')))cases.push(['horizon-webgpu.webm',30,0.5,0,false,true]);
for (const [basename, expectedFrames, duration, startFrame, expectAudio=true, hud=false] of cases) {
  const filename = prefix + basename;
  const file = path.join(artifacts, filename);
  if (!existsSync(file)) throw new Error(`Generate ${filename} with browser-check.mjs first.`);
  const metadata = JSON.parse(run('ffprobe', ['-v','error','-show_streams','-show_format','-show_packets','-count_frames','-of','json',file]).toString());
  const video = metadata.streams.find((stream) => stream.codec_type === 'video');
  const audio = metadata.streams.find((stream) => stream.codec_type === 'audio');
  assert.ok(['vp9','vp8'].includes(video.codec_name));
  assert.equal(video.width,320); assert.equal(video.height,180);
  assert.equal(Number(video.nb_read_frames),expectedFrames);
  assert.equal(video.r_frame_rate,'60/1');
  assert.equal(Number(metadata.format.duration),duration);
  if(expectAudio)assert.equal(audio?.codec_name,'opus');else assert.equal(audio,undefined);
  for (const stream of metadata.streams) {
    const packets = metadata.packets.filter((packet) => packet.stream_index === stream.index);
    for (let index = 1; index < packets.length; index++) assert.ok(Number(packets[index].pts_time) > Number(packets[index-1].pts_time), `Non-monotonic ${stream.codec_type} timestamps in ${filename}`);
    if(stream.codec_type==='audio')for(let index=1;index<packets.length;index++)assert.ok(Math.abs(Number(packets[index].pts_time)-Number(packets[index-1].pts_time)-Number(packets[index-1].duration_time))<=0.000001,`Discontinuous Opus packet clock in ${filename}`);
    if(stream.codec_type==='video')for(let index=0;index<packets.length;index++)assert.ok(Math.abs(Number(packets[index].pts_time)-index/60)<=0.00000051,`Video frame is off its fixed timeline in ${filename}`);
  }
  const rgb = run('ffmpeg', ['-v','error','-i',file,'-map','0:v:0','-pix_fmt','rgb24','-f','rawvideo','pipe:1']);
  const frameBytes = 320*180*3;
  assert.equal(rgb.length,expectedFrames*frameBytes);
  const hashes = new Set();
  let nonBlackFrames = 0;
  for (let frame = 0; frame < expectedFrames; frame++) {
    const bytes = rgb.subarray(frame*frameBytes,(frame+1)*frameBytes);
    hashes.add(createHash('sha256').update(bytes).digest('hex'));
    if (bytes.some((value) => value !== 0)) nonBlackFrames++;
  }
  assert.equal(nonBlackFrames,expectedFrames);
  assert.ok(hashes.size > 1,'Decoded export contains repeated placeholder frames.');
  const referenceDirectory=hud?'desktop-horizon-hud':'desktop-horizon';
  const selectedReferences=hud?JSON.parse(readFileSync(path.join(artifacts,referenceDirectory,'reference.json'),'utf8')).modes[0].frames:references;
  const reference = selectedReferences.find((entry) => entry.frame_index === startFrame);
  const expected = run('ffmpeg',['-v','error','-i',path.join(artifacts,referenceDirectory,reference.png_file),'-pix_fmt','rgb24','-f','rawvideo','pipe:1']);
  let error = 0;
  for (let index=0;index<frameBytes;index++) error += Math.abs(rgb[index]-expected[index]);
  const decodedFirstFrameMae = error/frameBytes;
  assert.ok(decodedFirstFrameMae < 5,`Decoded video does not resemble its genuine Watch reference: MAE=${decodedFirstFrameMae}`);
  const pcm = audio?run('ffmpeg',['-v','error','-i',file,'-map','0:a:0','-ac','2','-ar','48000','-f','f32le','pipe:1']):Buffer.alloc(0);
  const sampleFrames = pcm.length/8;
  if(audio)assert.equal(sampleFrames,Math.round(duration*48000),'Encoded audio does not end on the requested sample boundary.');
  const report = { filename, codec: video.codec_name, width: video.width, height: video.height, frames: expectedFrames, fps:60, duration, audioCodec: audio?.codec_name??null, audioSampleFrames: sampleFrames, monotonicTimestamps: true, nonBlackFrames, distinctDecodedFrames: hashes.size, decodedFirstFrameMae };
  if (basename === 'horizon-sync.webm') {
    const samples = new Float32Array(pcm.buffer,pcm.byteOffset,pcm.length/4);
    const active = [];
    for (let start=0;start<sampleFrames;start+=48) {
      let energy=0;
      for(let index=start;index<Math.min(start+48,sampleFrames);index++) energy += samples[index*2]**2;
      if(Math.sqrt(energy/48)>0.05) active.push(start/48000);
    }
    assert.ok(active.length);
    report.pulseStart = active[0]; report.pulseEnd = active.at(-1)+0.001;
    report.pulseStartErrorMs = (report.pulseStart-0.15)*1000;
    report.pulseEndErrorMs = (report.pulseEnd-0.25)*1000;
    assert.ok(Math.abs(report.pulseStartErrorMs)<=5 && Math.abs(report.pulseEndErrorMs)<=5,'Known BGM pulse is not aligned to Watch time + bgmOffset.');
  }
  reports.push(report);
}
writeFileSync(path.join(artifacts,prefix+'video-validation.json'),JSON.stringify(reports,null,2));
console.log(JSON.stringify(reports,null,2));
