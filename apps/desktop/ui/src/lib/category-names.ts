import type { ConversationSummary } from '@/api/types';

/** Fold a category name for search and comparison (case, Persian letters and digits, bidi and ZWNJ). */
export function foldCategoryName(value: string): string {
  return value
    .normalize('NFKC')
    .toLocaleLowerCase()
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[\u064B-\u065F\u0670]/g, '')
    .replace(/[\u200C\u200D\u200E\u200F]/g, ' ')
    .replace(/[۰-۹]/g, (digit) => String('۰۱۲۳۴۵۶۷۸۹'.indexOf(digit)))
    .replace(/[٠-٩]/g, (digit) => String('٠١٢٣٤٥٦٧٨٩'.indexOf(digit)))
    .replace(/\s+/g, ' ')
    .trim();
}

export type CategoryNameError =
  | 'Enter a category name.'
  | 'Use at most 100 characters.'
  | 'A category name cannot contain a comma or semicolon.'
  | 'The category name contains an invalid character.'
  | 'A category with that name already exists.';

/** Local validation matching `mail_agent_intel::validate_category_name` plus duplicate detection. */
export function validateCategoryNameInput(
  name: string,
  existingNames: Iterable<string>,
): CategoryNameError | null {
  const trimmed = name.trim();
  if (!trimmed) return 'Enter a category name.';
  if ([...trimmed].length > 100) return 'Use at most 100 characters.';
  if (/[,;]/.test(trimmed)) return 'A category name cannot contain a comma or semicolon.';
  if (/[\u0000-\u001F\u007F]/.test(trimmed)) return 'The category name contains an invalid character.';
  const key = foldCategoryName(trimmed);
  for (const existing of existingNames) {
    if (foldCategoryName(existing) === key) return 'A category with that name already exists.';
  }
  return null;
}

export type CategorySummary = Pick<ConversationSummary, 'id' | 'categoryTags' | 'categories'>;

/** Tri-state for the bulk picker: none, some, or every selected conversation carries the category. */
export function categorySelectionState(
  categoryName: string,
  ids: string[],
  summaries: CategorySummary[],
): 'all' | 'mixed' | 'none' {
  if (ids.length === 0) return 'none';
  const key = foldCategoryName(categoryName);
  let count = 0;
  for (const id of ids) {
    const summary = summaries.find((item) => item.id === id);
    if (!summary) continue;
    const tags = summary.categoryTags ?? [];
    if (tags.some((tag) => foldCategoryName(tag.name) === key)) count += 1;
  }
  return count === 0 ? 'none' : count === ids.length ? 'all' : 'mixed';
}

export function categorySelectionCount(
  categoryName: string,
  ids: string[],
  summaries: CategorySummary[],
): number {
  const key = foldCategoryName(categoryName);
  return summaries.filter(
    (summary) =>
      ids.includes(summary.id) &&
      (summary.categoryTags ?? []).some((tag) => foldCategoryName(tag.name) === key),
  ).length;
}
