import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// The export check must write only into the directory the caller names, so headless runs
// can keep web/artifacts untouched. Guards against the script silently ignoring the variable.
const source = readFileSync(new URL('../scripts/browser-export-check.mjs', import.meta.url), 'utf8');

test('browser-export-check honours SONO_BROWSER_TEST_OUTPUT_DIR and defaults to web/artifacts', () => {
  assert.match(
    source,
    /const output = process\.env\.SONO_BROWSER_TEST_OUTPUT_DIR \? path\.resolve\(process\.env\.SONO_BROWSER_TEST_OUTPUT_DIR\) : path\.join\(root, 'artifacts'\);/
  );
  assert.doesNotMatch(source, /const output = path\.join\(root, 'artifacts'\)\s*;/);
});
