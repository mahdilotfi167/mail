/**
 * Normalization used only for local filtering. Content shown to the user and
 * sent to tools keeps its original characters.
 */
export function normalizeForSearch(input: string): string {
  return input
    .normalize('NFKC')
    .replace(/[يى]/g, 'ی')
    .replace(/ك/g, 'ک')
    .replace(/[\u200C\u200D\u200E\u200F]/g, '')
    .replace(/[\u06F0-\u06F9]/g, (digit) =>
      String('۰۱۲۳۴۵۶۷۸۹'.indexOf(digit)),
    )
    .replace(/[\u0660-\u0669]/g, (digit) =>
      String('٠١٢٣٤٥٦٧٨٩'.indexOf(digit)),
    )
    .replace(/\s+/g, ' ')
    .trim()
    .toLowerCase();
}

export function fuzzyIncludes(haystack: string, needle: string): boolean {
  const normalizedNeedle = normalizeForSearch(needle);
  if (!normalizedNeedle) return true;
  const normalizedHaystack = normalizeForSearch(haystack);
  return normalizedNeedle
    .split(' ')
    .every((token) => normalizedHaystack.includes(token));
}
