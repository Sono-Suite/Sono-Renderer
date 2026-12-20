import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
const root=fileURLToPath(new URL('../',import.meta.url)), artifacts=path.join(root,'artifacts');
function run(name,args){const tool=process.env.SONO_FFPROBE_PATH&&name==='ffprobe'?process.env.SONO_FFPROBE_PATH:process.env.SONO_FFMPEG_PATH&&name==='ffmpeg'?process.env.SONO_FFMPEG_PATH:path.resolve(root,'../dependencies/ffmpeg/8.1',`${name}.exe`);const result=spawnSync(tool,args,{cwd:root,maxBuffer:128*1024*1024,windowsHide:true,env:{...process.env,TEMP:path.join(root,'target/test-tmp'),TMP:path.join(root,'target/test-tmp')}});if(result.error)throw result.error;if(result.status!==0)throw new Error(result.stderr.toString());return result.stdout;}
const checks=[];
for(const group of process.argv.length>2?process.argv.slice(2):['short','pulse','full','full-webm','lifecycle','benchmark','rates','firefox']){
 const reportPath=path.join(artifacts,`${group}-export-verification.json`);assert.ok(existsSync(reportPath),`Missing ${group} browser run`);
 const parsed=JSON.parse(readFileSync(reportPath,'utf8')),tests=group==='firefox'?parsed.reports:parsed;assert.equal(tests.length,({short:4,pulse:2,full:1,'full-webm':1,lifecycle:6,benchmark:12,rates:1,firefox:4})[group]);
 for(const test of tests){
  const expected=test.result;if(!expected){if(test.name==='firefox-worker-mp4'){assert.match(test.state.error,/audio encoder is unavailable/);continue;}assert.equal(test.name,'worker-cancel');assert.match(test.state.error,/abort|cancel/i);assert.equal(test.state.telemetry.workerStatus,'cancelled');continue;}
  assert.equal(test.state.error,undefined,'Browser execution/decode failed despite an artifact being generated.');
  const file=path.join(artifacts,`${test.name}.${expected.extension}`);
  const probe=JSON.parse(run('ffprobe',['-v','error','-show_streams','-show_packets','-show_format','-count_frames','-of','json',file]));
  const video=probe.streams.find(s=>s.codec_type==='video'),audio=probe.streams.find(s=>s.codec_type==='audio');
  assert.equal(Number(video.nb_read_frames),expected.frames);
  const fps=Number(video.r_frame_rate.split('/')[0])/Number(video.r_frame_rate.split('/')[1]);assert.equal(fps,test.settings?.fps??60);
  assert.equal(video.width,test.name==='worker-tab-switch'?640:320);assert.equal(video.height,test.name==='worker-tab-switch'?360:180);
  const wantedSamples=Math.ceil(expected.duration*48000-1e-8),presentationEnd=expected.audio?Math.max(expected.duration,wantedSamples/48000):expected.duration;
  assert.ok(Math.abs(Number(probe.format.duration)-presentationEnd)<=0.000001,'Container duration differs from sample-quantized presentation interval.');
  assert.ok(probe.format.format_name.includes(expected.extension==='mp4'?'mp4':'webm'),'Incorrect container');
  assert.equal(video.codec_name,expected.extension==='mp4'?'h264':'vp9');
  if(expected.audio)assert.equal(audio.codec_name,expected.extension==='mp4'?'aac':'opus');
  for(const stream of probe.streams){const packets=probe.packets.filter(p=>p.stream_index===stream.index);for(let i=1;i<packets.length;i++)assert.ok(Number(packets[i].pts_time)>Number(packets[i-1].pts_time),`Nonmonotonic ${stream.codec_type}`);if(stream.codec_type==='video')packets.forEach((p,i)=>assert.ok(Math.abs(Number(p.pts_time)-i/fps)<0.0000011,'Video clock drift'));}
  // Decode every frame while keeping only per-frame hashes, never an entire raw movie.
  const hashes=run('ffmpeg',['-v','error','-i',file,'-map','0:v:0','-pix_fmt','rgb24','-f','framemd5','pipe:1']).toString().split(/\r?\n/).filter(line=>line&&!line.startsWith('#')).map(line=>line.split(',').at(-1).trim());
  assert.equal(hashes.length,expected.frames);assert.ok(new Set(hashes).size>1,'Repeated placeholder output');
  const black=createHash('md5').update(Buffer.alloc(video.width*video.height*3)).digest('hex');assert.ok(!hashes.includes(black),'Black decoded frame');
  const samples=expected.audio?run('ffmpeg',['-v','error','-i',file,'-map','0:a:0','-ac','2','-ar','48000','-f','f32le','pipe:1']):Buffer.alloc(0);
  const decodedSamples=samples.length/8,wanted=Math.ceil(expected.duration*48000-1e-8);
  let presentedSamples=decodedSamples;
  if(audio?.codec_name==='aac'){
    assert.equal(audio.time_base,'1/48000');presentedSamples=Number(audio.duration_ts);assert.equal(presentedSamples,wanted,'AAC presentation duration mismatch');
    // AAC contains complete 1024-sample coded blocks. Some CLI decoders emit
    // the padded suffix beyond MP4's declared presentation end. Report both.
    assert.ok(decodedSamples>=wanted&&decodedSamples-wanted<1024,'Unexpected AAC padding beyond one coded block');
  }else if(audio)assert.equal(decodedSamples,wanted,'Opus sample boundary mismatch');
  const checked={name:test.name,container:probe.format.format_name,codec:video.codec_name,audioCodec:audio?.codec_name,frames:hashes.length,fps,width:video.width,height:video.height,duration:Number(probe.format.duration),distinctFrames:new Set(hashes).size,decodedAudioSamples:decodedSamples,presentedAudioSamples:presentedSamples,aacPaddedSamples:decodedSamples-presentedSamples,monotonicTimestamps:true};
  if(test.name.includes('pulse')||test.name==='firefox-worker-software'){
    const pcm=new Float32Array(samples.buffer,samples.byteOffset,samples.length/4),active=[];
    for(let at=0;at<Math.min(wanted,pcm.length/2);at+=48){let energy=0;for(let n=at;n<Math.min(at+48,wanted);n++)energy+=pcm[n*2]**2;if(Math.sqrt(energy/48)>.05)active.push(at/48000);}
    checked.pulseStart=active[0];checked.pulseEnd=active.at(-1)+.001;assert.ok(Math.abs(checked.pulseStart-.2)<=.005&&Math.abs(checked.pulseEnd-.3)<=.005,'AAC/Opus compatibility audio shift');
  }
  if(expected.ffmpeg?.videoCopied){const args=expected.ffmpeg.arguments;assert.ok(args.some((value,index)=>(value==='-c'||value==='-c:v')&&args[index+1]==='copy'),'Video-copy path did not request stream copying');checked.videoCopyArguments=true;}
  if(test.name==='worker-full'||test.name==='worker-full-webm'){
    const referenceRoot=path.join(artifacts,'desktop-horizon-end');const references=JSON.parse(readFileSync(path.join(referenceRoot,'reference.json'))).modes[0].frames;
    checked.tailReferenceMae=[];
    for(const reference of references){const index=Math.round(expected.range.leadIn*fps)+reference.frame_index;const matrix=video.color_space==='bt709'?',scale=in_color_matrix=bt709':'';const frame=run('ffmpeg',['-v','error','-i',file,'-vf',`select=eq(n\\,${index})${matrix}`,'-frames:v','1','-pix_fmt','rgb24','-f','rawvideo','pipe:1']);const png=run('ffmpeg',['-v','error','-i',path.join(referenceRoot,reference.png_file),'-pix_fmt','rgb24','-f','rawvideo','pipe:1']);assert.equal(frame.length,png.length);let error=0;for(let i=0;i<frame.length;i++)error+=Math.abs(frame[i]-png[i]);const mae=error/frame.length;assert.ok(mae<5,'Full-chart output diverges from genuine native tail using declared matrix');checked.tailReferenceMae.push({chartFrame:reference.frame_index,outputFrame:index,mae,matrix:video.color_space});}
  }
  checks.push(checked);console.log(JSON.stringify(checked));
 }
}
writeFileSync(path.join(artifacts,'worker-artifact-validation.json'),JSON.stringify(checks,null,2));
