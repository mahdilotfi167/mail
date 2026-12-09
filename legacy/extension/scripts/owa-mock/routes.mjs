import { randomUUID } from 'node:crypto';
import { wireActions } from './mailbox.mjs';
import { bodyPlain, labelOf } from './search.mjs';

const html = value => String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const href = (folder, item, offset) => `/owa/?${new URLSearchParams({ Folder: folder, ...(item && { ItemID: item }), ...(offset && { Offset: offset }) })}#path=/mail`;
const headers = { 'cache-control': 'no-store', 'referrer-policy': 'same-origin',
  'content-security-policy': "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'",
  'x-content-type-options': 'nosniff', 'cross-origin-resource-policy': 'same-origin' };

function renderItem(item) {
  if (!item) return '<h2>Pick a message to set the current Outlook item</h2>';
  const rows = [['From', labelOf(item.From ?? item.Organizer)], ['To', item.ToRecipients?.map(labelOf).join(', ')],
    ['Cc', item.CcRecipients?.map(labelOf).join(', ')], ['Bcc', item.BccRecipients?.map(labelOf).join(', ')],
    ['Date', item.DateTimeSent ?? item.DateTimeReceived ?? item.Start], ['Categories', item.Categories?.join(', ')],
    ['Attachments', item.Attachments?.map(file => file.Name).join(', ')]];
  return `<h2><bdi>${html(item.Subject || '(no subject)')}</bdi></h2><p>Item ID: <code>${html(item.ItemId.Id)}</code> · Revision: <code>${html(item.ItemId.ChangeKey)}</code></p>
    <dl>${rows.filter(([, value]) => value).map(([field, value]) => `<dt>${field}</dt><dd><bdi>${html(value)}</bdi></dd>`).join('')}</dl>
    <details><summary>Plain-text preview</summary><pre dir="auto">${html(bodyPlain(item).slice(0, 8000))}</pre></details>
    <p>This item is selected for “summarize the open email.”</p>`;
}

function render(mailbox, url, fault) {
  const folders = mailbox.folders(), item = mailbox.getItem(url.searchParams.get('ItemID'));
  const requested = url.searchParams.get('Folder');
  const folder = folders.find(value => value.id === requested)?.id ?? item?.ParentFolderId.Id ?? mailbox.defaultFolder();
  const all = mailbox.browse(folder), stats = mailbox.stats(), writes = mailbox.outbox();
  const offset = Math.min(Math.max(0, Number.parseInt(url.searchParams.get('Offset') ?? '0', 10) || 0), Math.max(0, Math.ceil(all.length / 30) - 1) * 30);
  const controls = [ ['reset', 'Reset mailbox'], fault === 'expired' ? ['resume', 'Restore session'] : ['expire', 'Expire session'],
    fault === 'canary' ? ['resume', 'Restore canary'] : ['canary', 'Reject canary'], ...(item ? [['touch', 'Change selected item revision']] : []) ];
  return `<!doctype html><html lang="en"><meta charset="utf-8"><title>Offline Mock Outlook</title><style>
    body{font:16px system-ui;margin:2rem auto;max-width:72rem;padding:0 1rem;color:#1c2330;background:#f4f6fa}h1{margin-bottom:0}section,aside{background:white;border:1px solid #c8d2df;padding:1rem;border-radius:.5rem}main{display:grid;grid-template-columns:16rem minmax(0,1fr);gap:1rem;margin-top:1rem}a,button{color:#174c95}li{margin:.35rem 0}form{display:flex;flex-wrap:wrap;gap:.5rem}button{padding:.35rem .7rem}pre{white-space:pre-wrap;overflow-wrap:anywhere;max-height:24rem;overflow:auto}@media(max-width:720px){main{grid-template-columns:1fr}}
    </style><h1>Offline Mock Outlook</h1><p>Local test mailbox • ${stats.messages} messages • ${stats.events} events • ${stats.folders} folders. No mail is delivered.</p>
    <p>Changes are in memory only. A restart restores the original mailbox; the export files are never modified.</p>
    <p>Session: <strong>${fault === 'expired' ? 'expired' : fault === 'canary' ? 'canary rejected' : 'active'}</strong>. Refresh to see changes made by the agent.</p>
    <form method="post" action="/owa/mock-control"><input type="hidden" name="ItemID" value="${html(item?.ItemId.Id)}"><input type="hidden" name="Folder" value="${html(folder)}">${controls.map(([action, label]) => `<button name="action" value="${action}">${label}</button>`).join('')}</form>
    <main><aside><h2>Folders</h2><ul>${folders.map(f => `<li><a href="${html(href(f.id))}"${f.id === folder ? ' aria-current="page"' : ''}><bdi>${html(f.path)}</bdi></a></li>`).join('')}</ul></aside>
    <div><section>${renderItem(item)}
    <ul>${all.slice(offset, offset + 30).map(entry => `<li><a href="${html(href(folder, entry.ItemId.Id, offset))}"><bdi>${html(entry.Subject || '(no subject)')}</bdi></a>${entry.IsDraft ? ' · draft' : ''}${entry.IsRead === false ? ' · unread' : ''}</li>`).join('') || '<li>Empty folder</li>'}</ul>
    ${offset ? `<a href="${html(href(folder, '', offset - 30))}">Previous page</a> · ` : ''}${offset + 30 < all.length ? `<a href="${html(href(folder, '', offset + 30))}">Next page</a>` : ''}</section>
    <section><h2>Simulated writes (${writes.length})</h2><ol reversed>${writes.slice(-30).reverse().map(write => `<li>${html(write.action)}${write.recipients !== undefined ? ` · ${write.recipients} recipients (not delivered)` : ''}${write.invitations ? ` · ${write.invitations} invitations (not delivered)` : ''}${write.response ? ` · ${html(write.response)}` : ''}</li>`).join('')}</ol></section></div></main></html>`;
}

