import type {
  Account,
  ActivityEntry,
  AgentMessage,
  AgentState,
  AgentThread,
  Approval,
  Attachment,
  Automation,
  Banner,
  Calendar,
  CalendarEvent,
  CategoryDef,
  CategoryTag,
  Contact,
  ConversationSummary,
  Folder,
  MailContent,
  MailMessage,
  Settings,
  SyncState,
  Task,
} from './types';

export const now = new Date('2026-12-09T10:42:00.000Z');
const DAY = 86_400_000;
const HOUR = 3_600_000;

export const iso = (value: number) => new Date(value).toISOString();
const ago = (ms: number) => iso(now.getTime() - ms);
const ahead = (ms: number) => iso(now.getTime() + ms);

export const contacts = {
  sara: {
    id: 'p-sara',
    name: 'Sara Ahmadi',
    email: 'sara@bluteam.ir',
    title: 'Product lead',
    company: 'Bluteam',
  },
  ali: {
    id: 'p-ali',
    name: 'Ali R.',
    email: 'ali@ext.com',
    title: 'Finance manager',
    company: 'Northwind',
    external: true,
  },
  roya: {
    id: 'p-roya',
    name: 'Roya Karimi',
    email: 'roya@bluteam.ir',
    title: 'Design lead',
    company: 'Bluteam',
  },
  omid: {
    id: 'p-omid',
    name: 'Omid Rezaei',
    email: 'omid@bluteam.ir',
    title: 'Engineering manager',
    company: 'Bluteam',
  },
  mina: {
    id: 'p-mina',
    name: 'Mina Lotfi',
    email: 'mina@bluteam.ir',
    title: 'Customer success',
    company: 'Bluteam',
  },
  saraExt: {
    id: 'p-sara-ext',
    name: 'Sara Nowak',
    email: 's.nowak@contoso.com',
    title: 'Procurement',
    company: 'Contoso',
    external: true,
  },
  nasim: {
    id: 'p-nasim',
    name: 'Nasim Tehrani',
    email: 'nasim@bluteam.ir',
    title: 'People partner',
    company: 'Bluteam',
  },
  arman: {
    id: 'p-arman',
    name: 'Arman Jafari',
    email: 'arman@bluteam.ir',
    title: 'Data analyst',
    company: 'Bluteam',
  },
  maryam: {
    id: 'p-maryam',
    name: 'مریم حسینی',
    email: 'maryam@bluteam.ir',
    title: 'مدیر بازاریابی',
    company: 'بلوتیم',
  },
  reza: {
    id: 'p-reza',
    name: 'رضا محمدی',
    email: 'reza@bluteam.ir',
    title: 'توسعه‌دهنده',
    company: 'بلوتیم',
  },
} satisfies Record<string, Contact>;

export const accounts: Account[] = [
  {
    id: 'acc-1',
    displayName: 'Mina Lotfi',
    email: 'mina@bluteam.ir',
    color: 'blue',
    server: 'https://mail.bluteam.ir/EWS/Exchange.asmx',
    signInMethod: 'negotiate',
    status: 'ok',
    unread: 14,
  },
  {
    id: 'acc-2',
    displayName: 'Mina (Sales)',
    email: 'sales@bluteam.ir',
    color: 'teal',
    server: 'https://mail.bluteam.ir/EWS/Exchange.asmx',
    signInMethod: 'ntlm',
    status: 'ok',
    unread: 3,
  },
];

export const folders: Folder[] = [
  { id: 'f-inbox', accountId: 'acc-1', parentId: null, name: 'Inbox', kind: 'inbox', unread: 12, total: 8241, pinned: true },
  { id: 'f-drafts', accountId: 'acc-1', parentId: null, name: 'Drafts', kind: 'drafts', unread: 0, total: 3, pinned: true },
  { id: 'f-sent', accountId: 'acc-1', parentId: null, name: 'Sent', kind: 'sent', unread: 0, total: 1302, pinned: true },
  { id: 'f-archive', accountId: 'acc-1', parentId: null, name: 'Archive', kind: 'archive', unread: 0, total: 1123 },
  { id: 'f-deleted', accountId: 'acc-1', parentId: null, name: 'Deleted', kind: 'deleted', unread: 0, total: 44 },
  { id: 'f-junk', accountId: 'acc-1', parentId: null, name: 'Junk', kind: 'junk', unread: 0, total: 19 },
  { id: 'f-outbox', accountId: 'acc-1', parentId: null, name: 'Outbox', kind: 'outbox', unread: 0, total: 0 },
  { id: 'f-projects', accountId: 'acc-1', parentId: null, name: 'Projects', kind: 'custom', unread: 2, total: 214 },
  { id: 'f-projects-atlas', accountId: 'acc-1', parentId: 'f-projects', name: 'Atlas', kind: 'custom', unread: 1, total: 63 },
  { id: 'f-finance', accountId: 'acc-1', parentId: null, name: 'Finance', kind: 'custom', unread: 4, total: 342 },
  { id: 'f-team', accountId: 'acc-1', parentId: null, name: 'Team', kind: 'custom', unread: 0, total: 87 },
  { id: 'f-inbox-2', accountId: 'acc-2', parentId: null, name: 'Inbox', kind: 'inbox', unread: 3, total: 412, pinned: true },
  { id: 'f-drafts-2', accountId: 'acc-2', parentId: null, name: 'Drafts', kind: 'drafts', unread: 0, total: 0 },
  { id: 'f-sent-2', accountId: 'acc-2', parentId: null, name: 'Sent', kind: 'sent', unread: 0, total: 220 },
  { id: 'f-archive-2', accountId: 'acc-2', parentId: null, name: 'Archive', kind: 'archive', unread: 0, total: 58 },
  { id: 'f-deleted-2', accountId: 'acc-2', parentId: null, name: 'Deleted', kind: 'deleted', unread: 0, total: 2 },
  { id: 'f-junk-2', accountId: 'acc-2', parentId: null, name: 'Junk', kind: 'junk', unread: 0, total: 5 },
  { id: 'f-outbox-2', accountId: 'acc-2', parentId: null, name: 'Outbox', kind: 'outbox', unread: 0, total: 0 },
];

