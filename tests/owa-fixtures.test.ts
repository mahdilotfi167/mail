import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const capture = new URL('./fixtures/owa/2026-12-04T15-26-07-754Z/', import.meta.url);
const samples = [
  ['CreateItem', 'draft', 'V2015_10_15', 'body', 'batched'],
  ['ExecuteSearch', 'default', 'V2016_06_15', 'url-post-data-header', 'direct'],
  ['FindConversation', 'default', 'V2016_02_03', 'url-post-data-header', 'direct'],
  ['FindItem', 'default', 'Exchange2016', 'url-post-data-header', 'batched'],
  ['FindPeople', 'default', 'Exchange2013', 'url-post-data-header', 'direct'],
  ['GetCalendarFolders', 'default', null, 'url-post-data-header', null],
  ['GetCalendarView', 'default', 'V2017_08_18', 'url-post-data-header', 'direct'],
  ['GetConversationItems', 'default', 'V2017_08_18', 'url-post-data-header', 'batched'],
  ['GetItem', 'default', 'Exchange2015', 'url-post-data-header', 'batched'],
] as const;

function readFixture(action: string, variant = 'default') {
  return JSON.parse(readFileSync(new URL(`${action}.${variant}.json`, capture), 'utf8'));
}

describe('S1 capture evidence', () => {
  it.each(samples)('%s (%s) preserves the observed request and response shape', (action, variant, version, mode, statusShape) => {
    const { request, response } = readFixture(action, variant);
    expect(request).toMatchObject({ method: 'POST', path: '/owa/service.svc', action, actionInQuery: true, payloadMode: mode });
    expect(Object.keys(request).sort()).toEqual(['action', 'actionInQuery', 'body', 'headerNames', 'method', 'path', 'payloadMode']);
    expect(request.headerNames).toContain('x-owa-canary');
    expect(request.headerNames.includes('x-owa-urlpostdata')).toBe(mode === 'url-post-data-header');
    expect(response.status).toBe(200);

    if (version === null) {
      expect(request.body).toEqual({});
      expect(response.body).toEqual({});
      return;
    }

    expect(request.body).toMatchObject({
      __type: `${action}JsonRequest:#Exchange`,
      Header: { __type: 'JsonRequestHeaders:#Exchange', RequestServerVersion: version },
      Body: { __type: `${action}Request:#Exchange` },
    });
    expect(response.body.Header.ServerVersionInfo).toMatchObject({
      MajorVersion: 15, MinorVersion: 2, MajorBuildNumber: 2562, MinorBuildNumber: 57,
    });
    const body = response.body.Body;
    const statuses = statusShape === 'batched' ? body.ResponseMessages.Items : [body];
    expect(statuses.length).toBeGreaterThan(0);
    for (const status of statuses) expect(status).toMatchObject({ ResponseClass: 'Success', ResponseCode: 'NoError' });
  });

  it('keeps the conversation ID linked across the request and response while aliasing it', () => {
    const { request, response } = readFixture('GetConversationItems');
    const id = request.body.Body.Conversations[0].ConversationId.Id;
    const conversation = response.body.Body.ResponseMessages.Items[0].Conversation;
    expect(/^fixture-id-\d+$/.test(id)).toBe(true);
    expect(conversation.ConversationId.Id).toBe(id);
    expect(conversation.ConversationNodes[0].Items[0]).toMatchObject({
      __type: 'Message:#Exchange',
      UniqueBody: { BodyType: 'HTML', Value: '[redacted]' },
      From: { Mailbox: { EmailAddress: 'fixture@example.invalid' } },
    });
  });

  it('keeps draft creation distinct from send', () => {
    const { request } = readFixture('CreateItem', 'draft');
    expect(request.body.Body.MessageDisposition).toBe('SaveOnly');
  });
});
