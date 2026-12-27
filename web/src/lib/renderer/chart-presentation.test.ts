import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_AP_VIDEO_DURATION_SECONDS,
  OVERLAY_COORDS,
  OVERLAY_ENDING_FADE_END_SECS,
  OVERLAY_ENDING_FADE_START_SECS,
  OVERLAY_ENDING_HOLD_END_SECS,
  OVERLAY_INTRO_BLACK_FADE_END_SECS,
  OVERLAY_INTRO_DURATION_SECS,
  OVERLAY_INTRO_EXIT_END_SECS,
  OVERLAY_INTRO_EXIT_START_SECS,
  OVERLAY_INTRO_SLIDE_END_SECS,
  OVERLAY_INTRO_SWEEP1_END_SECS,
  OVERLAY_INTRO_SWEEP1_START_SECS,
  OVERLAY_INTRO_SWEEP2_END_SECS,
  OVERLAY_INTRO_SWEEP2_START_SECS,
  PRESENTATION_FONT_FAMILY,
  PRESENTATION_FONT_URL,
  defaultChartPresentationConfig,
  effectiveIntroFrames,
  effectiveResultsFrames,
  endingBlackFadeOpacity,
  apEndingHoldFrames,
  introBlackFadeOpacity,
  introExitOpacity,
  introObjectSeconds,
  introSweepYOffset,
  loadPresentationFontFace,
  overlayToPx,
  renderApEndingFrame,
  renderIntroFrameToCanvas,
  renderResultsFrameToCanvas,
  resolveChartMetadata,
  transitionAlpha,
  type ChartResultsSummary
} from './chart-presentation.ts';

function createMockCanvasContext() {
  const textDraws: Array<{ text: string; x: number; y: number; font: string }> = [];
  const fillStyles: string[] = [];
  const grad = {
    addColorStop() {}
  };
  let currentFont = '';
  let currentFillStyle = '';
  const ctx = {
    globalAlpha: 1,
    get fillStyle() { return currentFillStyle; },
    set fillStyle(value: string) { currentFillStyle = value; fillStyles.push(value); },
    strokeStyle: '',
    lineWidth: 1,
    get font() { return currentFont; },
    set font(value: string) { currentFont = value; },
    textAlign: 'left',
    textBaseline: 'top',
    save() {},
    restore() {},
    clearRect() {},
    translate() {},
    fillRect() {},
    beginPath() {},
    moveTo() {},
    lineTo() {},
    arcTo() {},
    closePath() {},
    clip() {},
    fill() {},
    stroke() {},
    drawImage() {},
    createLinearGradient() { return grad; },
    measureText(text: string) { return { width: text.length * 8 }; },
    fillText(text: string, x: number, y: number) {
      textDraws.push({ text, x, y, font: currentFont });
    }
  };
  return {
    ctx: ctx as unknown as CanvasRenderingContext2D,
    textDraws,
    fillStyles
  };
}

test('defaultChartPresentationConfig matches Rust defaults (master opt-in off)', () => {
  const cfg = defaultChartPresentationConfig();
  assert.equal(cfg.enabled, false);
  assert.equal(cfg.introEnabled, true);
  assert.equal(cfg.resultsEnabled, true);
  assert.equal(cfg.onlyOnFullChart, true);
  assert.equal(cfg.intro.durationSeconds, 5);
  assert.equal(cfg.intro.transitionSeconds, 0);
  assert.equal(cfg.results.durationSeconds, 380 / 60);
  assert.equal(cfg.results.transitionSeconds, 0);
  assert.equal(cfg.resultsSource, 'auto');
  assert.equal(cfg.aspectMode, '16:9');
  assert.equal(cfg.style.animationPreset, 'fade');
  assert.equal(cfg.style.fontSize, 48);
  assert.equal(DEFAULT_AP_VIDEO_DURATION_SECONDS, 10.28335);
  assert.equal(PRESENTATION_FONT_FAMILY, '"Noto Sans JP"');
  assert.equal(PRESENTATION_FONT_URL, '/fonts/NotoSansJP-VF.ttf');
});

test('loadPresentationFontFace is a safe no-op in Node without FontFace/document', async () => {
  assert.equal(await loadPresentationFontFace(), false);
});

