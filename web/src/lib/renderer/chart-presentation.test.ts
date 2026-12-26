import test from 'node:test';
import assert from 'node:assert/strict';
import {
  defaultChartPresentationConfig,
  effectiveIntroFrames,
  effectiveResultsFrames,
  renderIntroFrameToCanvas,
  renderResultsFrameToCanvas,
  resolveChartMetadata,
  transitionAlpha,
  type ChartResultsSummary
} from './chart-presentation.ts';

function createMockCanvasContext() {
  const textDraws: string[] = [];
  const ops: string[] = [];
  const grad = {
    addColorStop() {}
  };
  const ctx = {
    globalAlpha: 1,
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    font: '',
    textAlign: 'left',
    textBaseline: 'top',
    save() { ops.push('save'); },
    restore() { ops.push('restore'); },
    clearRect() { ops.push('clearRect'); },
    translate() { ops.push('translate'); },
    fillRect() { ops.push('fillRect'); },
    beginPath() {},
    moveTo() {},
    lineTo() {},
    arcTo() {},
    closePath() {},
    clip() {},
    fill() { ops.push('fill'); },
    stroke() { ops.push('stroke'); },
    drawImage() { ops.push('drawImage'); },
    createLinearGradient() { return grad; },
    measureText(text: string) { return { width: text.length * 8 }; },
    fillText(text: string) { textDraws.push(text); }
  };
  return {
    ctx: ctx as unknown as CanvasRenderingContext2D,
    textDraws,
    ops
  };
}

test('defaultChartPresentationConfig matches Rust defaults (master opt-in off)', () => {
  const cfg = defaultChartPresentationConfig();
  assert.equal(cfg.enabled, false);
  assert.equal(cfg.introEnabled, true);
  assert.equal(cfg.resultsEnabled, true);
  assert.equal(cfg.onlyOnFullChart, true);
  assert.equal(cfg.intro.durationSeconds, 0);
  assert.equal(cfg.intro.transitionSeconds, 0);
  assert.equal(cfg.results.durationSeconds, 0);
  assert.equal(cfg.results.transitionSeconds, 0);
  assert.equal(cfg.resultsSource, 'auto');
  assert.equal(cfg.style.animationPreset, 'fade');
  assert.equal(cfg.style.fontSize, 48);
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
  // Partial export skipped when onlyOnFullChart is true.
  assert.equal(effectiveIntroFrames(cfg, 60, false), 0);
  assert.equal(effectiveResultsFrames(cfg, 60, false), 0);

  // Float rounding guard: 0.1 * 30 = 3.0000000000000004 -> 3 frames, not 4.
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

test('renderIntroFrameToCanvas and renderResultsFrameToCanvas render expected text and provenance', () => {
  const cfg = defaultChartPresentationConfig();
  cfg.enabled = true;
  cfg.intro = { durationSeconds: 2, transitionSeconds: 0.5 };
  cfg.results = { durationSeconds: 3, transitionSeconds: 0.5 };
  const metadata = resolveChartMetadata({ title: 'Demo Song', artists: 'Demo Artist', author: 'Mapper', difficulty: 'Master', level: '30' });

  const introMock = createMockCanvasContext();
  renderIntroFrameToCanvas(introMock.ctx, 1280, 720, cfg, metadata, null, 1.0, 2.0);
  assert.ok(introMock.textDraws.includes('Demo Song'));
  assert.ok(introMock.textDraws.includes('Demo Artist'));
  assert.ok(introMock.textDraws.includes('Chart: Mapper'));
  assert.ok(introMock.textDraws.includes('Master LV.30'));
  assert.ok(introMock.textDraws.includes('NO COVER'));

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
  const resultsMock = createMockCanvasContext();
  renderResultsFrameToCanvas(resultsMock.ctx, 1280, 720, cfg, metadata, results, null, 1.5, 3.0);
  assert.ok(resultsMock.textDraws.includes('ALL PERFECT'));
  assert.ok(resultsMock.textDraws.includes('AUTOPLAY FORECAST'));
  assert.ok(resultsMock.textDraws.includes('INCOMPLETE'));
  assert.ok(resultsMock.textDraws.includes('1234567'));
  assert.ok(resultsMock.textDraws.includes('500'));
});