export function decodeWire(action, method, headers, body) {
  if (method !== 'POST' || !action || !Object.hasOwn(wireActions, action) || headers.action !== action ||
    !/^application\/json\b/i.test(headers['content-type'] ?? '')) return undefined;
  const [version, mode] = wireActions[action];
  const encoded = headers['x-owa-urlpostdata'];
  try {
    if (mode === 'header' ? !encoded || encoded.length > 7000 || body : encoded || !body || body.length > 200_000) return undefined;
    const decoded = JSON.parse(mode === 'header' ? decodeURIComponent(encoded) : body);
    if (decoded?.__type !== `${action}JsonRequest:#Exchange` || decoded.Header?.__type !== 'JsonRequestHeaders:#Exchange' ||
      decoded.Header.RequestServerVersion !== version || decoded.Body?.__type !== `${action}Request:#Exchange`) return undefined;
    return decoded;
  } catch { return undefined; }
}

export function createMockHandler(mailbox) {
  let canary = randomUUID(), fault;
  const cookie = () => `X-OWA-CANARY=${canary}; Path=/owa/; SameSite=Strict`;
  const response = (status, body = '', extra = {}) => ({ status, headers: { ...headers, ...extra }, body });
  return async ({ url, method, incoming, body }) => {
    // Same-origin browser requests only. No CORS, cross-site forms, or public network listener.
    const fetchSite = incoming['sec-fetch-site'];
    const navigation = method === 'GET' && incoming['sec-fetch-mode'] === 'navigate' && incoming['sec-fetch-dest'] === 'document';
    if (!navigation && ((incoming.origin && incoming.origin !== url.origin) || (fetchSite && !['same-origin', 'none'].includes(fetchSite)))) return response(403);
    const matchesCookie = incoming.cookie?.split(/;\s*/).includes(`X-OWA-CANARY=${canary}`);
    if (['/', '/owa'].includes(url.pathname) && method === 'GET') return response(302, '', { location: '/owa/' });
    if (url.pathname === '/owa/' && method === 'GET') return response(200, render(mailbox, url, fault), {
      'content-type': 'text/html; charset=utf-8', 'set-cookie': cookie(),
    });
    if (url.pathname === '/owa/mock-control' && method === 'POST') {
      if (!matchesCookie || incoming.origin !== url.origin || !/^application\/x-www-form-urlencoded\b/i.test(incoming['content-type'] ?? '')) return response(403);
      const form = new URLSearchParams(body ?? ''), command = form.get('action'), id = form.get('ItemID');
      if (command === 'reset' || command === 'resume') {
        if (command === 'reset') mailbox.reset();
        fault = undefined;
        canary = randomUUID();
      } else if (command === 'touch' && mailbox.getItem(id)) mailbox.touch(id);
      else if (command === 'expire') fault = 'expired';
      else if (command === 'canary') fault = 'canary';
      else return response(400);
      const target = href(form.get('Folder') || mailbox.defaultFolder(), command === 'reset' ? '' : id);
      return response(303, '', { location: target, 'set-cookie': cookie() });
    }
    if (url.pathname !== '/owa/service.svc') return response(404);
    if (fault === 'expired') return response(440);
    if (fault === 'canary' || !matchesCookie || incoming['x-owa-canary'] !== canary) return response(449);
    const action = url.searchParams.get('action');
    const envelope = decodeWire(action, method, incoming, body);
    if (!envelope) return response(400, 'Unsupported mock OWA request format');
    try { return response(200, JSON.stringify(await mailbox.dispatch(action, envelope)), { 'content-type': 'application/json; charset=utf-8' }); }
    catch { return response(500, 'Mock OWA action failed'); }
  };
}