export const categories: CategoryDef[] = [
  { name: 'Finance', color: 'red', description: 'Invoices, receipts and payment reminders from vendors', aiEnabled: true, count: 1204, source: 'exchange' },
  { name: 'Project', color: 'blue', description: 'Project updates and planning threads', aiEnabled: true, count: 842, source: 'exchange' },
  { name: 'Newsletter', color: 'gray', description: 'Bulk marketing and subscriptions', aiEnabled: true, count: 318, source: 'exchange' },
  { name: 'Travel', color: 'teal', description: 'Trips, bookings and itineraries', aiEnabled: true, count: 96, source: 'exchange' },
  { name: 'HR', color: 'purple', description: 'People team and benefits', aiEnabled: true, count: 57, source: 'exchange' },
];

const colorToCategoryName: Record<string, string> = {
  red: 'Finance',
  blue: 'Project',
  gray: 'Newsletter',
  teal: 'Travel',
  purple: 'HR',
  green: 'Personal',
  orange: 'Travel',
  yellow: 'FYI',
  pink: 'Family',
  brown: 'Work',
};

export function categoryTagsFromColors(colors: string[]): CategoryTag[] {
  const seen = new Set<string>();
  const tags: CategoryTag[] = [];
  for (const color of colors) {
    const name = colorToCategoryName[color] ?? color;
    if (seen.has(name)) continue;
    seen.add(name);
    tags.push({ name, color: color as CategoryTag['color'] });
  }
  return tags;
}

export const calendars: Calendar[] = [
  { id: 'cal-work', name: 'Work', color: 'blue', visible: true, primary: true },
  { id: 'cal-personal', name: 'Personal', color: 'green', visible: true },
  { id: 'cal-birthdays', name: 'Birthdays', color: 'orange', visible: false },
];

export const settings: Settings = {
  theme: 'system',
  language: 'en',
  calendar: 'auto',
  digits: 'auto',
  density: 'comfortable',
  readingPane: 'right',
  conversationView: true,
  richMailInDark: false,
  markRead: 'after',
  undoSeconds: 5,
  warnExternal: true,
  notifications: true,
  notificationPreview: true,
  agentInstructions: 'Be concise. Never send mail without approval.',
  triage: true,
  hideSecrets: true,
  providers: [
    { id: 'prov-local', name: 'Ollama', kind: 'local', model: 'llama3.3', configured: true },
    { id: 'prov-cloud', name: 'OpenRouter', kind: 'openrouter', model: 'anthropic/claude-sonnet-4', configured: true },
  ],
  defaultModel: 'llama3.3',
  shortcutScheme: 'standard',
  singleKeyShortcuts: true,
  triageSummaryLanguage: 'ui',
  triageApplyCategories: 'suggest',
  triageWaitingDays: 3,
  triageMaxAgeDays: 3,
  triageDailyCap: 300,
  triageRowSummary: false,
  triagePaused: false,
  triageShowAllLabels: false,
  agentAutoContext: 'open-and-selected',
  triageModel: { provider: 'openrouter', model: 'anthropic/claude-haiku-4', contextWindow: 200_000, consentHost: 'openrouter.ai' },
};

export const tasks: Task[] = [
  { id: 't1', title: 'Send the revised Q4 budget to Sara', due: iso(now.getTime() + 4 * HOUR), done: false, sourceMessageId: 'm-budget-3' },
  { id: 't2', title: 'Review Atlas launch checklist', due: iso(now.getTime() + DAY), done: false },
  { id: 't3', title: 'Reply to Contoso procurement', due: iso(now.getTime() - 2 * HOUR), done: false, sourceMessageId: 'm-invoice-1' },
  { id: 't4', title: 'Book the Tehran offsite', due: iso(now.getTime() + 6 * DAY), done: false },
  { id: 't5', title: 'Approve design tokens update', due: iso(now.getTime() - 2 * DAY), done: false },
  { id: 't6', title: 'Sign the office lease', due: iso(now.getTime() - 9 * DAY), done: true },
];

export const banners: Banner[] = [];

export const sync: SyncState = {
  status: 'idle',
  message: 'Up to date',
  lastSyncedAt: ago(2 * 60_000),
};

const bodyText = `Hi Mina,

Thanks for the update. The revised numbers look right to me. I have two small questions before we lock the plan:

1. Does the travel line include the Tehran offsite in January?
2. Can we move the contractor budget into Q1 without changing the total?

If both are yes, I can approve this before Thursday.

Best,
Sara

> On Monday, Mina wrote:
> The attached sheet has the latest forecast. Nothing is final until Sara signs off.`;

const richHtml = `<div class="paper" style="background-color:rgb(255, 255, 255);color:rgb(37, 48, 53);padding:16px">
  <h2 style="color:rgb(11, 79, 156)">Q4 budget review — final draft</h2>
  <p>Mina, here is the revision we discussed. The table below reflects the numbers from Tuesday's call.</p>
  <table><thead><tr><th style="background-color:rgb(238, 244, 251)">Line</th><th style="background-color:rgb(238, 244, 251)">Q4</th><th style="background-color:rgb(238, 244, 251)">Change</th></tr></thead>
  <tbody><tr><td>Travel</td><td>42,000</td><td style="color:rgb(0, 119, 91)">+4,200</td></tr>
  <tr><td>Contractors</td><td>96,000</td><td style="color:rgb(180, 35, 24)">-8,000</td></tr>
  <tr><td><strong>Total</strong></td><td><strong>138,000</strong></td><td><strong>-3,800</strong></td></tr></tbody></table>
  <p>Please review the highlighted rows. I can send the signed version once finance confirms the exchange rate.</p>
  <p class="muted" style="color:rgb(88, 115, 129)">Sent from Outlook</p>
</div>`;

