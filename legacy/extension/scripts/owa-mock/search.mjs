import { asText, list } from './import.mjs';

export const fold = value => asText(value).normalize('NFKC').toLowerCase().replace(/[يى]/g, 'ی').replace(/ك/g, 'ک')
  .replace(/[\u200B-\u200F]/g, '').replace(/[۰-۹٠-٩]/g, value => String(value.charCodeAt(0) - (value <= '٩' ? 0x660 : 0x6f0)));
export const labelOf = value => [value?.Mailbox ?? value].flatMap(value => [value?.Name, value?.EmailAddress]).filter(Boolean).join(' ');
export const bodyPlain = item => item.Body?.BodyType === 'HTML' ? asText(item.Body.Value).replace(/<[^>]*>/g, ' ') : asText(item.Body?.Value);

function tokenize(query) {
  const tokens = [];
  const pattern = /\s+|[()]|(?:[\w]+:)?"(?:\\.|[^"\\])*"|[^\s()"]+/gy;
  while (pattern.lastIndex < query.length) {
    const match = pattern.exec(query);
    if (!match) return [];
    if (match[0].trim()) tokens.push(match[0]);
    if (tokens.length > 80) return [];
  }
  return tokens;
}

export function compileSearch(query, folderPath) {
  const tokens = tokenize(fold(query)), take = () => tokens.shift(), peek = () => tokens[0];
  const includes = (value, expected) => fold(value).includes(expected);
  const date = (value, expected) => {
    const m = /^(>=|<=|>|<|=)?(\d{4}-\d{2}-\d{2})(?:\.\.(\d{4}-\d{2}-\d{2}))?$/.exec(expected);
    if (!value || !m) return false;
    const [, op, start, end] = m, day = value.slice(0, 10);
    if (end) return day >= start && day <= end;
    return op === '>=' ? day >= start : op === '<=' ? day <= start : op === '>' ? day > start : op === '<' ? day < start : day === start;
  };
  const term = token => env => {
    const { item } = env;
    const match = /^(\w+):(.*)$/.exec(token);
    const key = match?.[1], value = (match?.[2] ?? token).replace(/^"|"$/g, '').replace(/\\"/g, '"');
    const contacts = values => list(values).some(entry => includes(labelOf(entry), value));
    const bool = (actual) => ['yes', 'true', '1'].includes(value) ? actual === true : ['no', 'false', '0'].includes(value) && actual === false;
    if (!value) return false;
    switch (key) {
      case 'from': case 'sender': return includes(labelOf(item.From ?? item.Sender), value);
      case 'to': return contacts(item.ToRecipients);
      case 'cc': return contacts(item.CcRecipients);
      case 'bcc': return contacts(item.BccRecipients);
      case 'participants': return includes(labelOf(item.From ?? item.Sender), value) || contacts([...list(item.ToRecipients), ...list(item.CcRecipients)]);
      case 'subject': return includes(item.Subject, value);
      case 'body': return includes(env.body(), value);
      case 'folder': case 'in': return includes(folderPath(item.ParentFolderId?.Id), value);
      case 'received': return date(item.DateTimeReceived, value);
      case 'sent': return date(item.DateTimeSent, value);
      case 'isread': case 'read': return bool(item.IsRead);
      case 'is': return value === 'unread' ? !item.IsRead : value === 'read' ? item.IsRead : value === 'draft' ? item.IsDraft : false;
      case 'hasattachments': case 'hasattachment': return bool(item.HasAttachments);
      case 'has': return value === 'attachment' && item.HasAttachments;
      case 'attachment': return list(item.Attachments).some(entry => includes(entry.Name, value));
      case 'category': return list(item.Categories).some(entry => includes(entry, value));
      default: return includes(item.Subject, match ? token : value) || includes(env.body(), match ? token : value) ||
        includes(labelOf(item.From ?? item.Sender), value) || contacts(item.ToRecipients);
    }
  };
  function atom() {
    const token = take();
    if (token === 'not') { const next = atom(); return env => !next(env); }
    if (token === '(') {
      const next = or();
      if (take() !== ')') throw new Error('Unclosed query');
      return next;
    }
    if (!token || ['and', 'or', ')'].includes(token)) throw new Error('Missing term');
    return token.startsWith('-') && token.length > 1 ? env => !term(token.slice(1))(env) : term(token);
  }
  function and() {
    const terms = [atom()];
    while (peek() && peek() !== ')' && peek() !== 'or') {
      if (peek() === 'and') take();
      terms.push(atom());
    }
    return env => terms.every(match => match(env));
  }
  function or() {
    const terms = [and()];
    while (peek() === 'or') { take(); terms.push(and()); }
    return env => terms.some(match => match(env));
  }
  if (!tokens.length) throw new Error('Invalid query');
  const match = or();
  if (tokens.length) throw new Error('Invalid query');
  return item => {
    let text;
    return match({ item, body: () => text ??= `${item.Preview ?? ''} ${bodyPlain(item)}` });
  };
}