test('overlayToPx converts exact Sono-Overlay 1920x1080 bottom-left coordinates', () => {
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.coverJacket.x, OVERLAY_COORDS.coverJacket.y, 1920, 1080), { x: 342, y: 785 });
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.difficultyBacking.x, OVERLAY_COORDS.difficultyBacking.y, 1920, 1080), { x: 298.5, y: 828 });
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.difficultyText.x, OVERLAY_COORDS.difficultyText.y, 1920, 1080), { x: 115, y: 962 });
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.subtitle.x, OVERLAY_COORDS.subtitle.y, 1920, 1080), { x: 580, y: 740 });
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.title.x, OVERLAY_COORDS.title.y, 1920, 1080), { x: 581.5, y: 814 });
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.artists.x, OVERLAY_COORDS.artists.y, 1920, 1080), { x: 580, y: 904.5 });
  assert.deepEqual(overlayToPx(OVERLAY_COORDS.author.x, OVERLAY_COORDS.author.y, 1920, 1080), { x: 580, y: 953 });
  assert.deepEqual(overlayToPx(-380, 200, 1280, 720), { x: 580 * (1280 / 1920), y: 740 * (720 / 1080) });
});

test('resolveChartMetadata handles strings, numeric rating, localized maps, and overrides', () => {
  const resolved = resolveChartMetadata(
    {
      title: '  Custom Title  ',
      artists: '   ',
      subtitle: 'Special Edition'
    },
    {
      title: { en: 'Chart Title', ja: '譜面タイトル' },
      artists: { ja: '作曲者' },
      author: { en: 'Charter EN', ja: 'Charter JA' },
      difficulty: 'Master',
      rating: 31
    }
  );
  assert.equal(resolved.title, 'Custom Title');
  assert.equal(resolved.artists, '作曲者');
  assert.equal(resolved.author, 'Charter EN');
  assert.equal(resolved.difficulty, 'Master');
  assert.equal(resolved.level, '31');
  assert.equal(resolved.subtitle, 'Special Edition');

  const levelWinsOverRating = resolveChartMetadata({}, { level: '28+', rating: 28 });
  assert.equal(levelWinsOverRating.level, '28+');
});

test('effectiveIntroFrames and effectiveResultsFrames compute deterministically', () => {
  const cfg = defaultChartPresentationConfig();
  cfg.enabled = true;
  cfg.intro = { durationSeconds: 2.5, transitionSeconds: 0.5 };
  cfg.results = { durationSeconds: 3.0, transitionSeconds: 0.75 };

  assert.equal(effectiveIntroFrames(cfg, 60, true), 150);
  assert.equal(effectiveResultsFrames(cfg, 60, true), 180);
  assert.equal(effectiveIntroFrames(cfg, 60, false), 0);
  assert.equal(effectiveResultsFrames(cfg, 60, false), 0);

  cfg.intro = { durationSeconds: 0.1, transitionSeconds: 0 };
  assert.equal(effectiveIntroFrames(cfg, 30, true), 3);

  cfg.onlyOnFullChart = false;
  assert.equal(effectiveResultsFrames(cfg, 60, false), 180);

  cfg.introEnabled = false;
  assert.equal(effectiveIntroFrames(cfg, 60, true), 0);

  cfg.enabled = false;
  assert.equal(effectiveResultsFrames(cfg, 60, true), 0);
});

test('transitionAlpha handles fade-in, fade-out, and edge cases', () => {
  assert.equal(transitionAlpha(0, 2, 0.5, true), 0);
  assert.equal(transitionAlpha(0.25, 2, 0.5, true), 0.5);
  assert.equal(transitionAlpha(0.5, 2, 0.5, true), 1);
  assert.equal(transitionAlpha(1.5, 2, 0.5, false), 1);
  assert.equal(transitionAlpha(1.75, 2, 0.5, false), 0.5);
  assert.equal(transitionAlpha(2, 2, 0.5, false), 0);
  assert.equal(transitionAlpha(0.5, 2, 0, true), 1);
  assert.equal(transitionAlpha(0.5, 0, 0.5, true), 0);
});

