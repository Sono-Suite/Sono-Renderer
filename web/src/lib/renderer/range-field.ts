/**
 * Pure helpers for a range slider paired with an editable number box.
 * They use the slider's own min, max and step, so a typed value lands on the same grid as dragging.
 */
export type RangeBounds = { min: number; max: number; step: number };

function decimalsOf(value: number): number {
  const text = String(value);
  if (text.includes('e-')) return Number(text.split('e-')[1]);
  const dot = text.indexOf('.');
  return dot < 0 ? 0 : text.length - dot - 1;
}

/** Clamp to [min, max] and snap to the step grid anchored at min. */
export function snapRangeValue(value: number, { min, max, step }: RangeBounds): number {
  const clamped = Math.min(max, Math.max(min, value));
  if (!(step > 0)) return clamped;
  const steps = Math.round((clamped - min) / step);
  const decimals = Math.max(decimalsOf(step), decimalsOf(min));
  const snapped = Number((min + steps * step).toFixed(decimals));
  return Math.min(max, Math.max(min, snapped));
}

/**
 * Parse committed text from the number box. Empty or non-numeric text gives null, so the
 * caller restores the previous value. Numbers are clamped and snapped, never rejected for range.
 */
export function parseRangeDraft(text: string, bounds: RangeBounds): number | null {
  const trimmed = text.trim();
  if (trimmed === '') return null;
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed)) return null;
  return snapRangeValue(parsed, bounds);
}

/** Text shown in the number box for a value. */
export function formatRangeValue(value: number, bounds: RangeBounds): string {
  if (!Number.isFinite(value)) return '';
  const decimals = Math.max(decimalsOf(bounds.step), decimalsOf(bounds.min));
  return String(Number(value.toFixed(decimals)));
}