const faText = `سلام مینا،

گزارش این هفته آماده است. سه نکته باقی مانده:

۱. تصاویر صفحهٔ اصلی هنوز تأیید نشده‌اند.
۲. متن فارسی و انگلیسی باید هم‌زمان بازبینی شود.
۳. جلسهٔ پنجشنبه به ساعت ۱۰:۳۰ منتقل شد.

اگر موافق باشید، نسخهٔ نهایی را فردا صبح می‌فرستم.

با احترام،
رویا`;

function attachment(name: string, size: number, mime = 'application/octet-stream', kind: Attachment['kind'] = 'file'): Attachment {
  return {
    id: `att-${name.replace(/\W+/g, '-').toLowerCase()}`,
    name,
    size,
    mime,
    kind,
    inline: false,
    contentId: /image\//.test(mime) && name.startsWith('logo') ? name : undefined,
    dangerous: /\.(exe|js|scr|bat|msi|ps1|vbs|lnk)$/i.test(name),
  };
}

/** Build the reader content from a fixture that only declares a body. */
export function contentFromBody(body: MailMessage['body']): MailContent {
  if (body.text) {
    const splitAt = body.text.search(/\n{2,}>\s?/);
    if (splitAt > 0) {
      const unique = body.text.slice(0, splitAt).trim();
      const quotedText = body.text
        .slice(splitAt)
        .replace(/^\n{2,}>\s?/, '')
        .replace(/\n>\s?/g, '\n');
      return {
        text: unique,
        split: 'heuristic',
        quoted: [{
          headers: { to: [], cc: [] },
          text: quotedText,
        }],
      };
    }
  }
  return {
    html: body.html,
    text: body.text,
    split: 'none',
    quoted: [],
  };
}

export const attachments = {
  budget: attachment('budget-q4.xlsx', 24_576, 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'document'),
  deck: attachment('atlas-launch.pdf', 1_482_000, 'application/pdf', 'document'),
  invite: attachment('invite.ics', 2_048, 'text/calendar', 'calendar'),
  image: attachment('mockup.png', 384_000, 'image/png', 'image'),
  script: attachment('update.ps1', 4_096, 'text/plain', 'file'),
  logo: { ...attachment('logo.png', 6_048, 'image/png', 'image'), inline: true, contentId: 'logo@1x' },
};

interface Seed {
  summary: Omit<ConversationSummary, 'messageCount'> & { messageCount?: number };
  messages: MailMessage[];
}

const base = {
  accountId: 'acc-1',
  folderId: 'f-inbox',
  unread: false,
  flagged: false,
  categories: [] as ConversationSummary['categories'],
  importance: 'normal' as const,
  externalSender: false,
  remoteContent: false,
};

function message(input: Partial<MailMessage> & Pick<MailMessage, 'id' | 'conversationId' | 'from' | 'subject' | 'receivedAt'>): MailMessage {
  const body = input.body ?? { mode: 'text', text: bodyText };
  return {
    ...base,
    to: [contacts.mina],
    cc: [],
    bcc: [],
    replyTo: [],
    isMe: input.from.email === 'mina@bluteam.ir',
    preview: '',
    body,
    content: input.content ?? contentFromBody(body),
    attachments: [],
    ...input,
  };
}

const budgetMessages: MailMessage[] = [
  message({
    id: 'm-budget-1',
    conversationId: 'c-budget',
    from: contacts.ali,
    subject: 'Re: Q4 budget review',
    preview: 'The attached sheet has the latest forecast.',
    receivedAt: ago(3 * DAY),
    externalSender: true,
    attachments: [attachments.budget],
    body: { mode: 'paper', html: richHtml },
    remoteContent: true,
  }),
  message({
    id: 'm-budget-2',
    conversationId: 'c-budget',
    from: contacts.sara,
    subject: 'Re: Q4 budget review',
    preview: 'I checked the travel line with finance.',
    receivedAt: ago(2 * DAY + 3 * HOUR),
    body: { mode: 'text', text: 'I checked the travel line with finance. It includes the offsite, so no change is needed there.' },
  }),
  message({
    id: 'm-budget-3',
    conversationId: 'c-budget',
    from: contacts.sara,
    subject: 'Re: Q4 budget review',
    preview: 'Thanks for the update. Two small questions before we lock the plan…',
    receivedAt: ago(3 * HOUR),
    unread: true,
    flagged: true,
    categories: ['red', 'blue'],
    importance: 'high',
    attachments: [attachments.budget],
    body: { mode: 'text', text: bodyText },
  }),
];

