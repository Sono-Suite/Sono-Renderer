/**
 * Display scaling for RangeField. A control can store a value in one unit (opacity 0.72) and show or
 * type it in another (72 %). The slider still moves on the stored grid; only the number box changes.
 */
import { formatRangeValue, parseRangeDraft, snapRangeValue, type RangeBounds } from '../renderer/range-field.ts';

/** Bounds in display units: min, max and step multiplied by the display scale. */
export function displayBounds(bounds: RangeBounds, scale: number): RangeBounds {
  return { min: bounds.min * scale, max: bounds.max * scale, step: bounds.step * scale };
}

/** The stored value as shown in the number box. */
export function displayText(value: number, bounds: RangeBounds, scale: number): string {
  return formatRangeValue(value * scale, displayBounds(bounds, scale));
}

/**
 * Parse number-box text (in display units) into a stored value. Null means the text was empty or
 * not a number; otherwise the result is clamped and snapped on the stored grid.
 */
export function parseDisplayText(text: string, bounds: RangeBounds, scale: number): number | null {
  const shown = parseRangeDraft(text, displayBounds(bounds, scale));
  if (shown === null) return null;
  return snapRangeValue(shown / scale, bounds);
}
