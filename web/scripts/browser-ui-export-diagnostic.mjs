import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:http';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, existsSync, writeFileSync, statSync, copyFileSync, createReadStream } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import os from 'node:os';
import { createFrontendServer } from '../server.js';

const root=fileURLToPath(new URL('../',import.meta.url)),artifacts=path.join(root,'artifacts'),fixtures=path.resolve(root,'../TestingSuite/Horizon');
mkdirSync(path.join(root,'target'),{recursive:true});mkdirSync(artifacts,{recursive:true});
const runId=new Date().toISOString().replaceAll(':','-'),downloadDir=mkdtempSync(path.join(artifacts,'ui-ffmpeg-downloads-')),profile=mkdtempSync(path.join(root,'target','ui-ffmpeg-profile-'));
const app=createFrontendServer(),handler=app.listeners('request')[0],server=createServer((req,res)=>{
  const pathname=decodeURIComponent(new URL(req.url,'http://localhost').pathname);
  if(pathname.startsWith('/__ui_fixture/')){const name=pathname.slice('/__ui_fixture/'.length),file=path.resolve(fixtures,name);if(!file.startsWith(fixtures+path.sep)||!existsSync(file)){res.writeHead(404);res.end();return;}res.writeHead(200,{'Content-Type':'application/octet-stream'});res.end(readFileSync(file));return;}
  if(pathname.startsWith('/__ui_output/')){const name=pathname.slice('/__ui_output/'.length),file=path.resolve(downloadDir,name);if(!file.startsWith(downloadDir+path.sep)||!existsSync(file)){res.writeHead(404);res.end();return;}const size=statSync(file).size,range=/^bytes=(\d*)-(\d*)$/.exec(String(req.headers.range??''));let start=0,end=size-1;if(range){start=range[1]?Number(range[1]):0;end=range[2]?Math.min(Number(range[2]),size-1):size-1;if(start>end||start>=size){res.writeHead(416,{'Content-Range':`bytes */${size}`});res.end();return;}res.writeHead(206,{'Content-Type':'video/mp4','Accept-Ranges':'bytes','Content-Range':`bytes ${start}-${end}/${size}`,'Content-Length':end-start+1});createReadStream(file,{start,end}).pipe(res);return;}res.writeHead(200,{'Content-Type':'video/mp4','Accept-Ranges':'bytes','Content-Length':size});createReadStream(file).pipe(res);return;}
  handler(req,res);
});
await new Promise((resolve)=>server.listen(0,'127.0.0.1',resolve));
const origin=`http://127.0.0.1:${server.address().port}`,binary=process.env.SONO_BROWSER??'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';
const browser=spawn(binary,['--headless=new','--no-first-run','--no-default-browser-check','--autoplay-policy=no-user-gesture-required','--remote-debugging-port=0','--remote-allow-origins=*',`--user-data-dir=${profile}`,`${origin}/renderer`],{stdio:'ignore',windowsHide:true,env:{...process.env,TEMP:profile,TMP:profile,LOCALAPPDATA:profile}});
let socket,browserSocket;
const report={runId,browser:binary,host:{platform:os.platform(),cpu:os.cpus()[0]?.model},downloadDir,configured:{container:'mp4',videoCodec:'H.264',pipeline:'WebCodecs H.264 + FFmpeg AAC with video copy',hardwareAcceleration:'no-preference',durationSeconds:10,fps:60,includeAudio:true,audioBitrate:192000,videoBitrate:24000000,uiDefaultWidth:960,uiDefaultHeight:540},cases:[]};
try{
  for(let i=0;i<120&&!existsSync(path.join(profile,'DevToolsActivePort'));i++)await delay(250);
  const port=readFileSync(path.join(profile,'DevToolsActivePort'),'utf8').split('\n')[0],targets=await fetch(`http://127.0.0.1:${port}/json/list`).then(r=>r.json()),page=targets.find(x=>x.type==='page');
  socket=new WebSocket(page.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{socket.onopen=resolve;socket.onerror=reject;});
  let id=0;const pending=new Map();socket.onmessage=({data})=>{const msg=JSON.parse(data),p=pending.get(msg.id);if(p){pending.delete(msg.id);msg.error?p.reject(new Error(msg.error.message)):p.resolve(msg.result);}};
  const send=(method,params={})=>new Promise((resolve,reject)=>{const current=++id;pending.set(current,{resolve,reject});socket.send(JSON.stringify({id:current,method,params}));});
  const evaluate=async(expression)=>{const value=await send('Runtime.evaluate',{expression,awaitPromise:true,returnByValue:true});if(value.exceptionDetails)throw new Error(value.exceptionDetails.exception?.description??value.exceptionDetails.text);return value.result.value;};
  const probeBrowserVideo=(filename)=>evaluate(`(async()=>{const video=document.createElement('video');video.muted=true;video.playsInline=true;video.preload='auto';video.style.cssText='position:fixed;left:0;top:0;width:16px;height:9px;opacity:.01;pointer-events:none';document.body.appendChild(video);try{await new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('Timed out loading downloaded video metadata')),20000);video.addEventListener('loadedmetadata',()=>{clearTimeout(timer);resolve()},{once:true});video.addEventListener('error',()=>{clearTimeout(timer);reject(Error('HTMLVideoElement rejected downloaded MP4: '+(video.error?.code??'unknown')) )},{once:true});video.src=${JSON.stringify(`${origin}/__ui_output/${encodeURIComponent(filename)}`)}});await video.play();const firstFrame=await new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('Timed out decoding the first downloaded video frame')),15000);if(video.requestVideoFrameCallback)video.requestVideoFrameCallback((now,frame)=>{clearTimeout(timer);resolve({mediaTime:frame.mediaTime,presentedFrames:frame.presentedFrames})});else video.addEventListener('loadeddata',()=>{clearTimeout(timer);resolve({mediaTime:video.currentTime,presentedFrames:1})},{once:true})});return{firstFrameDecoded:true,firstFrame,width:video.videoWidth,height:video.videoHeight,duration:video.duration,readyState:video.readyState,playing:!video.paused}}finally{video.pause();video.remove()}})()`);
  const browserVersion=await fetch(`http://127.0.0.1:${port}/json/version`).then(r=>r.json());browserSocket=new WebSocket(browserVersion.webSocketDebuggerUrl);await new Promise((resolve,reject)=>{browserSocket.onopen=resolve;browserSocket.onerror=reject;});
  let bid=0;const bp=new Map();browserSocket.onmessage=({data})=>{const msg=JSON.parse(data),p=bp.get(msg.id);if(p){bp.delete(msg.id);msg.error?p.reject(new Error(msg.error.message)):p.resolve(msg.result);}};
  const browserSend=(method,params={})=>new Promise((resolve,reject)=>{const current=++bid;bp.set(current,{resolve,reject});browserSocket.send(JSON.stringify({id:current,method,params}));});
  await send('Runtime.enable');await send('Page.enable');await browserSend('Browser.setDownloadBehavior',{behavior:'allow',downloadPath:downloadDir});
  const wait=async(predicate,label,timeout=120000)=>{const started=Date.now();while(Date.now()-started<timeout){const value=await predicate();if(value)return value;await delay(200);}throw new Error(`Timed out waiting for ${label}: ${String(await evaluate('document.body.innerText')).slice(-1200)}`);};
  await wait(()=>evaluate('document.querySelectorAll("input[type=file]").length>=4'),'renderer route and four local file inputs');
  const doc=await send('DOM.getDocument'),inputs=await send('DOM.querySelectorAll',{nodeId:doc.root.nodeId,selector:'input[type=file]'});
  for(const [index,name] of ['Horizon.zip','dreamer.json.gz','project(1).scp','dreamer.mp3'].entries())await send('DOM.setFileInputFiles',{nodeId:inputs.nodeIds[index],files:[path.join(fixtures,name)]});
  const setControl=(label,value)=>evaluate(`(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.querySelector('span')?.textContent.trim()===${JSON.stringify(label)});const c=l?.querySelector('input,select');if(!c)throw Error('Missing control '+${JSON.stringify(label)});const p=c instanceof HTMLSelectElement?HTMLSelectElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(p,'value').set.call(c,${JSON.stringify(String(value))});c.dispatchEvent(new Event(c instanceof HTMLSelectElement?'change':'input',{bubbles:true}));c.dispatchEvent(new Event('change',{bubbles:true}));return c.value;})()`);
  const setCheckbox=(label,checked)=>evaluate(`(()=>{const l=[...document.querySelectorAll('label')].find(x=>x.textContent.includes(${JSON.stringify(label)}));const c=l?.querySelector('input[type=checkbox]');if(!c)throw Error('Missing checkbox '+${JSON.stringify(label)});c.checked=${checked};c.dispatchEvent(new Event('change',{bubbles:true}));return c.checked;})()`);
  await setControl('Container','mp4');await setControl('Encoding path','ffmpeg-audio');await setControl('Encoder preference','no-preference');await setControl('Start (seconds)',0);await setControl('End (seconds)',10);await setControl('Video bitrate',24000000);await setControl('Audio bitrate',192000);
  const snapshots=[];
  const snapshot=()=>evaluate(`(()=>{const e=document.querySelector('[data-export-telemetry]');const p=e?.querySelector('progress');return e?{phase:e.dataset.exportPhase,text:e.innerText,frameProgress:p?.value,workflow:e.querySelector('p')?.textContent,status:document.querySelector('p[role=alert]')?.textContent??'',saved:document.body.innerText.includes('Saved offline MP4:')}:null})()`);
  const exportAndCollect=async(name,timeout=240000)=>{
    console.log(`Starting actual Svelte UI case: ${name}`);
    const before=new Map(readdirSync(downloadDir).map(name=>{const stat=statSync(path.join(downloadDir,name));return[name,{size:stat.size,mtimeMs:stat.mtimeMs}]}));snapshots.length=0;
    await evaluate(`(()=>{globalThis.__sonoExportPhases=[];globalThis.__sonoPhaseObserver?.disconnect();const record=()=>{const phase=document.querySelector('[data-export-telemetry]')?.dataset.exportPhase;if(phase&&globalThis.__sonoExportPhases.at(-1)!==phase)globalThis.__sonoExportPhases.push(phase)};globalThis.__sonoPhaseObserver=new MutationObserver(record);globalThis.__sonoPhaseObserver.observe(document.documentElement,{attributes:true,childList:true,subtree:true,attributeFilter:['data-export-phase']});})()`);
    await evaluate(`(()=>{const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('Export offline MP4'));if(!b||b.disabled)throw Error('Export button unavailable');b.click();})()`);
    const started=Date.now();let current;
    let marker='';while(Date.now()-started<timeout){await delay(500);current=await snapshot();if(current){const sample={...current,atMs:Date.now()-started};snapshots.push(sample);const frame=sample.text?.match(/Rendered frames: (\d+)\/(\d+)/);const next=`${sample.phase}:${frame?.[1]??''}`;if(sample.phase!==marker.split(':')[0]||(frame&&Number(frame[1])%120===0&&next!==marker)){console.log(JSON.stringify({case:name,elapsedMs:sample.atMs,phase:sample.phase,frames:frame?.slice(1),phaseText:sample.text?.slice(0,500)}));marker=next;}}if(current?.phase==='completed'&&current.saved)break;if(current?.status)break;}
    const last=snapshots.at(-1),lastFrames=last?.text?.match(/Rendered frames: (\d+)\/(\d+)/),failed=['failed','cancelled'].includes(last?.phase)||Boolean(last?.status&&Number(lastFrames?.[1]??0)===0&&last?.phase!=='completed');
    let files=[],stable=0,lastCandidate='';for(let i=0;!failed&&i<120;i++){
      files=readdirSync(downloadDir).filter(f=>f.toLowerCase().endsWith('.mp4')&&!f.startsWith('validated-')&&!f.endsWith('.crdownload')).filter(f=>{const stat=statSync(path.join(downloadDir,f)),prior=before.get(f);return !prior||prior.size!==stat.size||prior.mtimeMs!==stat.mtimeMs;});
      if(files.length){const candidate=files.at(-1),stat=statSync(path.join(downloadDir,candidate)),fingerprint=`${candidate}:${stat.size}:${stat.mtimeMs}`;stable=fingerprint===lastCandidate?stable+1:0;lastCandidate=fingerprint;if(stable>=2)break;}
      await delay(250);
    }
    const observedPhases=await evaluate('globalThis.__sonoExportPhases??[]');
    const observed=new Set([...observedPhases,...snapshots.map(s=>s.phase).filter(Boolean)]);
    const phaseOrder=['preparation','rendering','encoder-flush','video-encoding','audio-encoding','muxing','finalization','file-delivery','completed','failed','cancelled'];
    const result={name,wallMs:Date.now()-started,framesAtLastSnapshot:snapshots.at(-1)?.text?.match(/Rendered frames: (\d+)\/(\d+)/)?.slice(1).map(Number),phaseHistory:phaseOrder.filter(phase=>observed.has(phase)),watchdogWarnings:Math.max(0,...snapshots.map(s=>Number(s.text.match(/Watchdog recorded (\d+)/)?.[1]??0))),fileNames:files,finalUi:snapshots.at(-1),snapshots};
    if(files.length){const source=path.join(downloadDir,files.at(-1)),stat=statSync(source),validated=path.join(downloadDir,`validated-${name.replace(/[^a-z0-9]+/gi,'-').toLowerCase()}.mp4`);copyFileSync(source,validated);result.file={path:validated,sourcePath:source,bytes:stat.size};}
    report.cases.push(result);writeFileSync(path.join(artifacts,'ui-ffmpeg-export-diagnostic.json'),JSON.stringify(report,null,2));return result;
  };
  report.browserVersion=browserVersion.Browser;
  report.cases.push({name:'settings-confirmed',values:await evaluate(`(()=>Object.fromEntries([...document.querySelectorAll('label')].map(l=>[l.querySelector('span')?.textContent.trim(),l.querySelector('input,select')?.value]).filter(([k])=>k)))()`)});
  const short=await exportAndCollect('exact-10-second-24Mbps-UI');
  report.cases=report.cases.filter(x=>x.name!=='exact-10-second-24Mbps-UI');report.cases.push({...short,snapshots:short.snapshots.map(({text,...s})=>({...s,text:text.slice(0,6000)}))});
  if(short.finalUi?.phase!=='completed'||!short.file)throw new Error(`Exact UI export did not complete and deliver a download. Phase=${short.finalUi?.phase}; ${short.finalUi?.status}`);
  const ffprobe=path.resolve(root,'../dependencies/ffmpeg/8.1/ffprobe.exe'),ffmpeg=path.resolve(root,'../dependencies/ffmpeg/8.1/ffmpeg.exe');
  const probe=spawnSync(ffprobe,['-v','error','-show_streams','-show_format','-count_frames','-of','json',short.file.path],{cwd:root,encoding:'utf8',maxBuffer:16*1024*1024,windowsHide:true});if(probe.status!==0)throw new Error(`Downloaded MP4 ffprobe failed: ${probe.stderr}`);
  const metadata=JSON.parse(probe.stdout),video=metadata.streams.find(x=>x.codec_type==='video'),audio=metadata.streams.find(x=>x.codec_type==='audio');
  const decode=spawnSync(ffmpeg,['-v','error','-i',short.file.path,'-f','null','-'],{cwd:root,encoding:'utf8',maxBuffer:16*1024*1024,windowsHide:true});if(decode.status!==0)throw new Error(`Downloaded MP4 decode failed: ${decode.stderr}`);
  const shortPlayback=await probeBrowserVideo(path.basename(short.file.path));
  report.cases.find(x=>x.name==='exact-10-second-24Mbps-UI').validation={container:metadata.format.format_name,videoCodec:video.codec_name,audioCodec:audio?.codec_name,frames:Number(video.nb_read_frames),duration:Number(metadata.format.duration),videoBitrate:Number(video.bit_rate),decoded:true,browserPlayback:shortPlayback};
  if(!shortPlayback.firstFrameDecoded||shortPlayback.width!==960||shortPlayback.height!==540||Math.abs(shortPlayback.duration-10)>.01)throw new Error('Downloaded short MP4 did not decode its expected first frame in Edge.');
  if(video.codec_name!=='h264'||audio?.codec_name!=='aac'||Number(video.nb_read_frames)!==600||Math.abs(Number(metadata.format.duration)-10)>.002)throw new Error('Downloaded exact-setting MP4 did not meet frame/container checks.');
  await setCheckbox('Export Entire Chart',true);
  const rangeGuard=await exportAndCollect('full-chart-at-24Mbps-guard',45000);
  report.cases.at(-1).result=rangeGuard.finalUi?.status??await evaluate('document.querySelector("[role=alert]")?.textContent');
  if(!report.cases.at(-1).result?.includes('128 MiB'))throw new Error(`Expected full-chart AAC compatibility memory guard, got: ${report.cases.at(-1).result}`);
  await setControl('Width',320);await setControl('Height',180);await setControl('Video bitrate',2000000);
  const full=await exportAndCollect('full-chart-2Mbps-UI',600000);
  const fullReport=report.cases.at(-1);if(full.finalUi?.phase!=='completed'||!full.file)throw new Error(`Full-chart UI export did not complete and deliver a file. Phase=${full.finalUi?.phase}; ${full.finalUi?.status}`);
  const fullProbe=spawnSync(ffprobe,['-v','error','-show_streams','-show_format','-count_frames','-of','json',full.file.path],{cwd:root,encoding:'utf8',maxBuffer:16*1024*1024,windowsHide:true});if(fullProbe.status!==0)throw new Error(`Full-chart ffprobe failed: ${fullProbe.stderr}`);
  const fullMeta=JSON.parse(fullProbe.stdout),fullVideo=fullMeta.streams.find(x=>x.codec_type==='video'),fullAudio=fullMeta.streams.find(x=>x.codec_type==='audio');
  const fullDecode=spawnSync(ffmpeg,['-v','error','-i',full.file.path,'-f','null','-'],{cwd:root,encoding:'utf8',maxBuffer:16*1024*1024,windowsHide:true});if(fullDecode.status!==0)throw new Error(`Full-chart MP4 decode failed: ${fullDecode.stderr}`);
  const fullPlayback=await probeBrowserVideo(path.basename(full.file.path));
  fullReport.validation={container:fullMeta.format.format_name,videoCodec:fullVideo.codec_name,audioCodec:fullAudio?.codec_name,frames:Number(fullVideo.nb_read_frames),duration:Number(fullMeta.format.duration),decoded:true,browserPlayback:fullPlayback};
  if(fullVideo.codec_name!=='h264'||fullAudio?.codec_name!=='aac'||Number(fullVideo.nb_read_frames)<7000)throw new Error('Full-chart file did not contain a playable complete chart export.');
  if(!fullPlayback.firstFrameDecoded||fullPlayback.width!==320||fullPlayback.height!==180||Math.abs(fullPlayback.duration-Number(fullMeta.format.duration))>.01)throw new Error('Downloaded full-chart MP4 did not decode its expected first frame in Edge.');
  writeFileSync(path.join(artifacts,'ui-ffmpeg-export-diagnostic.json'),JSON.stringify(report,null,2));
}finally{
  socket?.close();browserSocket?.close();browser.kill();server.closeAllConnections();server.close();
  if(!profile.startsWith(path.join(root,'target')+path.sep))throw new Error('Browser profile escaped web/target.');
  for(let i=0;i<30;i++){try{rmSync(profile,{recursive:true,force:true});break;}catch(error){if(i===29)throw error;await delay(250);}}
}
