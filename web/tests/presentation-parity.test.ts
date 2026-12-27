import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const repoRoot = resolve(import.meta.dirname, '../..');
const renderRsPath = resolve(repoRoot, 'src/chart_presentation/render.rs');
const typographyRsPath = resolve(repoRoot, 'src/chart_presentation/typography.rs');
const webPresentationPath = resolve(repoRoot, 'web/src/lib/renderer/chart-presentation.ts');

const EXPECTED_COORDS: Array<{ label: string; x: string; y: string; rustPattern: RegExp; tsPattern: RegExp }> = [
  {
    label: 'cover jacket',
    x: '-618.0',
    y: '245.0',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-618\.0\b[^,]*,\s*245\.0\b/,
    tsPattern: /coverJacket:\s*\{\s*x:\s*-618\.0,\s*y:\s*245\.0\s*\}/
  },
  {
    label: 'difficulty backing',
    x: '-661.5',
    y: '288.0',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-661\.5,\s*288\.0\b/,
    tsPattern: /difficultyBacking:\s*\{\s*x:\s*-661\.5,\s*y:\s*288\.0\s*\}/
  },
  {
    label: 'difficulty text',
    x: '-845.0',
    y: '422.0',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-845\.0,\s*422\.0\b/,
    tsPattern: /difficultyText:\s*\{\s*x:\s*-845\.0,\s*y:\s*422\.0\s*\}/
  },
  {
    label: 'subtitle',
    x: '-380.0',
    y: '200.0',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-380\.0,\s*200\.0\b/,
    tsPattern: /subtitle:\s*\{\s*x:\s*-380\.0,\s*y:\s*200\.0\s*\}/
  },
  {
    label: 'title',
    x: '-378.5',
    y: '274.0',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-378\.5,\s*(?:if four_three \{\s*349\.0\s*\} else \{\s*274\.0\s*\}|274\.0)/,
    tsPattern: /title:\s*\{\s*x:\s*-378\.5,\s*y:\s*274\.0\s*\}/
  },
  {
    label: 'artists',
    x: '-380.0',
    y: '364.5',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-380\.0,\s*364\.5\b/,
    tsPattern: /artists:\s*\{\s*x:\s*-380\.0,\s*y:\s*364\.5\s*\}/
  },
  {
    label: 'author',
    x: '-380.0',
    y: '413.0',
    rustPattern: /overlay_to_px(?:_for_mode)?\(\s*-380\.0,\s*(?:if four_three \{\s*413\.5\s*\} else \{\s*413\.0\s*\}|413\.0)/,
    tsPattern: /author:\s*\{\s*x:\s*-380\.0,\s*y:\s*413\.0\s*\}/
  }
];

test('native render.rs and browser chart-presentation.ts define identical Sono-Overlay 1920x1080 coordinates', (t) => {
  if (!existsSync(renderRsPath)) {
    t.skip('Standalone web build without parent repository src/chart_presentation/render.rs');
    return;
  }
  const rustSrc = readFileSync(renderRsPath, 'utf8');
  const tsSrc = readFileSync(webPresentationPath, 'utf8');

  for (const coord of EXPECTED_COORDS) {
    assert.match(rustSrc, coord.rustPattern, `render.rs missing ${coord.label} (${coord.x}, ${coord.y})`);
    assert.match(tsSrc, coord.tsPattern, `chart-presentation.ts missing ${coord.label} (${coord.x}, ${coord.y})`);
  }
});

test('native typography.rs and browser chart-presentation.ts reference NotoSansJP-VF.ttf with matching weights 600/700/800/900', (t) => {
  if (!existsSync(typographyRsPath)) {
    t.skip('Standalone web build without parent repository src/chart_presentation/typography.rs');
    return;
  }
  const typographySrc = readFileSync(typographyRsPath, 'utf8');
  const tsSrc = readFileSync(webPresentationPath, 'utf8');

  assert.match(typographySrc, /NotoSansJP-VF\.ttf/);
  assert.match(tsSrc, /NotoSansJP-VF\.ttf/);

  for (const [variant, weight] of [
    ['SemiBold', '600'],
    ['Bold', '700'],
    ['ExtraBold', '800'],
    ['Black', '900']
  ] as const) {
    assert.match(
      typographySrc,
      new RegExp(`Self::${variant}\\s*=>\\s*${weight}\\.0`),
      `typography.rs missing FontWeight::${variant} => ${weight}.0`
    );
    assert.match(
      tsSrc,
      new RegExp(`\\b${weight}\\b`),
      `chart-presentation.ts missing weight ${weight}`
    );
  }
});

test('native and browser share DEFAULT_AP_VIDEO_DURATION_SECONDS and AP ending frame contract', (t) => {
  const chartPresentationRsPath = resolve(repoRoot, 'src/chart_presentation.rs');
  if (!existsSync(chartPresentationRsPath) || !existsSync(renderRsPath)) {
    t.skip('Standalone web build without parent repository src/chart_presentation*.rs');
    return;
  }
  const cfgSrc = readFileSync(chartPresentationRsPath, 'utf8');
  const renderSrc = readFileSync(renderRsPath, 'utf8');
  const tsSrc = readFileSync(webPresentationPath, 'utf8');

  assert.match(cfgSrc, /pub const DEFAULT_AP_VIDEO_DURATION_SECONDS:\s*f64\s*=\s*10\.28335/);
  assert.match(tsSrc, /export const DEFAULT_AP_VIDEO_DURATION_SECONDS\s*=\s*10\.28335/);
  assert.match(renderSrc, /pub fn render_ap_ending_frame/);
  assert.match(tsSrc, /export function renderApEndingFrame/);
  assert.doesNotMatch(tsSrc, /AUTOPLAY FORECAST/);
});