test('renderIntroFrameToCanvas and renderResultsFrameToCanvas use Noto Sans JP weights, Sono-Overlay coordinates, and 50% dim', () => {
  const cfg = defaultChartPresentationConfig();
  cfg.enabled = true;
  cfg.intro = { durationSeconds: 2, transitionSeconds: 0.5 };
  cfg.results = { durationSeconds: 3, transitionSeconds: 0.5 };
  const metadata = resolveChartMetadata({
    title: '夜に駆ける / Racing into the Night',
    artists: 'YOASOBI feat. 初音ミク',
    author: 'Sono Mapper',
    difficulty: 'Master',
    level: '30',
    subtitle: 'Full Version'
  });

  const introMock = createMockCanvasContext();
  renderIntroFrameToCanvas(introMock.ctx, 1920, 1080, cfg, metadata, null, 1.0, 2.0);
  const titleDraw = introMock.textDraws.find((d) => d.text === '夜に駆ける / Racing into the Night');
  assert.ok(titleDraw, 'multilingual title should be drawn');
  assert.equal(titleDraw.x, 581.5);
  assert.equal(titleDraw.y, 814);
  assert.match(titleDraw.font, /^800 \d+px "Noto Sans JP", sans-serif$/);

  const artistDraw = introMock.textDraws.find((d) => d.text === 'YOASOBI feat. 初音ミク');
  assert.ok(artistDraw, 'multilingual artists should be drawn');
  assert.equal(artistDraw.x, 580);
  assert.equal(artistDraw.y, 904.5);
  assert.match(artistDraw.font, /^700 \d+px "Noto Sans JP", sans-serif$/);

  const diffDraw = introMock.textDraws.find((d) => d.text === 'Master LV.30');
  assert.ok(diffDraw, 'difficulty text should be drawn');
  assert.equal(diffDraw.x, 115);
  assert.equal(diffDraw.y, 962);
  assert.match(diffDraw.font, /^800 \d+px "Noto Sans JP", sans-serif$/);

  const results: ChartResultsSummary = {
    source: 'autoplay_forecast',
    score: 1234567,
    perfect: 500,
    great: 0,
    good: 0,
    bad: 0,
    miss: 0,
    maxCombo: 500,
    isAllPerfect: true,
    isFullCombo: true,
    potentiallyIncomplete: true
  };
  // Non-video fallback: 50% dim + minimal centered status banner only.
  const resultsMock = createMockCanvasContext();
  renderResultsFrameToCanvas(resultsMock.ctx, 1920, 1080, cfg, metadata, results, null, 1.5, 3.0, false);
  assert.ok(resultsMock.fillStyles.includes('rgba(0, 0, 0, 0.5)'), 'results screen must apply 50% dim scrim');

  const apHeading = resultsMock.textDraws.find((d) => d.text === 'ALL PERFECT');
  assert.ok(apHeading, 'ALL PERFECT banner should be drawn');
  assert.equal(apHeading.x, 960);
  assert.equal(apHeading.y, 540);
  assert.match(apHeading.font, /^900 \d+px "Noto Sans JP", sans-serif$/);
  assert.equal(resultsMock.textDraws.length, 1, 'fallback results screen must not render score/judgment/provenance/song card');

  // Active AP video mode: 50% dim only, zero text overlays.
  const videoMock = createMockCanvasContext();
  renderResultsFrameToCanvas(videoMock.ctx, 1920, 1080, cfg, metadata, results, null, 1.5, 3.0, true);
  assert.ok(videoMock.fillStyles.includes('rgba(0, 0, 0, 0.5)'), 'ap video ending must apply 50% dim scrim');
  assert.equal(videoMock.textDraws.length, 0, 'ap video ending must not draw any text overlay');

  // Direct RGB24 dim + unmult formula check on a non-black background.
  const rgb = new Uint8Array([200, 100, 0]);
  const apRgb = new Uint8Array([100, 128, 0]);
  renderApEndingFrame(rgb, apRgb, 0.5);
  // dimmed = [100, 50, 0]; alpha = max(src) = 128.
  assert.deepEqual([...rgb], [150, 153, 0]);
  // A saturated channel is opaque.
  const opaque = new Uint8Array([200, 100, 40]);
  renderApEndingFrame(opaque, new Uint8Array([255, 0, 0]), 0.5);
  assert.deepEqual([...opaque], [255, 0, 0]);
});

