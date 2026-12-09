import { describe, expect, it } from 'vitest';
import {
  detectDirection,
  directionEvidence,
  isolate,
} from '../src/i18n/direction';

describe('direction detection', () => {
  it('detects plain Latin and Persian paragraphs', () => {
    expect(detectDirection('Please review the contract.')).toBe('ltr');
    expect(detectDirection('لطفاً قرارداد را بررسی کنید.')).toBe('rtl');
  });

  it('uses the majority of strong letters', () => {
    expect(detectDirection('این یک پیام کوتاه hello است')).toBe('rtl');
    expect(detectDirection('Please reply فردا')).toBe('ltr');
  });

  it('breaks ties with the first strong letter', () => {
    expect(detectDirection('سلام test')).toBe('rtl');
    expect(detectDirection('test سلام')).toBe('ltr');
  });

  it('falls back to LTR when there are no letters', () => {
    expect(detectDirection('1234 — ۵۶۷۸ !!')).toBe('ltr');
    expect(detectDirection('')).toBe('ltr');
  });

  it('ignores code, URLs, emails and link targets', () => {
    const evidence = directionEvidence(
      'سلام دنیا `hello world` test@example.com https://example.com/very-long-path [لینک](https://example.com)',
    );
    expect(evidence.rtlLetters).toBeGreaterThan(evidence.ltrLetters);
    expect(evidence.direction).toBe('rtl');
  });

  it('keeps inline fragments in isolates', () => {
    expect(isolate('Sara Ahmadi')).toBe('\u2068Sara Ahmadi\u2069');
  });
});
