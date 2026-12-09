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
const presetMap: Record<string, CategoryColor> = {
  preset0: 'red',
  preset1: 'orange',
  preset2: 'yellow',
  preset3: 'green',
  preset4: 'teal',
  preset5: 'blue',
  preset6: 'purple',
  preset7: 'pink',
  preset8: 'brown',
  preset9: 'gray',
  preset10: 'red',
  preset11: 'orange',
  preset12: 'yellow',
  preset13: 'green',
  preset14: 'teal',
  preset15: 'blue',
  preset16: 'purple',
  preset17: 'pink',
  preset18: 'brown',
  preset19: 'gray',
  preset20: 'red',
  preset21: 'orange',
  preset22: 'green',
  preset23: 'blue',
  preset24: 'purple',
  none: 'gray',
};

export function fromExchangePreset(preset: string): CategoryColor {
  return presetMap[preset.toLowerCase()] ?? 'gray';
}

export function nextCategoryColor(used: CategoryColor[]): CategoryColor {
  return categoryColors.find((color) => !used.includes(color)) ?? 'gray';
}
