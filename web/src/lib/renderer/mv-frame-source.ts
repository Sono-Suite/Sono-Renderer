import { ALL_FORMATS, BlobSource, Input, UrlSource, VideoSampleSink, type VideoSample } from 'mediabunny';

export type MvSource = File | string;

export type MvFrameRenderer = {
  set_mv_frame_rgba(width: number, height: number, rgba: Uint8Array, brightnessPercent: number): void;
  set_mv_frame_metadata(width: number, height: number): void;
  clear_mv_frame(): void;
};

export type MvFrameResult = {
  present: boolean;
  decodeMs: number;
  compositeMs: number;
  frameBytes: number;
  gpuCanvas?: OffscreenCanvas;
  gpuSource?: VideoFrame | OffscreenCanvas;
  gpuVideoFrame?: VideoFrame;
  gpuWidth?: number;
  gpuHeight?: number;
  fallbackToCanvas?: () => OffscreenCanvas;
  changed: boolean;
  frameToken: number;
};

export function canUseDirectVideoFrame(sample: {
  toVideoFrame?: () => VideoFrame;
  rotation?: number;
  flip?: boolean;
  hasAlpha?: boolean | null;
  codedWidth: number;
  codedHeight: number;
  displayWidth: number;
  displayHeight: number;
}): boolean {
  if (typeof VideoFrame === 'undefined' || typeof sample.toVideoFrame !== 'function') return false;
  if ((sample.rotation ?? 0) !== 0 || sample.flip || sample.hasAlpha === true) return false;
  const { codedWidth: cw, codedHeight: ch, displayWidth: dw, displayHeight: dh } = sample;
  if (!Number.isFinite(cw) || !Number.isFinite(ch) || !Number.isFinite(dw) || !Number.isFinite(dh)) return false;
  if (cw <= 0 || ch <= 0 || dw <= 0 || dh <= 0) return false;
  if (dw !== cw || dh !== ch) return false;
  if (dw > 4096 || dh > 4096 || dw * dh > 16_777_216) return false;
  return true;
}

/** Furthest a forward step may reach before seeking is cheaper than decoding everything in between. */
export const SEQUENTIAL_REACH_SECONDS = 1;

export function mvSampleCacheKey(timestamp: number, width: number, height: number, brightnessPercent: number): string {
  return `${timestamp}:${width}x${height}:${brightnessPercent}`;
}

export function fitMvFrameSize(sourceWidth: number, sourceHeight: number, targetWidth: number, targetHeight: number) {
  if (![sourceWidth, sourceHeight, targetWidth, targetHeight].every(Number.isFinite) || sourceWidth <= 0 || sourceHeight <= 0 || targetWidth <= 0 || targetHeight <= 0) {
    throw new Error('MV video or output dimensions are invalid.');
  }
  const scale = Math.min(targetWidth / sourceWidth, targetHeight / sourceHeight);
  return {
    width: Math.max(1, Math.round(sourceWidth * scale)),
    height: Math.max(1, Math.round(sourceHeight * scale))
  };
}

/**
 * Owns one demuxer/decoder and one current VideoSample. It asks WebCodecs for
 * chart-time samples on demand; it never stores a sequence of raw frames.
 */
export class MvFrameSource {
  private input?: Input;
  private sink?: VideoSampleSink;
  private current?: VideoSample;
  private sequentialSamples?: AsyncGenerator<VideoSample, void, unknown>;
  private nextSequentialSample?: Promise<IteratorResult<VideoSample, void>>;
  private prefetchedSample?: VideoSample;
  private origin = 0;
  private lastOutput = '';
  private lastMvKey = '';
  private mvFrameToken = 0;
  private currentFrameBytes = 0;
  private lastVideoFrameDirect = false;
  private lastGpuWidth = 0;
  private lastGpuHeight = 0;
  private canvas?: OffscreenCanvas;
  private context?: OffscreenCanvasRenderingContext2D | null;
  private disposed = false;

