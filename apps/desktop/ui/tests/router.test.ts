import { describe, expect, it } from 'vitest';
import { parseHash, pathFor } from '@/router';

// Exchange ids are base64 and may contain "/", "+" and "=".
const folderId = 'AAMkADU1NDYz/AAQBmTGNu2GNYSb0K567/FYtlAAAAAAEMAAA=';
const itemId = 'AAMkADU1/NDYzAEMAAA+Zz=';

describe('mail routes with Exchange ids', () => {
  it('round-trips a folder and conversation id that contain slashes', () => {
    const path = pathFor({ name: 'mail', folderId, conversationId: itemId });
    expect(parseHash(`#${path}`)).toEqual({
      name: 'mail',
      folderId,
      conversationId: itemId,
      messageId: itemId,
    });
  });

  it('keeps an encoded folder id intact when no conversation is open', () => {
    const route = parseHash(`#/mail/${encodeURIComponent(folderId)}`);
    expect(route).toMatchObject({ name: 'mail', folderId });
  });
});
