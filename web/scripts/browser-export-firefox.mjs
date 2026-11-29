import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { readFileSync, writeFileSync, readdirSync, mkdirSync, mkdtempSync, rmSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import { createFrontendServer } from '../server.js';
const root=fileURLToPath(new URL('../',import.meta.url)),output=path.join(root,'artifacts');
mkdirSync(output,{recursive:true});
await build({entryPoints:[path.join(root,'tests/browser-export.ts')],bundle:true,format:'esm',platform:'browser',target:'es2022',outfile:path.join(output,'firefox-export-verification.js')});
const worker=readdirSync(path.join(root,'build/_app/immutable/workers')).find(name=>name.startsWith('export.worker-'));
const app=createFrontendServer(),handler=app.listeners('request')[0],fixtures=path.resolve(root,'../TestingSuite/Horizon');
let received;
const server=createServer((request,response)=>{
 const pathname=decodeURIComponent(new URL(request.url,'http://localhost').pathname);
 const send=(type,bytes)=>{response.writeHead(200,{'Content-Type':type});response.end(bytes);};
 if(pathname==='/__export__/result'&&request.method==='POST'){let body='';request.on('data',chunk=>{body+=chunk;if(body.length>8*1024*1024)request.destroy();});request.on('end',()=>{try{received=JSON.parse(body);send('text/plain','ok');}catch{response.writeHead(400);response.end();}});return;}
 if(pathname==='/__export__/index.html')return send('text/html',`<!doctype html><script>const NativeWorker=Worker;window.Worker=new Proxy(NativeWorker,{construct(target,args){if(String(args[0]).endsWith('/export.worker.ts'))args[0]='/_app/immutable/workers/${worker}';return new target(...args);}});</script><script type="module">
 await import('/__export__/test.js'); const reports=[];
 try { const test=await globalThis.exportTest;
 for(const spec of [{name:'firefox-worker-mp4',settings:{}},{name:'firefox-worker-webm',settings:{container:'webm',videoCodec:'vp9'}},{name:'firefox-worker-audio-pulse',settings:{pipeline:'ffmpeg-audio',pulse:true,bgmVolume:1,sfxVolume:0,end:1}},{name:'firefox-worker-software',settings:{pipeline:'ffmpeg-software',pulse:true,bgmVolume:1,sfxVolume:0,end:1}}]){
 test.start(spec.settings);let state;for(let n=0;n<480;n++){await new Promise(resolve=>setTimeout(resolve,250));state=test.snapshot();if(state.done)break;}
 if(!state.done)throw new Error('Firefox export timed out.');reports.push({name:spec.name,state,result:test.result(),remainingSpools:await test.spools()});
 } await fetch('/__export__/result',{method:'POST',body:JSON.stringify({browser:navigator.userAgent,reports})});
 }catch(error){await fetch('/__export__/result',{method:'POST',body:JSON.stringify({error:String(error),reports})});}
 </script>`);
 if(pathname==='/__export__/test.js')return send('text/javascript',readFileSync(path.join(output,'firefox-export-verification.js')));
 if(pathname==='/__export__/reference.png')return send('image/png',readFileSync(path.join(output,'desktop-horizon/interpreter-320x180/checkpoint-02-frame-00000030.png')));
 if(pathname.startsWith('/__export__/fixture/')){const file=path.resolve(fixtures,pathname.slice('/__export__/fixture/'.length));if(file.startsWith(fixtures+path.sep)&&existsSync(file))return send('application/octet-stream',readFileSync(file));response.writeHead(404);return response.end();}
 handler(request,response);
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const profile=mkdtempSync(path.join(root,'target/firefox-export-'));
const browser=spawn('C:\\Program Files\\Mozilla Firefox\\firefox.exe',['-headless','-no-remote','-profile',profile,`http://127.0.0.1:${server.address().port}/__export__/index.html`],{stdio:'ignore',windowsHide:true,env:{...process.env,MOZ_CRASHREPORTER_DISABLE:'1',MOZ_CRASHREPORTER_NO_REPORT:'1',TEMP:profile,TMP:profile,LOCALAPPDATA:profile}});
try{
 for(let i=0;i<960&&!received;i++)await delay(250);
 if(!received)throw new Error('Firefox did not return an export report.');
 for(const test of received.reports??[]){if(test.result){writeFileSync(path.join(output,`${test.name}.${test.result.extension}`),Buffer.from(test.result.encoded,'base64'));delete test.result.encoded;}if(test.state.error&&!(test.name==='firefox-worker-mp4'&&/unavailable|supported/i.test(test.state.error)))process.exitCode=1;if(test.remainingSpools?.length)process.exitCode=1;}
 writeFileSync(path.join(output,'firefox-export-verification.json'),JSON.stringify(received,null,2));console.log(JSON.stringify(received,null,2));if(received.error)process.exitCode=1;
}finally{browser.kill();server.closeAllConnections();server.close();if(!profile.startsWith(path.join(root,'target')+path.sep))throw new Error('Firefox profile escaped web/target.');for(let i=0;i<40;i++){try{rmSync(profile,{recursive:true,force:true});break;}catch(error){if(i===39)throw error;await delay(250);}}}
