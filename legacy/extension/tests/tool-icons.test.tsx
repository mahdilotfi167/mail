import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { ToolLine } from '../src/components/ai/tool-line';
import { toolIcon } from '../src/components/ai/tool-icons';
import { schemas } from '../src/owa/protocol';

vi.mock('@/i18n/i18n', () => ({ useI18n: () => ({ t: (key: string) => key }) }));

describe('chat tool icons', () => {
  it('reserves the neutral fallback for unrecognized tools', () => {
    expect(toolIcon('toString')).toBe(toolIcon('unknown_tool'));
    for (const name of Object.keys(schemas)) {
      expect(toolIcon(name), name).not.toBe(toolIcon('unknown_tool'));
    }
  });

  it.each([
    ['set_categories', 'tags'],
    ['set_flag', 'flag'],
    ['send_message', 'send'],
    ['move_messages', 'folder-input'],
    ['archive', 'archive'],
    ['delete_messages', 'trash-2'],
    ['list_messages', 'mails'],
    ['read_attachment_text', 'paperclip'],
    ['search_mail', 'search'],
    ['unknown_tool', 'wrench'],
  ])('renders %s with its matching icon', (name, icon) => {
    const html = renderToStaticMarkup(<ToolLine tool={{
      id: name, name, label: name, summary: '', status: 'completed', input: [], output: [],
    }} />);

    expect(html).toMatch(new RegExp(`<svg[^>]*lucide-${icon}\\b[^>]*aria-hidden="true"`));
  });
});