  async load(source: MvSource): Promise<void> {
    await this.dispose();
    this.disposed = false;
    if (typeof VideoDecoder === 'undefined' || typeof OffscreenCanvas === 'undefined') {
      throw new Error('This browser cannot decode an MV in its renderer worker. WebCodecs VideoDecoder and OffscreenCanvas are required; the MV was not omitted.');
    }

    let input: Input;
    let remoteUrl: string | undefined;
    if (typeof source === 'string') {
      let parsed: URL;
      try { parsed = new URL(source); }
      catch { throw new Error('Enter a valid absolute HTTP or HTTPS MV URL.'); }
      if (!['http:', 'https:'].includes(parsed.protocol) || parsed.username || parsed.password) {
        throw new Error('Remote MV URLs must use HTTP or HTTPS and cannot contain embedded credentials.');
      }
      remoteUrl = parsed.href;
      input = new Input({ source: new UrlSource(remoteUrl), formats: ALL_FORMATS });
    } else {
      input = new Input({ source: new BlobSource(source, { maxCacheSize: 8 * 1024 * 1024 }), formats: ALL_FORMATS });
    }

    try {
      if (!(await input.canRead())) {
        if (remoteUrl) throw new Error(`Could not read remote MV ${remoteUrl}. The server may block cross-origin media reads (CORS) or byte-range requests, or the container may be unsupported.`);
        throw new Error('Unsupported MV container. Choose a browser-readable MP4, WebM, or other supported video file.');
      }
      const track = await input.getPrimaryVideoTrack();
      if (!track) throw new Error('The selected MV has no video track.');
      const config = await track.getDecoderConfig();
      if (!config || !(await track.canDecode())) {
        throw new Error(`The MV video codec${config?.codec ? ` ${config.codec}` : ''} is not supported by this browser's WebCodecs decoder.`);
      }
      this.origin = await input.getFirstTimestamp();
      this.sink = new VideoSampleSink(track, { hardwareAcceleration: 'no-preference', optimizeForLatency: true });
      this.input = input;
    } catch (error) {
      input.dispose();
      const message = error instanceof Error ? error.message : String(error);
      if (remoteUrl && message.includes(remoteUrl)) throw new Error(message);
      if (remoteUrl && /fetch|network|cors|cross-origin|http|range/i.test(message)) {
        throw new Error(`Could not read remote MV ${remoteUrl}. The server must allow cross-origin media reads (CORS) and byte-range requests. Browser detail: ${message}`);
      }
      throw new Error(`Could not prepare MV decoding${remoteUrl ? ` for ${remoteUrl}` : ''}: ${message}`);
    }
  }

