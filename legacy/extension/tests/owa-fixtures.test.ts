import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const capture = new URL('./fixtures/owa/2026-12-04T15-26-07-754Z/', import.meta.url);
const followUp = new URL('./fixtures/owa/2026-12-04T16-16-28-422Z/', import.meta.url);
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

function readFollowUp(name: string) {
  return JSON.parse(readFileSync(new URL(`${name}.json`, followUp), 'utf8'));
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

describe('S1 follow-up evidence', () => {
  it('distinguishes indexed header paging from seek-to-condition body paging', () => {
    expect(readFollowUp('FindConversation.default.49').request).toMatchObject({
      payloadMode: 'url-post-data-header',
      headerEncoding: 'percent-encoded-json',
      body: { Body: { Paging: { __type: 'IndexedPageView:#Exchange' } } },
    });
    expect(readFollowUp('FindConversation.default.54').request).toMatchObject({
      payloadMode: 'body',
      body: { Body: { Paging: { __type: 'SeekToConditionPageView:#Exchange' } } },
    });
  });

  it('retains the search session ordering and direct conversation results', () => {
    const records = readFileSync(new URL('timeline.jsonl', followUp), 'utf8').trim().split('\n')
      .map((line) => JSON.parse(line) as { sequence?: number; event: string; action?: string; canaryVisibleToPage?: boolean });
    const actions = [110, 117, 155].map((sequence) => records.find((r) => r.event === 'request' && r.sequence === sequence)?.action);
    expect(actions).toEqual(['StartSearchSession', 'ExecuteSearch', 'EndSearchSession']);
    expect(records.find((r) => r.event === 'session-check')).toEqual({ event: 'session-check', canaryVisibleToPage: true });
    const { request, response } = readFollowUp('ExecuteSearch.default.117');
    expect(request.body.Body.SearchSessionId).toBe('[redacted]');
    expect(response.body.Body.SearchResults).toMatchObject({ MoreResultsAvailable: true });
    expect(response.body.Body.SearchResults.Conversations[0]).toHaveProperty('ConversationId.Id');
  });

  it('preserves people hit and no-hit paths and calendar wire formats', () => {
    expect(readFollowUp('FindPeople.query.112').response.body.Body.ResultSet[0]).toMatchObject({
      EmailAddress: { EmailAddress: 'fixture@example.invalid' },
    });
    expect(readFollowUp('FindPeople.query.142').response.body.Body.ResultSet).toEqual([]);
    const { request, response } = readFollowUp('GetCalendarView.default.44');
    expect(request.body.Body.RangeStart).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}$/);
    expect(response.body.Body.Items[0]).toMatchObject({ CalendarItemType: 'Occurrence' });
    expect(response.body.Body.Items[0].Start).toMatch(/[+-]\d{2}:\d{2}$/);
  });
});
