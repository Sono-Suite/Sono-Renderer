import assert from 'node:assert/strict';
import test from 'node:test';
import { exportPhases, frameRenderEtaSeconds, watchdogDiagnostic, workflowStepCount } from '../src/lib/renderer/export-progress.ts';
import { exportManager } from '../src/lib/renderer/export-manager.ts';
import type { ExportResult, ExportTelemetry } from '../src/lib/renderer/export-types.ts';

test('export progress names each lifecycle phase explicitly', () => {
  assert.deepEqual(exportPhases, ['preparation','rendering','encoder-flush','video-encoding','audio-encoding','muxing','finalization','file-delivery','completed','failed','cancelled']);
  assert.equal(workflowStepCount(false,'direct',true),7);
  assert.equal(workflowStepCount(true,'ffmpeg-audio',true),10);
  assert.equal(workflowStepCount(true,'ffmpeg-remux',true),9);
});

test('frame ETA is unknown outside active rendering and never zero after the last frame', () => {
  assert.equal(frameRenderEtaSeconds('rendering',300,600,30),10);
  assert.equal(frameRenderEtaSeconds('rendering',600,600,30),null);
  assert.equal(frameRenderEtaSeconds('audio-encoding',600,600,30),null);
  assert.equal(frameRenderEtaSeconds('muxing',600,600,30),null);
});

test('quiet phase watchdog reports bounded diagnostics and never cancels a job', () => {
  assert.equal(watchdogDiagnostic(14999,0),undefined);
  const first=watchdogDiagnostic(15000,0)!;
  assert.equal(first.warningCount,1);
  assert.match(first.message,/will not be cancelled automatically/);
  assert.equal(watchdogDiagnostic(30000,1)?.warningCount,2);
  assert.equal(watchdogDiagnostic(45000,2)?.warningCount,3);
  assert.equal(watchdogDiagnostic(900000,3),undefined);
});

test('delivery is a separate phase and completion records the handed-off file', () => {
  const previous=exportManager.state;
  const blob=new Blob(['verified fixture']);
  const telemetry:ExportTelemetry={phase:'file-delivery',frames:0,totalFrames:1,chartTime:0,frameProgress:0,workflowStep:9,workflowSteps:9,phaseProgress:null,phaseElapsedMs:20,lastProgressElapsedMs:0,elapsedMs:2500,throughput:0,etaSeconds:null,phaseTimingsMs:{'file-delivery':20},workerStatus:'delivering',outputBytes:blob.size,diagnostics:{watchdogWarnings:0},evaluationMs:0,rasterMs:0,encodingMs:0};
  const result:ExportResult={blob,frames:0,duration:1,codec:'avc',audio:true,extension:'mp4',warnings:[],telemetry,range:{start:0,end:1,leadIn:0,policy:'unit test'}};
  try {
    exportManager.state={running:false,telemetry,result};
    exportManager.markDelivered('Browser download requested',blob.size);
    assert.equal(exportManager.state.telemetry?.phase,'completed');
    assert.equal(exportManager.state.telemetry?.diagnostics.deliveryStatus,'Browser download requested');
    assert.equal(exportManager.state.telemetry?.diagnostics.deliveredBytes,blob.size);
    assert.equal(exportManager.state.result?.blob,blob);
  } finally {
    exportManager.state=previous;
  }
});