test('Sono-Overlay 60 FPS timeline constants and helpers match recovered boundaries', () => {
  assert.equal(OVERLAY_INTRO_DURATION_SECS, 300 / 60);
  assert.equal(OVERLAY_INTRO_BLACK_FADE_END_SECS, 59 / 60);
  assert.equal(OVERLAY_INTRO_SLIDE_END_SECS, 111 / 60);
  assert.equal(OVERLAY_INTRO_SWEEP1_START_SECS, 60 / 60);
  assert.equal(OVERLAY_INTRO_SWEEP1_END_SECS, 179 / 60);
  assert.equal(OVERLAY_INTRO_SWEEP2_START_SECS, 180 / 60);
  assert.equal(OVERLAY_INTRO_SWEEP2_END_SECS, 299 / 60);
  assert.equal(OVERLAY_INTRO_EXIT_START_SECS, 270 / 60);
  assert.equal(OVERLAY_INTRO_EXIT_END_SECS, 299 / 60);
  assert.equal(OVERLAY_ENDING_FADE_START_SECS, 271 / 60);
  assert.equal(OVERLAY_ENDING_FADE_END_SECS, 315 / 60);
  assert.equal(OVERLAY_ENDING_HOLD_END_SECS, 380 / 60);

  assert.equal(introBlackFadeOpacity(0), 1);
  assert.equal(introBlackFadeOpacity(OVERLAY_INTRO_BLACK_FADE_END_SECS), 0);
  assert.equal(introBlackFadeOpacity(2), 0);
  assert.ok(Math.abs(introBlackFadeOpacity(OVERLAY_INTRO_BLACK_FADE_END_SECS * 0.5) - 0.5) < 1e-9);

  assert.equal(introExitOpacity(0), 1);
  assert.equal(introExitOpacity(OVERLAY_INTRO_EXIT_START_SECS), 1);
  assert.ok(Math.abs(introExitOpacity((OVERLAY_INTRO_EXIT_START_SECS + OVERLAY_INTRO_EXIT_END_SECS) * 0.5) - 0.5) < 1e-9);
  assert.equal(introExitOpacity(OVERLAY_INTRO_EXIT_END_SECS), 0);
  assert.equal(introExitOpacity(6), 0);

  assert.equal(introSweepYOffset(0.5), null);
  assert.equal(introSweepYOffset(OVERLAY_INTRO_SWEEP1_START_SECS), 1500);
  const midSweep1 = introSweepYOffset((OVERLAY_INTRO_SWEEP1_START_SECS + OVERLAY_INTRO_SWEEP1_END_SECS) * 0.5);
  assert.ok(midSweep1 !== null && Math.abs(midSweep1 - 375) < 1e-6);
  assert.equal(introSweepYOffset(OVERLAY_INTRO_SWEEP1_END_SECS), 0);
  assert.equal(introSweepYOffset(OVERLAY_INTRO_SWEEP2_START_SECS), 1500);
  assert.equal(introSweepYOffset(OVERLAY_INTRO_SWEEP2_END_SECS), 0);
  assert.equal(introSweepYOffset(OVERLAY_INTRO_SWEEP2_END_SECS + 0.1), null);

  assert.equal(endingBlackFadeOpacity(0), 0);
  assert.equal(endingBlackFadeOpacity(OVERLAY_ENDING_FADE_START_SECS), 0);
  assert.ok(Math.abs(endingBlackFadeOpacity((OVERLAY_ENDING_FADE_START_SECS + OVERLAY_ENDING_FADE_END_SECS) * 0.5) - 0.5) < 1e-9);
  assert.equal(endingBlackFadeOpacity(OVERLAY_ENDING_FADE_END_SECS), 1);
  assert.equal(endingBlackFadeOpacity(OVERLAY_ENDING_HOLD_END_SECS), 1);
});

test('intro scales proportionally to configured duration and is identity at 5.0 s', () => {
  for (let step = 0; step <= 300; step++) {
    const local = step / 60;
    assert.equal(introObjectSeconds(local, 5), local);
  }
  assert.equal(introObjectSeconds(1.25, 0), 1.25);
  assert.equal(introObjectSeconds(1.25, Number.NaN), 1.25);
  // Keyframes land on the same object frames at every duration (N = D * fps frames).
  for (const [duration, fps] of [
    [1, 60],
    [2.5, 24],
    [3, 30],
    [5, 24],
    [7.5, 60],
    [10, 30]
  ] as const) {
    const n = duration * fps;
    const at = (idx: number) => introObjectSeconds(idx / fps, duration);
    // Object frame 270 (exit start) -> output frame 0.9 N.
    assert.ok(introExitOpacity(at((9 * n) / 10)) >= 1 - 1e-9, `${duration}s@${fps}`);
    assert.ok(introExitOpacity(at((9 * n) / 10 + 1)) < 1 - 1e-6, `${duration}s@${fps}`);
    // Object frame 60 (sweep #1 start) -> output frame N/5.
    assert.equal(introSweepYOffset(at(n / 5 - 1)), null, `${duration}s@${fps}`);
    assert.ok(Math.abs((introSweepYOffset(at(n / 5)) ?? 0) - 1500) < 1e-6, `${duration}s@${fps}`);
    // Object frame 180 (sweep #2 start) -> output frame 3N/5.
    assert.ok(Math.abs((introSweepYOffset(at((3 * n) / 5)) ?? 0) - 1500) < 1e-6, `${duration}s@${fps}`);
    assert.equal(introBlackFadeOpacity(at(0)), 1);
    assert.equal(introBlackFadeOpacity(at(n / 5)), 0, `${duration}s@${fps}`);
  }
});

test('AP ending hold frames follow the 380-frame object end across fps', () => {
  assert.equal(apEndingHoldFrames(24), 152);
  assert.equal(apEndingHoldFrames(30), 190);
  assert.equal(apEndingHoldFrames(60), 380);
  assert.equal(apEndingHoldFrames(120), 760);
  for (const fps of [24, 30, 60, 120]) {
    const first = Math.floor((271 * fps) / 60) + 1;
    assert.equal(endingBlackFadeOpacity((first - 1) / fps), 0, `fps ${fps}`);
    assert.ok(endingBlackFadeOpacity(first / fps) > 0, `fps ${fps}`);
    assert.ok(apEndingHoldFrames(fps) > Math.ceil((315 * fps) / 60), `fps ${fps}`);
  }
});