const faMessages: MailMessage[] = [
  message({
    id: 'm-atlas-1',
    conversationId: 'c-atlas',
    from: contacts.roya,
    subject: 'به‌روزرسانی اطلس — نسخهٔ فارسی',
    preview: 'گزارش این هفته آماده است. سه نکته باقی مانده…',
    receivedAt: ago(4 * HOUR),
    unread: true,
    categories: ['blue'],
    body: { mode: 'text', text: faText },
  }),
  message({
    id: 'm-atlas-2',
    conversationId: 'c-atlas',
    from: contacts.reza,
    subject: 'Re: به‌روزرسانی اطلس — نسخهٔ فارسی',
    preview: 'تصاویر را دوباره بررسی کردم.',
    receivedAt: ago(2 * HOUR),
    unread: true,
    attachments: [attachments.logo],
    body: {
      mode: 'paper',
      html: `<div dir="rtl"><p>سلام مینا،</p><p>تصاویر را دوباره بررسی کردم. دو مورد در حالت تاریک کنتراست کافی ندارد.</p><p>لوگوی جدید را هم پیوست کردم.</p><p><img src="cid:logo@1x" alt="لوگو"></p><p>رضا</p></div>`,
    },
    content: {
      split: 'heuristic',
      html: `<div dir="rtl"><p>سلام مینا،</p><p>تصاویر را دوباره بررسی کردم. دو مورد در حالت تاریک کنتراست کافی ندارد.</p><p>لوگوی جدید را هم پیوست کردم.</p><p><img src="cid:logo@1x" alt="لوگو"></p><p>رضا</p></div>`,
      text: 'سلام مینا، تصاویر را دوباره بررسی کردم. دو مورد در حالت تاریک کنتراست کافی ندارد. لوگوی جدید را هم پیوست کردم. رضا',
      quoted: [
        {
          headers: { from: contacts.roya, sent: 'سه‌شنبه، ۱۷ آذر ۱۴۰۵، ۱۰:۴۰', to: [contacts.mina], cc: [], subject: 'به‌روزرسانی اطلس — نسخهٔ فارسی' },
          text: 'گزارش این هفته آماده است. سه نکته باقی مانده…',
          html: '<div dir="rtl"><p>گزارش این هفته آماده است. سه نکته باقی مانده.</p></div>',
        },
      ],
    },
    isMe: false,
  }),
];

const meetingStart = new Date(now.getTime() + 2 * DAY);
meetingStart.setUTCHours(8, 30, 0, 0);
const meetingEnd = new Date(meetingStart.getTime() + HOUR);

const meeting: NonNullable<MailMessage['meeting']> = {
  id: 'meet-1',
  title: 'Atlas launch review',
  start: meetingStart.toISOString(),
  end: meetingEnd.toISOString(),
  timeZone: 'Asia/Tehran',
  location: 'Room 4 · Blue team',
  organizer: contacts.omid,
  attendees: [contacts.mina, contacts.roya, contacts.sara, contacts.arman],
  myResponse: 'needs-action',
  conflicts: ['Weekly sync · 10:00–10:45'],
  conflictCount: 1,
  kind: 'request',
  invitees: [
    { contact: contacts.omid, optional: false, response: 'accepted' },
    { contact: contacts.mina, optional: false, response: 'needs-action' },
    { contact: contacts.roya, optional: false, response: 'tentative' },
    { contact: contacts.sara, optional: true, response: 'needs-action' },
    { contact: contacts.arman, optional: true, response: 'needs-action' },
  ],
  onlineUrl: 'https://teams.example.com/atlas-launch',
};

const meetingMessages: MailMessage[] = [
  message({
    id: 'm-meeting-1',
    conversationId: 'c-meeting',
    from: contacts.omid,
    subject: 'Invitation: Atlas launch review',
    preview: 'You are invited to Atlas launch review on Thursday.',
    receivedAt: ago(5 * HOUR),
    unread: true,
    flagged: true,
    categories: ['blue'],
    meeting,
    attachments: [attachments.invite],
    body: {
      mode: 'text',
      text: 'Hi all,\n\nWe will review the launch checklist and the last open design items. Please accept or decline by Wednesday.\n\nOmid',
    },
  }),
];

const longThread: MailMessage[] = Array.from({ length: 12 }, (_, index) => {
  const senders = [contacts.sara, contacts.omid, contacts.roya, contacts.arman];
  const from = senders[index % senders.length]!;
  return message({
    id: `m-planning-${index + 1}`,
    conversationId: 'c-planning',
    from,
    subject: 'Q4 planning thread',
    preview: index % 3 === 0 ? 'Here is the updated launch sequence and owners.' : 'One more note on the timeline…',
    receivedAt: ago((12 - index) * 5 * HOUR),
    unread: index > 9,
    body: {
      mode: 'text',
      text: `Round ${index + 1} of the planning thread.\n\nWe are tracking three workstreams: the desktop shell, the mailbox sync, and the approval flow. The critical path is still the runtime boundary.`,
    },
  });
});

const invoiceMessage = message({
  id: 'm-invoice-1',
  conversationId: 'c-invoice',
  from: contacts.saraExt,
  subject: 'Invoice 20418 — payment overdue',
  preview: 'Please find the overdue invoice attached. Payment was due on 1 December.',
  receivedAt: ago(26 * HOUR),
  unread: true,
  flagged: true,
  externalSender: true,
  categories: ['red'],
  attachments: [attachments.budget, attachments.script],
  body: {
    mode: 'adaptive',
    html: '<p>Hello,</p><p>Please find invoice <strong>20418</strong> attached. Payment was due on 1 December.</p><p>Could you confirm the transfer date today?</p><p>Regards,<br>Sara Nowak</p>',
  },
});

const externalMismatch = message({
  id: 'm-security-1',
  conversationId: 'c-security',
  from: { name: 'Microsoft 365 <billing@micr0soft-support.com>', email: 'billing@micr0soft-support.com', external: true },
  subject: 'Your mailbox storage is almost full',
  preview: 'Your account will be suspended unless you confirm your password.',
  receivedAt: ago(19 * HOUR),
  unread: true,
  externalSender: true,
  categories: ['gray'],
  body: {
    mode: 'adaptive',
    html: '<p>Your mailbox is almost full.</p><p><a href="https://micr0soft-support.com/verify">Confirm your password</a> to keep receiving mail.</p>',
  },
});

const newsletter = message({
  id: 'm-news-1',
  conversationId: 'c-news',
  from: { name: 'The Pragmatic Engineer', email: 'newsletter@pragmatic.example', external: true },
  subject: 'What changed in desktop apps this year',
  preview: 'Tauri 2, WebView differences, and the quiet return of local-first software.',
  receivedAt: ago(2 * DAY),
  externalSender: true,
  categories: ['gray'],
  body: {
    mode: 'adaptive',
    html: '<h2>What changed in desktop apps this year</h2><p>Tauri 2 reached broad adoption, and teams started treating webviews as a deployment target rather than a compromise.</p><ul><li>Local-first sync</li><li>Smaller bundles</li><li>Per-window capabilities</li></ul>',
  },
});

