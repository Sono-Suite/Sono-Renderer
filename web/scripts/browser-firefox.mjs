import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { readFileSync, readdirSync, mkdirSync, mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { build } from 'esbuild';
import { createFrontendServer } from '../server.js';
const root=fileURLToPath(new URL('../',import.meta.url)), output=path.join(root,'artifacts');
mkdirSync(output,{recursive:true}); mkdirSync(path.join(root,'target'),{recursive:true});
await build({entryPoints:[path.join(root,'tests/browser-renderer.ts')],bundle:true,format:'esm',platform:'browser',target:'es2022',outfile:path.join(output,'firefox-verification.js')});
const worker=readdirSync(path.join(root,'build/_app/immutable/workers')).find((file)=>file.startsWith('renderer.worker-'));
const references=JSON.parse(readFileSync(path.join(output,'desktop-horizon/reference.json'),'utf8')).modes[0].frames;
const hudReferences=JSON.parse(readFileSync(path.join(output,'desktop-horizon-hud/reference.json'),'utf8')).modes[0].frames;
const endReferences=JSON.parse(readFileSync(path.join(output,'desktop-horizon-end/reference.json'),'utf8')).modes[0].frames;
let received;
const app=createFrontendServer(), handler=app.listeners('request')[0];
const fixtures=path.resolve(root,'../TestingSuite/Horizon');
const server=createServer((request,response)=>{
  const pathname=decodeURIComponent(new URL(request.url,'http://localhost').pathname);
  const send=(type,bytes)=>{response.writeHead(200,{'Content-Type':type,'Cache-Control':'no-store'});response.end(bytes);};
  if(pathname==='/__test__/result'&&request.method==='POST'){
    let body='';request.on('data',(chunk)=>{body+=chunk;if(body.length>4*1024*1024)request.destroy();});request.on('end',()=>{try{received=JSON.parse(body);send('text/plain','ok');}catch{response.writeHead(400);response.end();}});return;
  }
  if(pathname==='/__test__/index.html')return send('text/html',`<!doctype html><script type="module">
    await import('/__test__/firefox-verification.js');
    try { const result=await globalThis.rendererVerification; await fetch('/__test__/result',{method:'POST',body:JSON.stringify(result)}); }
    catch(error) { await fetch('/__test__/result',{method:'POST',body:JSON.stringify({error:String(error),stack:error?.stack})}); }
  </script>`);
  if(pathname==='/__test__/firefox-verification.js')return send('text/javascript',readFileSync(path.join(output,'firefox-verification.js')));
  if(pathname==='/__test__/config')return send('application/json',JSON.stringify({worker:`/_app/immutable/workers/${worker}`,references,hudReferences,endReferences}));
  if(pathname==='/__test__/presentation.zip')return send('application/zip',readFileSync(path.join(output,'horizon-presentation.zip')));
  for(const [prefix,directory] of [['/__test__/fixture/',fixtures],['/__test__/reference/',path.join(output,'desktop-horizon')],['/__test__/hud-reference/',path.join(output,'desktop-horizon-hud')],['/__test__/end-reference/',path.join(output,'desktop-horizon-end')]]){
    if(pathname.startsWith(prefix)){const file=path.resolve(directory,pathname.slice(prefix.length));if(!file.startsWith(directory+path.sep)){response.writeHead(404);return response.end();}return send(file.endsWith('.png')?'image/png':'application/octet-stream',readFileSync(file));}
  }
  handler(request,response);
});
await new Promise((resolve)=>server.listen(0,'127.0.0.1',resolve));
const profile=mkdtempSync(path.join(root,'target/firefox-verify-'));
const browser=spawn('C:\\Program Files\\Mozilla Firefox\\firefox.exe',['-headless','-no-remote','-profile',profile,`http://127.0.0.1:${server.address().port}/__test__/index.html`],{stdio:'ignore',windowsHide:true,env:{...process.env,MOZ_CRASHREPORTER_DISABLE:'1',MOZ_CRASHREPORTER_NO_REPORT:'1',TEMP:profile,TMP:profile,LOCALAPPDATA:profile}});
try{
  for(let attempt=0;attempt<960&&!received;attempt++)await delay(250);
  if(!received)throw new Error('Firefox did not return the renderer verification report.');
  for(const [field,file] of [['encoded','firefox-horizon-offline.webm'],['encodedTrim','firefox-horizon-trimmed.webm'],['encodedSync','firefox-horizon-sync.webm'],['encodedGpu','firefox-horizon-webgpu.webm'],['hudImage','firefox-browser-hud.png']]){
    if(received[field]){writeFileSync(path.join(output,file),Buffer.from(received[field],'base64'));delete received[field];}
  }
  writeFileSync(path.join(output,'firefox-full-verification.json'),JSON.stringify(received,null,2));
  console.log(JSON.stringify(received,null,2));
  if(received.error||received.comparisons.some((result)=>result.pixelMismatchCount!==0)||received.hudComparisons.some((result)=>result.cpu.pixelMismatchCount!==0))process.exitCode=1;
}finally{
  browser.kill();server.closeAllConnections();server.close();
  if(!profile.startsWith(path.join(root,'target')+path.sep))throw new Error('Firefox profile escaped /web/target.');
  for(let attempt=0;attempt<40;attempt++){try{rmSync(profile,{recursive:true,force:true});break;}catch(error){if(attempt===39)throw error;await delay(250);}}
}