  async applyAt(
    chartTime: number,
    targetWidth: number,
    targetHeight: number,
    brightnessPercent: number,
    mediaOffsetSeconds: number,
    renderer: MvFrameRenderer,
    isCurrent: () => boolean,
    gpuUpload = false,
    retainCpuReference = false
  ): Promise<MvFrameResult> {
    if (!this.input || !this.sink) throw new Error('Load an MV before rendering it.');
    if (!Number.isFinite(chartTime) || !Number.isFinite(mediaOffsetSeconds) || chartTime + mediaOffsetSeconds < 0) {
      await this.stopSequentialSamples();
      renderer.clear_mv_frame();
      this.closeCurrent();
      return { present: false, decodeMs: 0, compositeMs: 0, frameBytes: 0, changed: false, frameToken: this.mvFrameToken };
    }
    if (!Number.isFinite(brightnessPercent) || brightnessPercent < 0 || brightnessPercent > 200) {
      throw new Error('MV brightness must be between 0 and 200 percent.');
    }

    const started = performance.now();
    const mediaChartTime = chartTime + mediaOffsetSeconds;
    const mediaTime = this.origin + mediaChartTime;
    const currentStart = this.current ? this.current.timestamp - this.origin : Number.NaN;
    const currentDuration = this.current?.duration;
    const currentEnd = currentStart + (Number.isFinite(currentDuration) && currentDuration! > 0 ? currentDuration! : 1 / 30);
    const currentCoversTime = this.current && mediaChartTime >= currentStart && mediaChartTime < currentEnd;
    let sample: VideoSample | null;
    if (currentCoversTime) {
      sample = this.current!;
    } else if (this.sequentialSamples && (!this.current || (mediaChartTime >= currentEnd && mediaChartTime - currentEnd < SEQUENTIAL_REACH_SECONDS))) {
      // `samples()` keeps a small bounded decoder queue and pre-decodes future
      // frames. Reuse it for forward playback instead of creating a new
      // getSample decoder pipeline at every video-frame boundary.
      sample = await this.sequentialSampleAt(mediaChartTime);
    } else {
      await this.stopSequentialSamples();
      sample = await this.sink.getSample(mediaTime);
    }
    const decodeMs = performance.now() - started;
    if (!isCurrent()) {
      if (sample && sample !== this.current) {
        sample.close();
        // The iterator has moved past the frame still held, so it cannot continue from there.
        await this.stopSequentialSamples();
      }
      throw new DOMException('MV frame request was cancelled.', 'AbortError');
    }
    if (!sample || mediaChartTime < sample.timestamp - this.origin) {
      // A finished iterator only moves forward; keeping it would leave every earlier time black.
      await this.stopSequentialSamples();
      renderer.clear_mv_frame();
      this.closeCurrent();
      return { present: false, decodeMs, compositeMs: 0, frameBytes: 0, changed: false, frameToken: this.mvFrameToken };
    }

    const sampleDuration = Number.isFinite(sample.duration) && sample.duration > 0 ? sample.duration : 1 / 30;
    if (mediaTime >= sample.timestamp + sampleDuration) {
      if (sample !== this.current) sample.close();
      // A finished iterator only moves forward; keeping it would leave every earlier time black.
      await this.stopSequentialSamples();
      renderer.clear_mv_frame();
      this.closeCurrent();
      return { present: false, decodeMs, compositeMs: 0, frameBytes: 0, changed: false, frameToken: this.mvFrameToken };
    }

    const sampleChanged = sample !== this.current;
    const outputMode = gpuUpload ? (retainCpuReference ? 'gpu+cpu' : 'gpu') : 'cpu';
    if (!sampleChanged && this.lastOutput === `${targetWidth}x${targetHeight}:${brightnessPercent}:${outputMode}`) {
      return {
        present: true,
        decodeMs,
        compositeMs: 0,
        frameBytes: this.currentFrameBytes,
        gpuCanvas: gpuUpload && !this.lastVideoFrameDirect ? this.canvas : undefined,
        gpuSource: gpuUpload && !this.lastVideoFrameDirect ? this.canvas : undefined,
        gpuWidth: gpuUpload ? this.lastGpuWidth : undefined,
        gpuHeight: gpuUpload ? this.lastGpuHeight : undefined,
        fallbackToCanvas: gpuUpload
          ? () => this.renderSampleToCanvas(sample, fitMvFrameSize(sample.displayWidth, sample.displayHeight, targetWidth, targetHeight))
          : undefined,
        changed: false,
        frameToken: this.mvFrameToken
      };
    }
    if (sampleChanged) {
      this.closeCurrent();
      this.current = sample;
      if (!this.sequentialSamples) this.startSequentialSamples(sample.timestamp + sampleDuration);
    }

    const size = fitMvFrameSize(sample.displayWidth, sample.displayHeight, targetWidth, targetHeight);
    if (size.width > 4096 || size.height > 4096 || size.width * size.height > 16_777_216) {
      throw new Error('The decoded MV frame exceeds the browser texture limit. Lower the output resolution or choose a smaller MV source.');
    }

    if (gpuUpload && !retainCpuReference && canUseDirectVideoFrame(sample)) {
      const compositeStarted = performance.now();
      let videoFrame: VideoFrame | undefined;
      try {
        videoFrame = sample.toVideoFrame();
        const width = sample.displayWidth;
        const height = sample.displayHeight;
        const mvKey = mvSampleCacheKey(sample.timestamp, width, height, brightnessPercent);
        const frameContentChanged = mvKey !== this.lastMvKey;
        if (frameContentChanged) {
          this.mvFrameToken++;
          this.lastMvKey = mvKey;
        }
        renderer.set_mv_frame_metadata(width, height);
        const byteLength = width * height * 4;
        this.lastOutput = `${targetWidth}x${targetHeight}:${brightnessPercent}:${outputMode}`;
        this.currentFrameBytes = byteLength;
        this.lastVideoFrameDirect = true;
        this.lastGpuWidth = width;
        this.lastGpuHeight = height;
        return {
          present: true,
          decodeMs,
          compositeMs: performance.now() - compositeStarted,
          frameBytes: byteLength,
          gpuSource: videoFrame,
          gpuVideoFrame: videoFrame,
          gpuWidth: width,
          gpuHeight: height,
          fallbackToCanvas: () => this.renderSampleToCanvas(sample, size),
          changed: frameContentChanged,
          frameToken: this.mvFrameToken
        };
      } catch {
        videoFrame?.close();
        // Fall through to OffscreenCanvas conversion if direct VideoFrame creation fails.
      }
    }

    const mvKey = mvSampleCacheKey(sample.timestamp, size.width, size.height, brightnessPercent);
    const frameContentChanged = mvKey !== this.lastMvKey;
    if (frameContentChanged) {
      this.mvFrameToken++;
      this.lastMvKey = mvKey;
    }
    const compositeStarted = performance.now();
    const canvas = this.renderSampleToCanvas(sample, size);
    if (gpuUpload) {
      const byteLength = size.width * size.height * 4;
      if (retainCpuReference) {
        const pixels = this.context!.getImageData(0, 0, size.width, size.height).data;
        renderer.set_mv_frame_rgba(size.width, size.height, new Uint8Array(pixels.buffer, pixels.byteOffset, pixels.byteLength), brightnessPercent);
      } else {
        renderer.set_mv_frame_metadata(size.width, size.height);
      }
      this.lastOutput = `${targetWidth}x${targetHeight}:${brightnessPercent}:${outputMode}`;
      this.currentFrameBytes = byteLength;
      this.lastVideoFrameDirect = false;
      this.lastGpuWidth = size.width;
      this.lastGpuHeight = size.height;
      return {
        present: true,
        decodeMs,
        compositeMs: performance.now() - compositeStarted,
        frameBytes: byteLength,
        gpuCanvas: canvas,
        gpuSource: canvas,
        gpuWidth: size.width,
        gpuHeight: size.height,
        changed: frameContentChanged,
        frameToken: this.mvFrameToken
      };
    }
    const pixels = this.context!.getImageData(0, 0, size.width, size.height).data;
    renderer.set_mv_frame_rgba(size.width, size.height, new Uint8Array(pixels.buffer, pixels.byteOffset, pixels.byteLength), brightnessPercent);
    this.lastOutput = `${targetWidth}x${targetHeight}:${brightnessPercent}:cpu`;
    this.currentFrameBytes = pixels.byteLength;
    this.lastVideoFrameDirect = false;
    this.lastGpuWidth = 0;
    this.lastGpuHeight = 0;
    return {
      present: true,
      decodeMs,
      compositeMs: performance.now() - compositeStarted,
      frameBytes: pixels.byteLength,
      changed: frameContentChanged,
      frameToken: this.mvFrameToken
    };
  }