const draftMessage = message({
  id: 'm-draft-1',
  conversationId: 'c-draft',
  from: contacts.mina,
  subject: 'Re: Atlas launch — checklist',
  preview: 'I will send the final checklist after the review…',
  receivedAt: ago(90 * 60_000),
  draft: true,
  folderId: 'f-drafts',
  body: { mode: 'text', text: 'I will send the final checklist after the review on Thursday.\n\nBest,\nMina' },
});

const specials: Seed[] = [
  {
    summary: {
      ...base,
      id: 'c-budget',
      subject: 'Q4 budget review',
      participants: [contacts.sara, contacts.ali, contacts.mina],
      preview: 'Thanks for the update. Two small questions before we lock the plan…',
      receivedAt: ago(3 * HOUR),
      unreadCount: 1,
      messageCount: 3,
      hasAttachments: true,
      flagged: true,
      categories: ['red', 'blue'],
      importance: 'high',
      aiTriage: 'needs-reply',
    },
    messages: budgetMessages,
  },
  {
    summary: {
      ...base,
      id: 'c-atlas',
      subject: 'به‌روزرسانی اطلس — نسخهٔ فارسی',
      participants: [contacts.roya, contacts.reza, contacts.mina],
      preview: 'گزارش این هفته آماده است. سه نکته باقی مانده…',
      receivedAt: ago(2 * HOUR),
      unreadCount: 2,
      messageCount: 2,
      hasAttachments: false,
      categories: ['blue'],
      aiTriage: 'needs-reply',
    },
    messages: faMessages,
  },
  {
    summary: {
      ...base,
      id: 'c-meeting',
      subject: 'Invitation: Atlas launch review',
      participants: [contacts.omid, contacts.mina, contacts.roya],
      preview: 'You are invited to Atlas launch review on Thursday.',
      receivedAt: ago(5 * HOUR),
      unreadCount: 1,
      messageCount: 1,
      hasAttachments: true,
      flagged: true,
      categories: ['blue'],
      meeting: true,
      aiTriage: 'needs-reply',
    },
    messages: meetingMessages,
  },
  {
    summary: {
      ...base,
      id: 'c-planning',
      subject: 'Q4 planning thread',
      participants: [contacts.sara, contacts.omid, contacts.roya, contacts.arman],
      preview: 'Here is the updated launch sequence and owners.',
      receivedAt: ago(2 * HOUR),
      unreadCount: 2,
      messageCount: 12,
      hasAttachments: false,
      categories: ['blue'],
    },
    messages: longThread,
  },
  {
    summary: {
      ...base,
      id: 'c-invoice',
      subject: 'Invoice 20418 — payment overdue',
      participants: [contacts.saraExt, contacts.mina],
      preview: 'Please find the overdue invoice attached. Payment was due on 1 December.',
      receivedAt: ago(26 * HOUR),
      unreadCount: 1,
      messageCount: 1,
      hasAttachments: true,
      flagged: true,
      categories: ['red'],
      aiTriage: 'vip',
    },
    messages: [invoiceMessage],
  },
  {
    summary: {
      ...base,
      id: 'c-security',
      subject: 'Your mailbox storage is almost full',
      participants: [contacts.mina, { name: 'Microsoft billing', email: 'billing@micr0soft-support.com', external: true }],
      preview: 'Your account will be suspended unless you confirm your password.',
      receivedAt: ago(19 * HOUR),
      unreadCount: 1,
      messageCount: 1,
      hasAttachments: false,
      categories: ['gray'],
      aiTriage: 'notification',
    },
    messages: [externalMismatch],
  },
  {
    summary: {
      ...base,
      id: 'c-news',
      subject: 'What changed in desktop apps this year',
      participants: [{ name: 'The Pragmatic Engineer', email: 'newsletter@pragmatic.example', external: true }],
      preview: 'Tauri 2, WebView differences, and the quiet return of local-first software.',
      receivedAt: ago(2 * DAY),
      unreadCount: 0,
      messageCount: 1,
      hasAttachments: false,
      categories: ['gray'],
      aiTriage: 'newsletter',
    },
    messages: [newsletter],
  },
  {
    summary: {
      ...base,
      id: 'c-draft',
      subject: 'Re: Atlas launch — checklist',
      participants: [contacts.mina, contacts.omid],
      preview: 'I will send the final checklist after the review…',
      receivedAt: ago(90 * 60_000),
      unreadCount: 0,
      messageCount: 1,
      hasAttachments: false,
      categories: ['blue'],
      draft: true,
      folderId: 'f-drafts',
    },
    messages: [draftMessage],
  },
];

const generatedSendersEn = ['Sara Ahmadi', 'Omid Rezaei', 'Roya Karimi', 'Arman Jafari', 'Nasim Tehrani', 'Ali R.', 'Sara Nowak', 'Mina Lotfi'];
const generatedSendersFa = ['مریم حسینی', 'رضا محمدی', 'سارا احمدی', 'امید رضایی', 'رویا کریمی'];
const subjectsEn = [
  'Weekly project update',
  'Design review notes',
  'Re: customer escalation',
  'Invoice reminder',
  'Meeting follow-up',
  'Access request',
  'Release checklist',
  'Quarterly numbers',
  'Travel itinerary',
  'Contract amendment',
  'Your subscription receipt',
  'Team offsite planning',
];
const subjectsFa = [
  'به‌روزرسانی هفتگی پروژه',
  'یادداشت جلسهٔ طراحی',
  'پاسخ: پیگیری مشتری',
  'یادآوری صورت‌حساب',
  'پیگیری جلسه',
  'درخواست دسترسی',
  'فهرست انتشار',
  'اعداد سه‌ماهه',
  'برنامهٔ سفر',
  'اصلاحیهٔ قرارداد',
];
const previewsEn = [
  'I attached the latest version and marked the open items.',
  'Could you take a look before tomorrow morning?',
  'We need one more approval to move forward.',
  'The numbers are in the shared sheet now.',
  'No action needed, just keeping you in the loop.',
];

