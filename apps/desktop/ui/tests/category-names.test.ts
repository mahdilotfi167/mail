import { describe, expect, it } from 'vitest';
import {
  categorySelectionCount,
  categorySelectionState,
  foldCategoryName,
  validateCategoryNameInput,
} from '@/lib/category-names';
import {
  categoryColors,
  colorForAddress,
  fromExchangePreset,
  isCategoryColor,
  nextCategoryColor,
  toExchangePreset,
} from '@/lib/category-colors';
import type { CategoryColor, ConversationSummary } from '@/api/types';

function summary(
  id: string,
  categoryTags: { name: string; color: CategoryColor }[] = [],
): Pick<ConversationSummary, 'id' | 'categoryTags' | 'categories'> {
  return { id, categoryTags, categories: categoryTags.map((tag) => tag.color) };
}

describe('category name folding and validation', () => {
  it('folds case, Persian letters, digits, diacritics, bidi marks and ZWNJ', () => {
    expect(foldCategoryName('  Finance  ')).toBe('finance');
    expect(foldCategoryName('پروژه')).toBe(foldCategoryName('پروژه'));
    expect(foldCategoryName('علي')).toBe(foldCategoryName('علی'));
    expect(foldCategoryName('كيفيت')).toBe(foldCategoryName('کیفیت'));
    expect(foldCategoryName('پروژه‌ها')).toBe(foldCategoryName('پروژه ها'));
    expect(foldCategoryName('سال ۱۴۰۵')).toBe(foldCategoryName('سال 1405'));
    expect(foldCategoryName('سال ١٤٠٥')).toBe(foldCategoryName('سال 1405'));
    expect(foldCategoryName('کار\u200Fها')).toBe(foldCategoryName('کار ها'));
    expect(foldCategoryName('محَمَّد')).toBe(foldCategoryName('محمد'));
  });

  it('accepts a trimmed name and rejects the documented rules', () => {
    expect(validateCategoryNameInput('  Finance  ', [])).toBeNull();
    expect(validateCategoryNameInput('   ', [])).toBe('Enter a category name.');
    expect(validateCategoryNameInput('x'.repeat(101), [])).toBe('Use at most 100 characters.');
    expect(validateCategoryNameInput('x'.repeat(100), [])).toBeNull();
    expect(validateCategoryNameInput('a,b', [])).toBe(
      'A category name cannot contain a comma or semicolon.',
    );
    expect(validateCategoryNameInput('a;b', [])).toBe(
      'A category name cannot contain a comma or semicolon.',
    );
    expect(validateCategoryNameInput('a\u0007b', [])).toBe(
      'The category name contains an invalid character.',
    );
    expect(validateCategoryNameInput('پروژه', ['Finance', 'پروژه'])).toBe(
      'A category with that name already exists.',
    );
    expect(validateCategoryNameInput('FINANCE', ['Finance'])).toBe(
      'A category with that name already exists.',
    );
    expect(validateCategoryNameInput('علي', ['علی'])).toBe(
      'A category with that name already exists.',
    );
  });
});

describe('category picker tri-state', () => {
  const rows = [
    summary('1', [{ name: 'Finance', color: 'red' }]),
    summary('2', [{ name: 'پروژه', color: 'blue' }]),
    summary('3', [{ name: 'Finance', color: 'red' }]),
  ];

  it('returns none, mixed and all for the selected conversations', () => {
    expect(categorySelectionState('Finance', ['1', '2', '3'], rows)).toBe('mixed');
    expect(categorySelectionState('Finance', ['1', '3'], rows)).toBe('all');
    expect(categorySelectionState('Travel', ['1', '2'], rows)).toBe('none');
    expect(categorySelectionState('Finance', [], rows)).toBe('none');
    expect(categorySelectionState('Finance', ['missing'], rows)).toBe('none');
  });

  it('compares names with Persian folding and counts only selected ids', () => {
    const folded = [summary('1', [{ name: 'علي', color: 'green' }])];
    expect(categorySelectionState('علی', ['1'], folded)).toBe('all');
    expect(categorySelectionCount('Finance', ['1', '2'], [...rows, summary('4', [{ name: 'Finance', color: 'red' }])])).toBe(1);
  });
});

describe('Exchange category preset mapping', () => {
  // Microsoft's Preset0..Preset24 table mapped onto the 10 design colors.
  const expected: CategoryColor[] = [
    'red', 'orange', 'brown', 'yellow', 'green',
    'teal', 'green', 'blue', 'purple', 'pink',
    'gray', 'gray', 'gray', 'gray', 'gray',
    'red', 'orange', 'brown', 'yellow', 'green',
    'teal', 'green', 'blue', 'purple', 'pink',
  ];

  it('lists all 25 presets and maps the canonical preset back', () => {
    expect(expected).toHaveLength(25);
    for (let index = 0; index < 25; index += 1) {
      expect(fromExchangePreset(`preset${index}`), `preset${index}`).toBe(expected[index]);
      expect(fromExchangePreset(`PRESET${index}`), `PRESET${index}`).toBe(expected[index]);
    }
    expect(fromExchangePreset('None')).toBe('gray');
    expect(fromExchangePreset('')).toBe('gray');
    expect(fromExchangePreset('preset99')).toBe('gray');
    expect(fromExchangePreset('not-a-preset')).toBe('gray');

    for (const color of categoryColors) {
      expect(isCategoryColor(color)).toBe(true);
      const canonical = toExchangePreset(color);
      expect(fromExchangePreset(`preset${canonical}`), color).toBe(color);
    }
    expect(categoryColors).toHaveLength(10);
  });

  it('picks the next unused color and hashes addresses deterministically', () => {
    expect(nextCategoryColor([])).toBe('red');
    expect(nextCategoryColor(['red', 'orange'])).toBe('yellow');
    expect(nextCategoryColor(categoryColors)).toBe('gray');
    expect(colorForAddress('Sara@Example.test')).toBe(colorForAddress('sara@example.test'));
  });
});
