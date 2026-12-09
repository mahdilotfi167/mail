import { describe, expect, it } from 'vitest';
import {
  checkEwsEndpoint,
  connectExchangeFields,
  isMailboxAddress,
} from '@/lib/account-setup';

describe('production Exchange sign-in fields', () => {
  it('accepts a standard HTTPS EWS endpoint', () => {
    expect(checkEwsEndpoint('https://mail.bluteam.ir/EWS/Exchange.asmx')).toEqual({
      ok: true,
      url: 'https://mail.bluteam.ir/EWS/Exchange.asmx',
    });
  });

  it('rejects insecure, invalid and credential-bearing endpoints', () => {
    expect(checkEwsEndpoint('')).toEqual({ ok: false, reason: 'required' });
    expect(checkEwsEndpoint('http://mail.bluteam.ir/EWS/Exchange.asmx')).toEqual({
      ok: false,
      reason: 'insecure',
    });
    expect(checkEwsEndpoint('not a url')).toEqual({ ok: false, reason: 'invalid' });
    expect(checkEwsEndpoint('https://user:secret@mail.bluteam.ir/EWS/Exchange.asmx')).toEqual({
      ok: false,
      reason: 'invalid',
    });
  });

  it('checks mailbox addresses without touching credentials', () => {
    expect(isMailboxAddress('owner@example.test')).toBe(true);
    expect(isMailboxAddress(' owner@example.test ')).toBe(true);
    expect(isMailboxAddress('owner')).toBe(false);
    expect(isMailboxAddress('owner@')).toBe(false);
  });

  it('builds only the non-secret connect_exchange fields', () => {
    const fields = connectExchangeFields({
      mailbox: ' owner@example.test ',
      endpoint: ' https://mail.example.test/EWS/Exchange.asmx ',
      username: ' EXAMPLE\\owner ',
      domain: ' EXAMPLE ',
    });

    expect(fields).toEqual({
      endpoint: 'https://mail.example.test/EWS/Exchange.asmx',
      username: 'EXAMPLE\\owner',
      domain: 'EXAMPLE',
      mailbox: 'owner@example.test',
    });
    expect('password' in fields).toBe(false);
    expect('method' in fields).toBe(false);
  });

  it('omits an empty domain and never includes a password', () => {
    const fields = connectExchangeFields({
      mailbox: 'owner@example.test',
      endpoint: 'https://mail.example.test/EWS/Exchange.asmx',
      username: 'owner@example.test',
      domain: '   ',
    });

    expect(fields).toEqual({
      endpoint: 'https://mail.example.test/EWS/Exchange.asmx',
      username: 'owner@example.test',
      mailbox: 'owner@example.test',
    });
    expect('password' in fields).toBe(false);
    expect('domain' in fields).toBe(false);
    expect('method' in fields).toBe(false);
  });
});