  async dispose(): Promise<void> {
    this.disposed = true;
    await this.stopSequentialSamples();
    this.closeCurrent();
    this.sink = undefined;
    this.input?.dispose();
    this.input = undefined;
    this.canvas = undefined;
    this.context = undefined;
    this.lastOutput = '';
    this.currentFrameBytes = 0;
  }

  private closeCurrent() {
    this.current?.close();
    this.current = undefined;
    this.lastOutput = '';
    this.lastMvKey = '';
    this.currentFrameBytes = 0;
    this.lastVideoFrameDirect = false;
    this.lastGpuWidth = 0;
    this.lastGpuHeight = 0;
  }

  private renderSampleToCanvas(sample: VideoSample, size: { width: number; height: number }): OffscreenCanvas {
    if (!this.canvas || this.canvas.width !== size.width || this.canvas.height !== size.height) {
      this.canvas = new OffscreenCanvas(size.width, size.height);
      this.context = this.canvas.getContext('2d', { alpha: false, colorSpace: 'srgb' });
    }
    if (!this.context) throw new Error('This browser could not create an MV frame conversion canvas.');
    this.context.fillStyle = '#000';
    this.context.fillRect(0, 0, size.width, size.height);
    sample.draw(this.context, 0, 0, size.width, size.height);
    return this.canvas;
  }

  private startSequentialSamples(startTimestamp: number) {
    if (!this.sink) return;
    this.sequentialSamples = this.sink.samples(startTimestamp, Number.POSITIVE_INFINITY);
    this.requestNextSequentialSample();
  }

  private requestNextSequentialSample() {
    if (!this.sequentialSamples || this.nextSequentialSample || this.prefetchedSample) return;
    const next = this.sequentialSamples.next();
    // The promise is observed again when playback reaches the queued sample;
    // attach a handler now so a background decoder error is never unhandled.
    void next.catch(() => undefined);
    this.nextSequentialSample = next;
  }

  private async sequentialSampleAt(chartTime: number): Promise<VideoSample | null> {
    let selected: VideoSample | undefined;
    while (true) {
      let next: IteratorResult<VideoSample, void> | undefined;
      if (this.prefetchedSample) {
        next = { done: false, value: this.prefetchedSample };
        this.prefetchedSample = undefined;
      } else if (this.nextSequentialSample) {
        const pending = this.nextSequentialSample;
        this.nextSequentialSample = undefined;
        next = await pending;
      }
      if (!next || next.done) break;

      const sample = next.value;
      if (sample.timestamp - this.origin > chartTime + 1e-10) {
        this.prefetchedSample = sample;
        break;
      }
      if (selected) selected.close();
      selected = sample;
      const duration = Number.isFinite(sample.duration) && sample.duration > 0 ? sample.duration : 1 / 30;
      const start = sample.timestamp - this.origin;
      this.requestNextSequentialSample();
      if (chartTime >= start && chartTime < start + duration) return selected;
    }
    // A gap in the source remains blank until the next sample starts, matching
    // getSample() duration handling. The future decoded sample stays bounded
    // in `prefetchedSample` for the following playback request.
    selected?.close();
    return null;
  }

  private async stopSequentialSamples() {
    const iterator = this.sequentialSamples;
    const pending = this.nextSequentialSample;
    const prefetched = this.prefetchedSample;
    this.sequentialSamples = undefined;
    this.nextSequentialSample = undefined;
    this.prefetchedSample = undefined;
    if (prefetched && prefetched !== this.current) prefetched.close();
    if (iterator) {
      const result = pending ? await pending.catch(() => undefined) : undefined;
      if (result && !result.done && result.value !== this.current) result.value.close();
      await iterator.return(undefined).catch(() => undefined);
    }
  }
}
