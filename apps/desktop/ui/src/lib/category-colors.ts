import type { CategoryColor } from '@/api/types';

export const categoryColors: CategoryColor[] = [
  'red',
  'orange',
  'yellow',
  'green',
  'teal',
  'blue',
  'purple',
  'pink',
  'gray',
  'brown',
];

export const categoryClasses: Record<CategoryColor, { tint: string; text: string; solid: string; border: string }> = {
  red: { tint: 'bg-cat-red-tint', text: 'text-cat-red-text', solid: 'bg-cat-red-solid', border: 'border-cat-red-solid' },
  orange: { tint: 'bg-cat-orange-tint', text: 'text-cat-orange-text', solid: 'bg-cat-orange-solid', border: 'border-cat-orange-solid' },
  yellow: { tint: 'bg-cat-yellow-tint', text: 'text-cat-yellow-text', solid: 'bg-cat-yellow-solid', border: 'border-cat-yellow-solid' },
  green: { tint: 'bg-cat-green-tint', text: 'text-cat-green-text', solid: 'bg-cat-green-solid', border: 'border-cat-green-solid' },
  teal: { tint: 'bg-cat-teal-tint', text: 'text-cat-teal-text', solid: 'bg-cat-teal-solid', border: 'border-cat-teal-solid' },
  blue: { tint: 'bg-cat-blue-tint', text: 'text-cat-blue-text', solid: 'bg-cat-blue-solid', border: 'border-cat-blue-solid' },
  purple: { tint: 'bg-cat-purple-tint', text: 'text-cat-purple-text', solid: 'bg-cat-purple-solid', border: 'border-cat-purple-solid' },
  pink: { tint: 'bg-cat-pink-tint', text: 'text-cat-pink-text', solid: 'bg-cat-pink-solid', border: 'border-cat-pink-solid' },
  gray: { tint: 'bg-cat-gray-tint', text: 'text-cat-gray-text', solid: 'bg-cat-gray-solid', border: 'border-cat-gray-solid' },
  brown: { tint: 'bg-cat-brown-tint', text: 'text-cat-brown-text', solid: 'bg-cat-brown-solid', border: 'border-cat-brown-solid' },
};

export function isCategoryColor(value: string): value is CategoryColor {
  return (categoryColors as string[]).includes(value);
}

export function colorForAddress(address: string): CategoryColor {
  let hash = 0;
  for (const character of address.toLowerCase()) hash = (hash * 31 + character.charCodeAt(0)) >>> 0;
  return categoryColors[hash % categoryColors.length] ?? 'blue';
}

/**
 * Exchange stores 25 presets (`preset0`–`preset24`). Their RGB values map onto
 * the 10 design colors; `None` maps to gray. Unknown values fall back to gray.
 */
const presetList: CategoryColor[] = [
  'red',     // 0 Red
  'orange',  // 1 Orange
  'brown',   // 2 Brown
  'yellow',  // 3 Yellow
  'green',   // 4 Green
  'teal',    // 5 Teal
  'green',   // 6 Olive (10-color palette has no olive)
  'blue',    // 7 Blue
  'purple',  // 8 Purple
  'pink',    // 9 Cranberry
  'gray',    // 10 Steel
  'gray',    // 11 DarkSteel
  'gray',    // 12 Gray
  'gray',    // 13 DarkGray
  'gray',    // 14 Black
  'red',     // 15 DarkRed
  'orange',  // 16 DarkOrange
  'brown',   // 17 DarkBrown
  'yellow',  // 18 DarkYellow
  'green',   // 19 DarkGreen
  'teal',    // 20 DarkTeal
  'green',   // 21 DarkOlive
  'blue',    // 22 DarkBlue
  'purple',  // 23 DarkPurple
  'pink',    // 24 DarkCranberry
];

/** Microsoft's Preset0..Preset24 table mapped onto the 10 design colors. */
export function fromExchangePreset(preset: string): CategoryColor {
  const value = preset.trim().toLowerCase().replace(/^preset/, '');
  if (value === '' || value === 'none') return 'gray';
  const index = Number(value);
  if (!Number.isInteger(index) || index < 0 || index >= presetList.length) return 'gray';
  return presetList[index] ?? 'gray';
}

const canonicalPreset: Record<CategoryColor, number> = {
  red: 0,
  orange: 1,
  brown: 2,
  yellow: 3,
  green: 4,
  teal: 5,
  blue: 7,
  purple: 8,
  pink: 9,
  gray: 12,
};

/** The canonical preset written for each design color. */
export function toExchangePreset(color: CategoryColor): number {
  return canonicalPreset[color];
}

export function nextCategoryColor(used: CategoryColor[]): CategoryColor {
  return categoryColors.find((color) => !used.includes(color)) ?? 'gray';
}