function mulberry32(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = mulberry32(20261209);
const pick = <T,>(values: T[]): T => values[Math.floor(random() * values.length)]!;

export const folderForIndex = (index: number): Folder => {
  if (index % 67 === 0) return folders.find((folder) => folder.id === 'f-finance')!;
  if (index % 53 === 0) return folders.find((folder) => folder.id === 'f-archive')!;
  if (index % 47 === 0) return folders.find((folder) => folder.id === 'f-projects')!;
  if (index % 41 === 0) return folders.find((folder) => folder.id === 'f-deleted')!;
  if (index % 37 === 0) return folders.find((folder) => folder.id === 'f-junk')!;
  return folders[0]!;
};

export function generatedConversation(index: number): { summary: ConversationSummary; messages: MailMessage[] } {
  const account = index % 11 === 0 ? accounts[1]! : accounts[0]!;
  const folder = account.id === 'acc-1' ? folderForIndex(index) : folders.find((item) => item.id === 'f-inbox-2')!;
  const persian = index % 3 === 0;
  const name = persian ? pick(generatedSendersFa) : pick(generatedSendersEn);
  const email = persian ? `user${index}@bluteam.ir` : `${name.toLowerCase().replace(/[^a-z]+/g, '.')}@${index % 4 === 0 ? 'partner.example' : 'bluteam.ir'}`;
  const external = !email.endsWith('@bluteam.ir');
  const subject = persian
    ? `${pick(subjectsFa)} ${index + 1}`
    : `${pick(subjectsEn)} ${index + 1}`;
  const received = now.getTime() - (index + 8) * 37 * 60_000;
  const unread = index % 4 === 0;
  const count = index % 11 === 0 ? 2 + (index % 4) : 1;
  const category = index % 5 === 0 ? 'red' : index % 7 === 0 ? 'blue' : index % 11 === 0 ? 'gray' : undefined;
  const contact: Contact = { id: `gen-p-${index}`, name, email, external };
  const summary: ConversationSummary = {
    id: `c-gen-${index}`,
    accountId: account.id,
    folderId: folder.id,
    subject,
    participants: [contact, contacts.mina],
    preview: persian ? 'نسخهٔ تازه را پیوست کردم؛ موارد باز مشخص شده‌اند.' : pick(previewsEn),
    receivedAt: iso(received),
    unreadCount: unread ? 1 : 0,
    messageCount: count,
    hasAttachments: index % 6 === 0,
    flagged: index % 13 === 0,
    categories: category ? [category] : [],
    importance: index % 17 === 0 ? 'high' : 'normal',
    aiTriage: index % 5 === 0 ? 'fyi' : index % 9 === 0 ? 'needs-reply' : undefined,
  };
  const msgs: MailMessage[] = Array.from({ length: count }, (_, offset) =>
    message({
      id: `m-gen-${index}-${offset + 1}`,
      conversationId: summary.id,
      from: offset === count - 1 ? contact : contacts.mina,
      to: offset === count - 1 ? [contacts.mina] : [contact],
      subject,
      preview: summary.preview,
      receivedAt: iso(received + offset * HOUR),
      unread: unread && offset === count - 1,
      externalSender: external,
      flagged: summary.flagged,
      categories: summary.categories,
      importance: summary.importance,
      folderId: folder.id,
      accountId: account.id,
      attachments: summary.hasAttachments ? [attachments.deck] : [],
      body: {
        mode: 'text',
        text: persian
          ? `سلام،\n\nاین پیام نمونهٔ شمارهٔ ${index + 1} است. لطفاً پیش از پایان روز بررسی کنید.\n\nبا احترام،\n${name}`
          : `Hi Mina,\n\nThis is synthetic message ${index + 1}. Please review it before the end of the day.\n\nBest,\n${name}`,
      },
    }),
  );
  return { summary, messages: msgs };
}

/** Run to fill the list to 10,000 synthetic conversations. */
export function createConversationIndex(): Map<string, { summary: ConversationSummary; messages: MailMessage[] }> {
  const index = new Map<string, { summary: ConversationSummary; messages: MailMessage[] }>();
  for (const seed of specials) {
    const summary = {
      ...seed.summary,
      messageCount: seed.summary.messageCount ?? seed.messages.length,
      categoryTags: seed.summary.categoryTags ?? categoryTagsFromColors(seed.summary.categories),
    };
    const messages = seed.messages.map((message) => ({
      ...message,
      categoryTags: message.categoryTags ?? categoryTagsFromColors(message.categories),
    }));
    index.set(summary.id, { summary, messages });
  }
  for (let i = 0; i < 10_000 - specials.length; i += 1) {
    const conversation = generatedConversation(i);
    conversation.summary.categoryTags = categoryTagsFromColors(conversation.summary.categories);
    conversation.messages = conversation.messages.map((message) => ({
      ...message,
      categoryTags: categoryTagsFromColors(message.categories),
    }));
    index.set(conversation.summary.id, conversation);
  }
  return index;
}

const approvalRecipient = { contact: { ...contacts.sara }, external: false };

export const pendingApproval: Approval = {
  id: 'approval-1',
  op: 'save_draft',
  actionTitle: 'Save draft reply to Sara',
  source: 'Chat “Budget follow-up” · 10:44',
  requestedAt: ago(3 * 60_000),
  expiresAt: ahead(15 * 60_000),
  risk: 'normal',
  warnings: [
    { kind: 'external', text: '1 recipient is outside your organization.' },
    { kind: 'new-recipient', text: 'Sara is not a new recipient, but this draft includes a new attachment.' },
  ],
  recipients: [approvalRecipient, { contact: contacts.ali, external: true, newRecipient: true }],
  subject: 'Re: Q4 budget review',
  body: `Hi Sara,

Yes to both. The travel line includes the Tehran offsite, and we can move the contractor budget into Q1 without changing the total.

I attached the revised sheet. Let me know if Thursday still works for sign-off.

Best,
Mina`,
  bodyLabel: 'Written by the assistant',
  attachments: [attachments.budget],
  explanation: 'The assistant kept the reply short, confirmed both questions, and attached the same budget sheet from the thread.',
  changeKey: 'ck-budget-3',
};

export const agentMessages: AgentMessage[] = [
  {
    id: 'am-1',
    role: 'user',
    createdAt: ago(8 * 60_000),
    text: 'Summarize my unread mail and draft a reply to Sara about the budget.',
    parts: [
      { type: 'text', text: 'Summarize my unread mail and draft a reply to Sara about the budget.' },
      {
        type: 'context',
        items: [
          { ref: 'm1', kind: 'conversation', label: 'Q4 budget review', state: 'attached', tokens: 640 },
          { ref: 'p1', kind: 'person', label: 'Sara Ahmadi', state: 'attached', tokens: 24 },
        ],
      },
    ],
  },
  {
    id: 'am-2',
    role: 'assistant',
    createdAt: ago(7 * 60_000),
    parts: [
      { type: 'reasoning', text: 'I should search Inbox for unread messages, then read the budget thread and prepare a short reply. The draft needs approval before it is saved.', durationMs: 6200 },
      {
        type: 'tool',
        tool: {
          id: 'tool-1',
          name: 'search_mail',
          label: 'Searched Inbox',
          summary: 'for “unread” · 14 results',
          status: 'completed',
          input: [{ label: 'Folder', value: 'Inbox' }, { label: 'Query', value: 'is:unread' }],
          output: [{ label: 'Results', value: '14 conversations (Sara Ahmadi, Omid Rezaei, Contoso, …)' }],
        },
      },
      {
        type: 'tool',
        tool: {
          id: 'tool-2',
          name: 'read_message',
          label: 'Read 5 messages',
          summary: 'from 3 conversations',
          status: 'completed',
          input: [{ label: 'Conversations', value: 'Q4 budget review; Atlas launch review; Invoice 20418' }],
          output: [{ label: 'Read', value: '5 messages, 2 attachments' }],
        },
      },
      {
        type: 'text',
        text: 'You have 14 unread messages [[m1]]. Three need a reply:\n\n1. **Sara Ahmadi** [[m1]] — Q4 budget review (today, 10:42)\n2. **Omid Rezaei** [[e1]] — Atlas launch review invitation (today, 08:30)\n3. **Sara Nowak at Contoso** [[m2]] — invoice 20418 is overdue\n\nI prepared a reply to Sara [[p1]] about the budget [[d1]]. It confirms both questions and attaches the revised sheet. [[m9]] is an unknown citation; [[m7]] was deleted.',
      },
      { type: 'approval', approvalId: 'approval-1' },
    ],
  },
];

export const agentThread: AgentThread = {
  id: 'thread-1',
  title: 'Unread mail & budget reply',
  updatedAt: ago(2 * 60_000),
  messages: agentMessages,
  refs: {
    m1: { kind: 'mail', conversationId: 'c-budget', itemId: 'm-budget-3', subject: 'Q4 budget review', from: contacts.sara, receivedAt: ago(3 * HOUR) },
    m2: { kind: 'mail', conversationId: 'c-invoice', itemId: 'm-invoice-1', subject: 'Invoice 20418 — payment overdue', from: contacts.saraExt, receivedAt: ago(26 * HOUR) },
    m7: { kind: 'mail', conversationId: 'c-deleted-msg', itemId: 'm-deleted-1', subject: 'Deleted message', from: contacts.ali, receivedAt: ago(4 * DAY) },
    p1: { kind: 'person', name: contacts.sara.name, email: contacts.sara.email, title: contacts.sara.title, company: contacts.sara.company },
    e1: { kind: 'event', eventId: 'ev-atlas', calendarId: 'cal-work', title: 'Atlas launch review', start: iso(now.getTime() + 2 * DAY), end: iso(now.getTime() + 2 * DAY + HOUR), location: 'Room 2' },
    d1: { kind: 'draft', itemId: 'm-draft-1', subject: 'Re: Q4 budget review' },
  },
};

export const agentThreads: AgentThread[] = [
  agentThread,
  {
    id: 'thread-2',
    title: 'Atlas launch checklist',
    updatedAt: ago(DAY),
    messages: [
      {
        id: 't2-am-1',
        role: 'user',
        createdAt: ago(DAY + HOUR),
        text: 'What is left before the Atlas launch?',
        parts: [{ type: 'text', text: 'What is left before the Atlas launch?' }],
      },
      {
        id: 't2-am-2',
        role: 'assistant',
        createdAt: ago(DAY),
        parts: [{ type: 'text', text: 'Two items are open: the dark-mode contrast pass and the final support handoff. Both are on Thursday’s review.' }],
      },
    ],
  },
  {
    id: 'thread-3',
    title: 'Weekly finance digest',
    updatedAt: ago(3 * DAY),
    messages: [
      {
        id: 't3-am-1',
        role: 'user',
        createdAt: ago(3 * DAY + HOUR),
        text: 'Summarize this week’s finance mail.',
        parts: [{ type: 'text', text: 'Summarize this week’s finance mail.' }],
      },
    ],
  },
];

export const agentState: AgentState = {
  threads: agentThreads,
  activeThread: agentThread,
  approval: pendingApproval,
};

export const activity: ActivityEntry[] = [
  {
    id: 'a-1',
    at: ago(4 * 60_000),
    source: 'Chat “Budget follow-up”',
    action: 'Save draft',
    target: 'Re: Q4 budget review',
    decision: 'approved',
    result: 'Draft saved to Drafts',
    input: 'To: sara@bluteam.ir; Subject: Re: Q4 budget review',
  },
  {
    id: 'a-2',
    at: ago(HOUR),
    source: 'Automation “Invoices to Finance”',
    action: 'Categorize',
    target: 'Invoice 20418 — payment overdue',
    decision: 'policy',
    result: 'Applied Finance category',
    input: 'Category: Finance',
  },
  {
    id: 'a-3',
    at: ago(3 * HOUR),
    source: 'Chat “Unread mail”',
    action: 'Archive',
    target: '3 newsletters',
    decision: 'denied',
    result: 'Denied by you',
    input: 'Messages: 3',
  },
  {
    id: 'a-4',
    at: ago(DAY),
    source: 'MCP client “notes”',
    action: 'Move messages',
    target: '2 messages to Projects',
    decision: 'failed',
    result: 'The server rejected the change key',
    input: 'Destination: Projects',
  },
];

export const automations: Automation[] = [
  {
    id: 'auto-1',
    name: 'Invoices to Finance',
    trigger: 'When mail arrives from finance@…',
    actions: ['Categorize', 'Add task'],
    policy: 'Can categorize and add tasks, up to 20 per run, Inbox only',
    lastRunAt: ago(HOUR),
    lastStatus: 'ok',
    enabled: true,
  },
  {
    id: 'auto-2',
    name: 'Weekly digest',
    trigger: 'Every Monday at 08:00',
    actions: ['Read mail', 'Summarize'],
    policy: 'Read-only, last 7 days',
    lastRunAt: ago(2 * DAY),
    lastStatus: 'ok',
    enabled: true,
  },
  {
    id: 'auto-3',
    name: 'Newsletter cleanup',
    trigger: 'When a newsletter arrives',
    actions: ['Categorize', 'Mark as read'],
    policy: 'Can categorize and mark as read, up to 50 per run',
    lastRunAt: ago(4 * DAY),
    lastStatus: 'error',
    enabled: false,
  },
];

export function calendarEvents(): CalendarEvent[] {
  const events: CalendarEvent[] = [];
  const startOfWeek = new Date(now);
  startOfWeek.setUTCDate(now.getUTCDate() - ((now.getUTCDay() + 6) % 7));
  startOfWeek.setUTCHours(0, 0, 0, 0);
  const add = (
    id: string,
    calendarId: string,
    title: string,
    dayOffset: number,
    hourStart: number,
    durationHours: number,
    extra: Partial<CalendarEvent> = {},
  ) => {
    const start = new Date(startOfWeek.getTime() + dayOffset * DAY + hourStart * HOUR);
    const end = new Date(start.getTime() + durationHours * HOUR);
    events.push({ id, calendarId, title, start: start.toISOString(), end: end.toISOString(), ...extra });
  };
  add('e-1', 'cal-work', 'Weekly sync', 1, 10, 0.75, { location: 'Room 2', attendees: [contacts.omid, contacts.roya] });
  add('e-2', 'cal-work', 'Design review', 1, 12, 1, {
    location: 'Figma',
    attendees: [contacts.roya],
    notes: 'سلام دوستان\nAgenda: review the new calendar.',
    content: {
      html: '<p dir="rtl"><span lang="fa">سلام دوستان</span></p><p>Agenda: <b>review</b> the new calendar.</p>',
      text: 'سلام دوستان\nAgenda: review the new calendar.',
      split: 'none',
      quoted: [],
    },
  });
  add('e-3', 'cal-work', 'Atlas launch review', 3, 8.5, 1, { location: 'Room 4 · Blue team', attendees: [contacts.omid, contacts.roya, contacts.sara], response: 'needs-action' });
  add('e-4', 'cal-personal', 'Dentist', 2, 15, 1, { location: 'Valiasr St.' });
  add('e-5', 'cal-work', 'Finance sign-off', 3, 11, 0.5, { location: 'Online', onlineUrl: 'https://teams.example.com/finance' });
  add('e-6', 'cal-work', 'Customer call — Contoso', 4, 9, 0.5, { tentative: true, location: 'Online' });
  add('e-7', 'cal-personal', 'Yoga', 4, 18, 1);
  add('e-8', 'cal-birthdays', 'Roya’s birthday', 5, 0, 24, { allDay: true });
  add('e-9', 'cal-work', 'Planning offsite', 8, 9, 8, { location: 'Tehran office' });
  add('e-10', 'cal-work', 'Sprint retro', 6, 14, 1, { location: 'Room 1' });
  add('e-11', 'cal-work', 'Board update', -1, 16, 1, { location: 'Room 5', declined: true });
  return events;
}

export const people: Contact[] = [
  contacts.sara,
  contacts.ali,
  contacts.roya,
  contacts.omid,
  contacts.mina,
  contacts.saraExt,
  contacts.nasim,
  contacts.arman,
  contacts.maryam,
  contacts.reza,
  { name: 'Sara Ahmadi (Directory)', email: 's.ahmadi@bluteam.onmicrosoft.com', title: 'Product lead', company: 'Bluteam', directory: true },
  { name: 'Ali Rezaei', email: 'ali.rezaei@fabrikam.com', title: 'Account manager', company: 'Fabrikam', external: true, directory: true },
];

export const notifications = [
  { id: 'n-1', title: 'Sara Ahmadi', body: 'Thanks for the update. Two small questions…', at: ago(3 * HOUR), unread: true },
  { id: 'n-2', title: 'Approval needed: Save draft reply to Sara', body: 'Open the approval window to review.', at: ago(3 * 60_000), unread: true },
  { id: 'n-3', title: '3 new messages in Inbox', body: 'Omid Rezaei and others', at: ago(5 * HOUR), unread: false },
];

export { bodyText, faText, richHtml };
