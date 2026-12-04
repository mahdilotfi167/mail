import type {
  ApprovalRequest,
  CalendarEvent,
  ChatMessage,
  ChatThread,
  MailRef,
  ModelInfo,
  ProviderId,
  ToolCall,
} from './types';

export interface ProviderMeta {
  id: ProviderId;
  name: string;
  description: string;
  detail: string;
  mark: 'codex' | 'openrouter' | 'custom';
  tone: 'special' | 'brand' | 'positive';
}

export const PROVIDERS: Record<ProviderId, ProviderMeta> = {
  codex: {
    id: 'codex',
    name: 'OpenAI Codex subscription',
    description:
      'Authorize your ChatGPT account to use its Codex access. No API key.',
    detail: 'OpenAI authorization',
    mark: 'codex',
    tone: 'special',
  },
  openrouter: {
    id: 'openrouter',
    name: 'OpenRouter',
    description:
      "Choose from OpenRouter's model catalog using your own API key.",
    detail: 'API key · hosted models',
    mark: 'openrouter',
    tone: 'brand',
  },
  custom: {
    id: 'custom',
    name: 'Custom OpenAI-compatible',
    description:
      'Connect a hosted API, local model server, or your own gateway.',
    detail: 'Custom endpoint · optional API key',
    mark: 'custom',
    tone: 'positive',
  },
};

export const PROVIDER_IDS: ProviderId[] = ['codex', 'openrouter', 'custom'];

export const MODELS: Record<ProviderId, ModelInfo[]> = {
  codex: [
    {
      id: 'gpt-5.2-codex',
      name: 'GPT-5.2 Codex',
      provider: 'codex',
      description: 'Frontier agentic model for tool use and long mailboxes.',
      contextWindow: 400_000,
      tools: true,
    },
    {
      id: 'gpt-5.2',
      name: 'GPT-5.2',
      provider: 'codex',
      description: 'General reasoning model with reliable tool calling.',
      contextWindow: 400_000,
      tools: true,
    },
    {
      id: 'gpt-5.1-codex-mini',
      name: 'GPT-5.1 Codex mini',
      provider: 'codex',
      description: 'Faster, lower-cost Codex model for quick triage.',
      contextWindow: 272_000,
      tools: true,
    },
  ],
  openrouter: [
    {
      id: 'openai/gpt-5.2',
      name: 'OpenAI: GPT-5.2',
      provider: 'openrouter',
      description: 'OpenAI flagship through OpenRouter.',
      contextWindow: 400_000,
      tools: true,
    },
    {
      id: 'anthropic/claude-opus-4.6',
      name: 'Anthropic: Claude Opus 4.6',
      provider: 'openrouter',
      description: 'Careful long-context writing and analysis.',
      contextWindow: 200_000,
      tools: true,
    },
    {
      id: 'google/gemini-3-pro',
      name: 'Google: Gemini 3 Pro',
      provider: 'openrouter',
      description: 'Very large context window and fast tool loops.',
      contextWindow: 1_000_000,
      tools: true,
    },
    {
      id: 'deepseek/deepseek-v4',
      name: 'DeepSeek: V4',
      provider: 'openrouter',
      description: 'Strong reasoning at a lower price point.',
      contextWindow: 256_000,
      tools: true,
    },
    {
      id: 'meta-llama/llama-4-70b-instruct',
      name: 'Meta: Llama 4 70B Instruct',
      provider: 'openrouter',
      description: 'Open-weight chat model. Tool calling is not available.',
      contextWindow: 128_000,
      tools: false,
    },
  ],
  custom: [
    {
      id: 'llama3.3:70b',
      name: 'Llama 3.3 70B',
      provider: 'custom',
      description: 'Local model served by Ollama.',
      contextWindow: 128_000,
      tools: true,
    },
    {
      id: 'qwen3:32b',
      name: 'Qwen 3 32B',
      provider: 'custom',
      description: 'Local model with solid multilingual handling.',
      contextWindow: 131_072,
      tools: true,
    },
    {
      id: 'gpt-oss:120b',
      name: 'GPT-OSS 120B',
      provider: 'custom',
      description: 'Open-weight reasoning model with tool support.',
      contextWindow: 131_072,
      tools: true,
    },
    {
      id: 'local-chat',
      name: 'Local chat',
      provider: 'custom',
      description: 'A text-only endpoint without tool calling.',
      contextWindow: 32_768,
      tools: false,
    },
  ],
};

export function findModel(
  provider: ProviderId,
  modelId: string,
): ModelInfo | undefined {
  return MODELS[provider].find((model) => model.id === modelId);
}

export const DEFAULT_MODELS: Record<ProviderId, string> = {
  codex: 'gpt-5.2-codex',
  openrouter: 'openai/gpt-5.2',
  custom: 'llama3.3:70b',
};

export const DEFAULT_INSTRUCTIONS = `Write in my voice: direct, warm, and concise.
Signature: Mehdi
Never send anything without my approval. Prefer drafts over sends.`;

const hour = 60 * 60 * 1000;
const day = 24 * hour;

function ago(duration: number) {
  return Date.now() - duration;
}

export const MAIL: Record<string, MailRef> = {
  sara: {
    id: 'AAMkAGY3NjQ5',
    sender: 'Sara Ahmadi',
    address: 'sara.ahmadi@bluteam.ir',
    subject: 'Re: قرارداد پشتیبانی',
    preview:
      'Could you approve the updated support contract before Thursday? The only open item is the response-time clause.',
    receivedAt: ago(2 * hour),
    unread: true,
    folder: 'Inbox',
    attachmentCount: 1,
  },
  finance: {
    id: 'AAMkAGY3NjUw',
    sender: 'Finance Team',
    address: 'finance@bluteam.ir',
    subject: 'Q4 budget review',
    preview:
      'We need your sign-off on two line items before the board packet goes out.',
    receivedAt: ago(4 * hour),
    unread: true,
    folder: 'Inbox',
  },
  ali: {
    id: 'AAMkAGY3NjUx',
    sender: 'Ali Rezaei',
    address: 'ali.rezaei@bluteam.ir',
    subject: 'Design handoff',
    preview:
      'Does Monday work for the handoff review? I can move the critique to the afternoon.',
    receivedAt: ago(day + 2 * hour),
    unread: true,
    folder: 'Inbox',
  },
  acme: {
    id: 'AAMkAGY3NjUy',
    sender: 'Mina Karimi',
    address: 'billing@acmestudio.example',
    subject: 'Invoice #4831 · Acme Studio',
    preview:
      'Please find the November retainer invoice attached. Payment is due in 30 days.',
    receivedAt: ago(6 * day),
    folder: 'Inbox',
    attachmentCount: 1,
  },
  newsletter: {
    id: 'AAMkAGY3NjUz',
    sender: 'Product Weekly',
    address: 'news@productweekly.example',
    subject: 'This week in product',
    preview: 'The five launches our readers could not stop talking about.',
    receivedAt: ago(6 * hour),
    folder: 'Inbox',
  },
  receipt: {
    id: 'AAMkAGY3NjU0',
    sender: 'Figma',
    address: 'receipts@figma.example',
    subject: 'Your receipt for November',
    preview: 'Payment received. Your invoice is attached for your records.',
    receivedAt: ago(8 * hour),
    folder: 'Inbox',
  },
};

export const CALENDAR_EVENTS: CalendarEvent[] = [
  {
    id: 'event-1',
    title: 'Design handoff review',
    start: new Date().setHours(9, 30, 0, 0),
    end: new Date().setHours(10, 15, 0, 0),
    location: 'Meet · Design',
    attendees: 5,
    tone: 'brand',
  },
  {
    id: 'event-2',
    title: 'Q4 budget sign-off',
    start: new Date().setHours(11, 0, 0, 0),
    end: new Date().setHours(11, 45, 0, 0),
    location: 'Finance room',
    attendees: 3,
    tone: 'warning',
  },
  {
    id: 'event-3',
    title: '1:1 with Sara',
    start: new Date().setHours(15, 30, 0, 0),
    end: new Date().setHours(16, 0, 0, 0),
    location: 'Meet · Sara',
    attendees: 2,
    tone: 'positive',
  },
];

export const SUGGESTIONS = [
  { id: 'unread', label: 'Summarize unread', icon: 'inbox' },
  { id: 'reply', label: 'What needs my reply?', icon: 'reply' },
  { id: 'draft', label: 'Draft a reply to the open email', icon: 'pen' },
  { id: 'calendar', label: "What's on my calendar today?", icon: 'calendar' },
] as const;

export const SECONDARY_SUGGESTIONS = [
  'Summarize in Persian',
  'Translate this email',
];

function tool(
  id: string,
  name: string,
  label: string,
  summary: string,
  input: Array<{ label: string; value: string }>,
  output: Array<{ label: string; value: string }>,
): ToolCall {
  return {
    id,
    name,
    label,
    summary,
    status: 'completed',
    input,
    output,
    duration: '1.2s',
  };
}

export function createInitialThreads(): ChatThread[] {
  const now = Date.now();

  const morningMessages: ChatMessage[] = [
    {
      id: 'msg-morning-1',
      role: 'user',
      status: 'complete',
      createdAt: now - 24 * 60 * 1000,
      parts: [{ type: 'text', text: 'What needs my reply this morning?' }],
    },
    {
      id: 'msg-morning-2',
      role: 'assistant',
      status: 'complete',
      createdAt: now - 23 * 60 * 1000,
      parts: [
        {
          type: 'reasoning',
          seconds: 4,
          text: 'Scanning unread mail from the last 24 hours and looking for conversations that end with a direct question. Newsletters and receipts are ignored.',
        },
        {
          type: 'tools',
          tools: [
            tool(
              'tool-search-morning',
              'search_mail',
              'Searched Inbox for “is:unread newer:1d”',
              '12 results',
              [
                { label: 'Folder', value: 'Inbox' },
                { label: 'Query', value: 'is:unread newer:1d' },
                { label: 'Limit', value: '25 messages' },
              ],
              [
                { label: 'Returned', value: '12 conversations' },
                { label: 'Likely action', value: '3 need a reply' },
              ],
            ),
            tool(
              'tool-read-morning',
              'read_conversation',
              'Read 3 conversations',
              '3 messages',
              [
                { label: 'Conversation', value: 'Sara Ahmadi · قرارداد پشتیبانی' },
                { label: 'Conversation', value: 'Finance Team · Q4 budget review' },
                { label: 'Conversation', value: 'Ali Rezaei · Design handoff' },
              ],
              [
                { label: 'Bodies sent to model', value: 'Trimmed to 3 × 1,800 characters' },
                { label: 'Quoted replies', value: 'Removed' },
              ],
            ),
          ],
        },
        {
          type: 'text',
          text: `You have **3 conversations that likely need a reply**. The rest are newsletters or receipts.

1. **Sara Ahmadi** — *Re: قرارداد پشتیبانی* — asks you to approve the updated support contract before **Thursday**.
2. **Finance Team** — *Q4 budget review* — needs your sign-off on two line items before the board packet goes out.
3. **Ali Rezaei** — *Design handoff* — asks whether **Monday** works for the review.

I can draft short replies in your voice. Want me to prepare the first two?`,
        },
      ],
      citations: [MAIL.sara!, MAIL.finance!, MAIL.ali!],
    },
    {
      id: 'msg-morning-3',
      role: 'user',
      status: 'complete',
      createdAt: now - 20 * 60 * 1000,
      parts: [
        { type: 'text', text: 'Yes — draft replies to Sara and Finance.' },
      ],
    },
    {
      id: 'msg-morning-4',
      role: 'assistant',
      status: 'complete',
      createdAt: now - 19 * 60 * 1000,
      parts: [
        {
          type: 'text',
          text: 'I prepared two short replies in your voice. Approve once and I will add them to **Drafts** — nothing is sent automatically.',
        },
        {
          type: 'approval',
          approval: {
            id: 'approval-morning-drafts',
            toolName: 'create_draft',
            title: 'Create 2 reply drafts',
            description:
              'Add two replies to your Drafts folder. Sending is a separate step.',
            risk: 'normal',
            status: 'pending',
            details: [
              {
                label: 'To',
                value: 'Sara Ahmadi · sara.ahmadi@bluteam.ir',
                emphasize: true,
              },
              { label: 'Subject', value: 'Re: قرارداد پشتیبانی' },
              {
                label: 'To',
                value: 'Finance Team · finance@bluteam.ir',
                emphasize: true,
              },
              { label: 'Subject', value: 'Re: Q4 budget review' },
            ],
            note: 'Both recipients are inside bluteam.ir. No attachments.',
            bodyPreview:
              'Hi Sara — thanks for following up. I’ll review the contract tomorrow and send my final notes before end of day.\n\nHi team — I’ve reviewed the Q4 line items and have two small comments before sign-off.',
          },
        },
      ],
    },
  ];

  const invoiceMessages: ChatMessage[] = [
    {
      id: 'msg-invoice-1',
      role: 'user',
      status: 'complete',
      createdAt: now - 3 * hour,
      parts: [
        { type: 'text', text: 'Find the invoice from Acme last month.' },
      ],
    },
    {
      id: 'msg-invoice-2',
      role: 'assistant',
      status: 'complete',
      createdAt: now - 2.9 * hour,
      parts: [
        {
          type: 'reasoning',
          seconds: 3,
          text: 'Searching all mail for Acme invoices, then reading the most recent attachment metadata.',
        },
        {
          type: 'tools',
          tools: [
            tool(
              'tool-search-invoice',
              'search_mail',
              'Searched Mail for “Acme invoice”',
              '4 results',
              [
                { label: 'Query', value: 'Acme invoice' },
                { label: 'After', value: '2026-11-01' },
              ],
              [
                { label: 'Best match', value: 'Invoice #4831 · Acme Studio' },
                { label: 'Attachment', value: 'Acme-November.pdf · 184 KB' },
              ],
            ),
          ],
        },
        {
          type: 'text',
          text: `I found **Invoice #4831** from Acme Studio, sent on 12 Nov. The total is **€2,480.00** for the November design retainer.

The attached PDF is 184 KB. I can forward it to Finance or add a note to the draft.`,
        },
      ],
      citations: [MAIL.acme!],
    },
  ];

  const calendarMessages: ChatMessage[] = [
    {
      id: 'msg-calendar-1',
      role: 'user',
      status: 'complete',
      createdAt: now - day,
      parts: [{ type: 'text', text: "What's on my calendar today?" }],
    },
    {
      id: 'msg-calendar-2',
      role: 'assistant',
      status: 'complete',
      createdAt: now - day + 30 * 1000,
      parts: [
        {
          type: 'tools',
          tools: [
            tool(
              'tool-calendar',
              'list_calendar',
              'Checked calendar for today',
              '3 events',
              [
                { label: 'Start', value: 'Today 00:00' },
                { label: 'End', value: 'Today 23:59' },
                { label: 'Time zone', value: 'Asia/Tehran' },
              ],
              [
                { label: '09:30', value: 'Design handoff review' },
                { label: '11:00', value: 'Q4 budget sign-off' },
                { label: '15:30', value: '1:1 with Sara' },
              ],
            ),
          ],
        },
        {
          type: 'text',
          text: `You have **3 events** today:

- **09:30–10:15** · Design handoff review · Meet · Design
- **11:00–11:45** · Q4 budget sign-off · Finance room
- **15:30–16:00** · 1:1 with Sara · Meet · Sara

The 11:00 sign-off is the one that needs preparation — Finance asked for your approval on two line items.`,
        },
      ],
    },
  ];

  const persianMessages: ChatMessage[] = [
    {
      id: 'msg-fa-1',
      role: 'user',
      status: 'complete',
      createdAt: now - 2 * day,
      parts: [
        {
          type: 'text',
          text: 'یک پاسخ کوتاه به سارا بنویس که فردا قرارداد را بررسی می‌کنم.',
        },
      ],
    },
    {
      id: 'msg-fa-2',
      role: 'assistant',
      status: 'complete',
      createdAt: now - 2 * day + 45 * 1000,
      parts: [
        {
          type: 'text',
          text: `این پاسخ کوتاه را آماده کردم:

> سلام سارا، ممنون از پیگیری. فردا قرارداد را بررسی می‌کنم و پیش از پایان روز نظر نهایی‌ام را می‌فرستم.

اگر بخواهی، آن را در **پیش‌نویس‌ها** ذخیره می‌کنم.`,
        },
      ],
      citations: [MAIL.sara!],
    },
  ];

  return [
    {
      id: 'thread-morning',
      title: 'Morning triage',
      updatedAt: now - 19 * 60 * 1000,
      messages: morningMessages,
    },
    {
      id: 'thread-invoice',
      title: 'Invoice from Acme',
      updatedAt: now - 2.8 * hour,
      messages: invoiceMessages,
    },
    {
      id: 'thread-calendar',
      title: 'Calendar check',
      updatedAt: now - day,
      messages: calendarMessages,
    },
    {
      id: 'thread-persian',
      title: 'پاسخ به سارا',
      updatedAt: now - 2 * day,
      messages: persianMessages,
    },
  ];
}

export interface ReplyPlan {
  reasoning: string;
  tools: ToolCall[];
  text: string;
  citations?: MailRef[];
  approval?: ApprovalRequest;
}

const APPROVAL_DRAFT: ApprovalRequest = {
  id: 'approval-draft-reply',
  toolName: 'create_draft',
  title: 'Create a reply draft',
  description:
    'Save one reply in your Drafts folder. Sending is a separate step.',
  risk: 'normal',
  status: 'pending',
  details: [
    { label: 'To', value: 'Sara Ahmadi · sara.ahmadi@bluteam.ir', emphasize: true },
    { label: 'Subject', value: 'Re: قرارداد پشتیبانی' },
  ],
  note: 'Recipient is inside bluteam.ir. No attachments.',
  bodyPreview:
    'Hi Sara — thanks for following up. I’ll review the contract tomorrow and send my final notes before end of day.',
};

const APPROVAL_ARCHIVE: ApprovalRequest = {
  id: 'approval-archive',
  toolName: 'move_messages',
  title: 'Archive 12 newsletters',
  description: 'Move twelve newsletters from Inbox to Archive.',
  risk: 'warning',
  warningLabel: 'Bulk action',
  status: 'pending',
  details: [
    { label: 'Messages', value: '12 conversations' },
    { label: 'From', value: 'Inbox' },
    { label: 'To', value: 'Archive' },
  ],
  note:
    'This is above the 10-item approval threshold. No mail will be deleted.',
};

const APPROVAL_SEND: ApprovalRequest = {
  id: 'approval-send-reply',
  toolName: 'send_message',
  title: 'Send reply to Sara Ahmadi',
  description: 'Send one draft now. This cannot be undone.',
  risk: 'warning',
  warningLabel: 'Cannot be undone',
  status: 'pending',
  details: [
    {
      label: 'To',
      value: 'Sara Ahmadi · sara.ahmadi@bluteam.ir',
      emphasize: true,
    },
    { label: 'Subject', value: 'Re: قرارداد پشتیبانی' },
    { label: 'Draft', value: '1 message · reviewed' },
    { label: 'Attachments', value: 'None' },
  ],
  note:
    'Recipient is inside bluteam.ir. The reply will leave your Drafts folder immediately.',
  bodyPreview:
    'Hi Sara — thanks for following up. I’ll review the contract tomorrow and send my final notes before end of day.',
};

function makeSendApproval(): ApprovalRequest {
  return { ...APPROVAL_SEND, id: `approval-send-${Date.now()}` };
}

export function createReplyPlan(
  prompt: string,
  language: 'en' | 'fa',
): ReplyPlan {
  const normalized = prompt.toLowerCase();
  const asksPersian = /\bpersian\b|فارسی/i.test(prompt);
  const asksEnglish = /\benglish\b|انگلیسی/i.test(prompt);
  const persian = asksPersian
    ? true
    : asksEnglish
      ? false
      : /[\u0600-\u06FF]/.test(prompt) ||
        (language === 'fa' && !/[A-Za-z]/.test(prompt));
  const isCalendar =
    normalized.includes('calendar') ||
    normalized.includes('تقویم') ||
    normalized.includes('برنامه');
  const isUnread =
    normalized.includes('unread') ||
    normalized.includes('summar') ||
    normalized.includes('خلاصه') ||
    normalized.includes('خوانده');
  const isTriage =
    normalized.includes('needs my reply') ||
    normalized.includes('needs a reply') ||
    normalized.includes('need my reply') ||
    normalized.includes('باید پاسخ') ||
    normalized.includes('نیاز به پاسخ');
  const isReply = !isTriage && (
    normalized.includes('draft') ||
    normalized.includes('reply') ||
    normalized.includes('پاسخ') ||
    normalized.includes('پیش‌نویس')
  );
  const isTranslate =
    normalized.includes('translate') || normalized.includes('ترجمه');
  const isArchive =
    normalized.includes('archive') ||
    normalized.includes('clean up') ||
    normalized.includes('newsletter') ||
    normalized.includes('بایگانی') ||
    normalized.includes('مرتب');
  const isSend =
    /\bsend\b/.test(normalized) ||
    normalized.includes('بفرست') ||
    normalized.includes('ارسال کن') ||
    normalized.includes('بفرستم');

  if (isCalendar) {
    return {
      reasoning: persian
        ? 'برنامهٔ امروز را از تقویم می‌خوانم و فقط رویدادهایی را نگه می‌دارم که به ایمیل مربوط‌اند.'
        : 'Reading today’s calendar and keeping only the events that connect to mail or need preparation.',
      tools: [
        {
          id: `tool-calendar-${Date.now()}`,
          name: 'list_calendar',
          label: persian
            ? 'تقویم امروز بررسی شد'
            : 'Checked calendar for today',
          summary: persian ? '۳ رویداد' : '3 events',
          status: 'completed',
          duration: '0.8s',
          input: [
            { label: 'Start', value: 'Today 00:00' },
            { label: 'End', value: 'Today 23:59' },
          ],
          output: [
            { label: '09:30', value: 'Design handoff review' },
            { label: '11:00', value: 'Q4 budget sign-off' },
            { label: '15:30', value: '1:1 with Sara' },
          ],
        },
      ],
      text: persian
        ? `امروز **۳ رویداد** دارید:

- **۰۹:۳۰–۱۰:۱۵** · مرور تحویل طراحی · Meet · Design
- **۱۱:۰۰–۱۱:۴۵** · تأیید بودجهٔ سه‌ماههٔ چهارم · اتاق مالی
- **۱۵:۳۰–۱۶:۰۰** · جلسهٔ یک‌به‌یک با سارا · Meet · Sara

جلسهٔ ۱۱:۰۰ به آماده‌سازی نیاز دارد؛ تیم مالی برای دو ردیف بودجه تأیید شما را خواسته است.`
        : `You have **3 events** today:

- **09:30–10:15** · Design handoff review · Meet · Design
- **11:00–11:45** · Q4 budget sign-off · Finance room
- **15:30–16:00** · 1:1 with Sara · Meet · Sara

The 11:00 sign-off is the one that needs preparation — Finance asked for your approval on two line items.`,
    };
  }

  if (isSend) {
    return {
      reasoning: persian
        ? 'پیش‌نویس را بررسی می‌کنم، گیرندگان را تطبیق می‌دهم و ارسال را فقط با تأیید صریح شما پیشنهاد می‌دهم. ارسال نهایی است.'
        : 'Reviewing the draft and matching the recipients. A send is proposed only with explicit approval because it is final.',
      tools: [
        {
          id: `tool-check-draft-${Date.now()}`,
          name: 'read_message',
          label: persian ? 'پیش‌نویس بررسی شد' : 'Checked the draft',
          summary: persian ? '۱ پیام' : '1 message',
          status: 'completed',
          duration: '0.7s',
          input: [{ label: 'Folder', value: 'Drafts' }],
          output: [
            { label: 'To', value: 'Sara Ahmadi · sara.ahmadi@bluteam.ir' },
            { label: 'Subject', value: 'Re: قرارداد پشتیبانی' },
            { label: 'Attachments', value: 'None' },
          ],
        },
      ],
      citations: [MAIL.sara!],
      text: persian
        ? `پاسخ سارا آماده است. اگر تأیید کنید دقیقاً همان‌طور که پیش‌نویس شده ارسال می‌شود.

این کار برگشت‌پذیر نیست؛ پیش از تأیید گیرندگان را بررسی کنید.`
        : `The reply to Sara is ready. If you approve, it will be sent exactly as drafted.

This cannot be undone, so review the recipient before approving.`,
      approval: makeSendApproval(),
    };
  }

  if (isArchive) {
    return {
      reasoning: persian
        ? 'خبرنامه‌ها و رسیدهای خوانده‌نشده را پیدا می‌کنم و فقط جابه‌جایی به بایگانی را پیشنهاد می‌دهم. حذف دائمی وجود ندارد.'
        : 'Finding unread newsletters and receipts, then proposing only a move to Archive. No permanent deletion is involved.',
      tools: [makeArchiveTool()],
      citations: [MAIL.newsletter!, MAIL.receipt!],
      text: persian
        ? `دوازده خبرنامهٔ خوانده‌نشده پیدا کردم. می‌توانم آن‌ها را از **صندوق ورودی** به **بایگانی** منتقل کنم.

چیزی حذف نمی‌شود. چون تعداد از آستانهٔ ۱۰ مورد بیشتر است، برای اعمال جابه‌جایی یک‌بار تأیید کنید.`
        : `I found **12 unread newsletters**. I can move them from **Inbox** to **Archive**.

Nothing is deleted. Because this is above the 10-item threshold, approve once to apply the move.`,
      approval: makeArchiveApproval(),
    };
  }

  if (isReply) {
    return {
      reasoning: persian
        ? 'ایمیل باز را می‌خوانم، لحن رشته را تشخیص می‌دهم و پیش‌نویس را کوتاه نگه می‌دارم. ارسال بدون تأیید انجام نمی‌شود.'
        : 'Reading the open email, matching the thread’s tone, and keeping the draft short. Nothing is sent without approval.',
      tools: [
        {
          id: `tool-read-reply-${Date.now()}`,
          name: 'read_message',
          label: persian ? 'ایمیل باز خوانده شد' : 'Read the open email',
          summary: persian ? '۱ پیام' : '1 message',
          status: 'completed',
          duration: '0.9s',
          input: [
            { label: 'Folder', value: 'Inbox' },
            { label: 'Subject', value: 'Re: قرارداد پشتیبانی' },
          ],
          output: [
            { label: 'From', value: 'Sara Ahmadi' },
            { label: 'Body', value: '2,140 characters · trimmed to 1,800' },
            { label: 'Attachment', value: 'support-contract-v4.pdf · 96 KB' },
          ],
        },
      ],
      text: persian
        ? `پیش‌نویس کوتاهی در لحن شما آماده کردم:

> سلام سارا، ممنون از پیگیری. فردا قرارداد را بررسی می‌کنم و پیش از پایان روز نظر نهایی‌ام را می‌فرستم.

برای افزودن آن به **پیش‌نویس‌ها** تأیید کنید. ارسال به تأیید جداگانه نیاز دارد.`
        : `I prepared a short reply in your voice:

> Hi Sara — thanks for following up. I’ll review the contract tomorrow and send my final notes before end of day.

Approve once to add it to **Drafts**. Sending is a separate step.`,
      citations: [MAIL.sara!],
      approval: APPROVAL_DRAFT,
    };
  }

  if (isTranslate) {
    return {
      reasoning: persian
        ? 'ایمیل باز را می‌خوانم و متن را بدون تغییر نام‌ها، تاریخ‌ها و شماره‌ها به انگلیسی برمی‌گردانم.'
        : 'Reading the open email and translating the body without altering names, dates, or reference numbers.',
      tools: [
        {
          id: `tool-read-translate-${Date.now()}`,
          name: 'read_message',
          label: persian ? 'ایمیل باز خوانده شد' : 'Read the open email',
          summary: persian ? '۱ پیام' : '1 message',
          status: 'completed',
          duration: '0.8s',
          input: [
            { label: 'Folder', value: 'Inbox' },
            { label: 'Subject', value: 'Re: قرارداد پشتیبانی' },
          ],
          output: [
            { label: 'From', value: 'Sara Ahmadi' },
            { label: 'Body', value: '2,140 characters · trimmed to 1,800' },
          ],
        },
      ],
      citations: [MAIL.sara!],
      text: persian
        ? `ترجمهٔ انگلیسی ایمیل باز:

> Hi Sara — thank you for following up. I will review the contract tomorrow and send my final thoughts before the end of the day.

نام‌ها، تاریخ‌ها و شمارهٔ قرارداد بدون تغییر باقی مانده‌اند.`
        : `Here is the English translation of the open email:

> Hi Sara — thank you for following up. I will review the contract tomorrow and send my final thoughts before the end of the day.

Names, dates, and contract references were left unchanged.`,
    };
  }

  if (isUnread || isTriage) {
    return {
      reasoning: persian
        ? 'ایمیل‌های خوانده‌نشده را می‌خوانم، خبرنامه‌ها و رسیدها را کنار می‌گذارم و مواردی را که به پاسخ نیاز دارند جدا می‌کنم.'
        : 'Reading unread mail, setting newsletters and receipts aside, and separating the conversations that need a reply.',
      tools: [
        {
          id: `tool-unread-${Date.now()}`,
          name: 'search_mail',
          label: persian
            ? 'جست‌وجوی صندوق ورودی برای «is:unread»'
            : 'Searched Inbox for “is:unread”',
          summary: persian ? '۱۲ نتیجه' : '12 results',
          status: 'completed',
          duration: '1.1s',
          input: [
            { label: 'Folder', value: 'Inbox' },
            { label: 'Query', value: 'is:unread' },
          ],
          output: [
            { label: 'Returned', value: '12 conversations' },
            { label: 'Newsletters', value: '7 · skipped' },
            { label: 'Receipts', value: '2 · skipped' },
          ],
        },
        {
          id: `tool-read-unread-${Date.now()}`,
          name: 'read_conversation',
          label: persian ? '۳ گفتگو خوانده شد' : 'Read 3 conversations',
          summary: persian ? '۳ پیام' : '3 messages',
          status: 'completed',
          duration: '1.6s',
          input: [
            { label: 'Conversation', value: 'Sara Ahmadi · قرارداد پشتیبانی' },
            { label: 'Conversation', value: 'Finance Team · Q4 budget review' },
            { label: 'Conversation', value: 'Ali Rezaei · Design handoff' },
          ],
          output: [
            { label: 'Bodies sent to model', value: 'Trimmed to 3 × 1,800 characters' },
            { label: 'Quoted replies', value: 'Removed' },
          ],
        },
      ],
      citations: [MAIL.sara!, MAIL.finance!, MAIL.ali!],
      text: persian
        ? `از **۱۲ ایمیل خوانده‌نشده**، سه مورد به پاسخ نیاز دارند و بقیه خبرنامه یا رسید هستند.

- **سارا احمدی** — *قرارداد پشتیبانی* — تا **پنجشنبه** منتظر تأیید قرارداد است.
- **تیم مالی** — *بررسی بودجهٔ سه‌ماههٔ چهارم* — پیش از ارسال بستهٔ هیئت‌مدیره به تأیید دو ردیف نیاز دارد.
- **علی رضایی** — *تحویل طراحی* — می‌پرسد آیا **دوشنبه** برای مرور مناسب است.

می‌خواهید برای دو مورد اول پیش‌نویس پاسخ آماده کنم؟`
        : `Of **12 unread emails**, three likely need a reply. The rest are newsletters or receipts.

- **Sara Ahmadi** — *Re: قرارداد پشتیبانی* — needs the updated support contract approved by **Thursday**.
- **Finance Team** — *Q4 budget review* — needs your sign-off on two line items before the board packet goes out.
- **Ali Rezaei** — *Design handoff* — asks whether **Monday** works for the review.

Want me to draft replies for the first two?`,
    };
  }

  if (persian) {
    return {
      reasoning:
        'درخواست را با صندوق پستی تطبیق می‌دهم و فقط فیلدهای لازم را برای مدل می‌فرستم.',
      tools: [
        {
          id: `tool-search-generic-${Date.now()}`,
          name: 'search_mail',
          label: 'جست‌وجو در صندوق ورودی',
          summary: '۵ نتیجه',
          status: 'completed',
          duration: '0.9s',
          input: [{ label: 'پرس‌وجو', value: prompt.slice(0, 80) }],
          output: [{ label: 'نتیجه', value: '۵ گفتگوی مرتبط' }],
        },
      ],
      citations: [MAIL.sara!, MAIL.finance!],
      text: `می‌توانم در این مورد کمک کنم. بر اساس ایمیل‌های مرتبط، **سارا** منتظر تأیید قرارداد است و **تیم مالی** به تأیید دو ردیف بودجه نیاز دارد.

اگر بخواهید، می‌توانم:
- برای هر کدام پیش‌نویس پاسخ بسازم،
- خلاصهٔ کوتاه‌تری بدهم،
- یا پیام‌های مرتبط را در OWA نشان دهم.

هیچ اقدامی بدون تأیید شما انجام نمی‌شود.`,
    };
  }

  return {
    reasoning:
      'Matching the request against recent mail and calendar data. Only the fields needed for an answer are sent to the model.',
    tools: [
      {
        id: `tool-search-generic-${Date.now()}`,
        name: 'search_mail',
        label: 'Searched Inbox for “' + prompt.slice(0, 48) + '”',
        summary: '5 results',
        status: 'completed',
        duration: '0.9s',
        input: [
          { label: 'Folder', value: 'Inbox' },
          { label: 'Query', value: prompt.slice(0, 80) },
        ],
        output: [
          { label: 'Returned', value: '5 conversations' },
          { label: 'Top match', value: 'Sara Ahmadi · قرارداد پشتیبانی' },
        ],
      },
    ],
    citations: [MAIL.sara!, MAIL.finance!],
    text: `I looked through the related mail. **Sara Ahmadi** is waiting on the support contract, and **Finance** still needs your sign-off on two budget line items.

I can:
- draft short replies for both,
- give you a tighter summary,
- or open the matching messages in OWA.

Nothing changes without your approval.`,
  };
}

export function createApprovalOutcome(
  approval: ApprovalRequest,
  approved: boolean,
  language: 'en' | 'fa',
): { text: string; tool: ToolCall } {
  const persian = language === 'fa';
  const drafts = approval.toolName === 'create_draft';
  const send = approval.toolName === 'send_message';

  if (approved) {
    return {
      text: drafts
        ? persian
          ? 'پیش‌نویس‌ها ساخته شدند و در **پیش‌نویس‌ها** قرار گرفتند. چیزی ارسال نشد؛ بازبینی و ارسال در OWA انجام می‌شود.'
          : 'Done — the drafts are in your **Drafts** folder. Nothing was sent; you can review and send them from OWA.'
        : send
          ? persian
            ? 'پاسخ ارسال شد. یک نسخه در **ارسال‌شده‌ها** قرار گرفت.'
            : 'Sent — the reply to Sara is on its way. A copy is in your **Sent** folder.'
          : persian
            ? 'پیام‌ها به **بایگانی** منتقل شدند. چیزی حذف نشد.'
            : 'Done — the messages were moved to **Archive**. Nothing was deleted.',
      tool: {
        id: `tool-outcome-${approval.id}`,
        name: approval.toolName,
        label: drafts
          ? persian
            ? '۲ پیش‌نویس ساخته شد'
            : 'Created 2 drafts'
          : send
            ? persian
              ? 'پاسخ ارسال شد'
              : 'Sent the reply'
            : persian
              ? '۱۲ پیام بایگانی شد'
              : 'Archived 12 messages',
        summary: drafts
          ? persian
            ? 'در پیش‌نویس‌ها'
            : 'In Drafts'
          : send
            ? persian
              ? 'در ارسال‌شده‌ها'
              : 'In Sent'
            : persian
              ? 'در بایگانی'
              : 'In Archive',
        status: 'completed',
        duration: '0.7s',
        input: approval.details.map((detail) => ({
          label: detail.label,
          value: detail.value,
        })),
        output: [
          {
            label: drafts ? 'Folder' : 'Destination',
            value: drafts ? 'Drafts' : send ? 'Sent' : 'Archive',
          },
          { label: 'Change key', value: 'CQAAABYAA…7f2c' },
        ],
      },
    };
  }

  return {
    text: drafts
      ? persian
        ? 'باشه — پیش‌نویسی ساخته نشد. اگر متن یا گیرنده را تغییر دهیم، می‌توانیم دوباره تلاش کنیم.'
        : 'No problem — no drafts were created. If you want a different tone or recipient, I can prepare another version.'
      : send
        ? persian
          ? 'ارسال نشد. پیش‌نویس دست‌نخورده در **پیش‌نویس‌ها** باقی می‌ماند.'
          : 'Not sent — the draft stays untouched in **Drafts**.'
        : persian
          ? 'باشه — پیامی جابه‌جا نشد. صندوق ورودی همان‌طور که بود باقی می‌ماند.'
          : 'No problem — nothing was moved. Your inbox stays as it was.',
    tool: {
      id: `tool-outcome-${approval.id}`,
      name: approval.toolName,
      label: drafts
        ? persian
          ? 'ساخت پیش‌نویس رد شد'
          : 'Draft creation denied'
        : send
          ? persian
            ? 'ارسال رد شد'
            : 'Send denied'
          : persian
            ? 'بایگانی رد شد'
            : 'Archive denied',
      summary: persian ? 'بدون تغییر' : 'No changes made',
      status: 'error',
      duration: '—',
      input: approval.details.map((detail) => ({
        label: detail.label,
        value: detail.value,
      })),
      output: [{ label: 'Result', value: 'execution-denied' }],
      error: persian
        ? 'توسط کاربر رد شد. دوباره تلاش نکنید.'
        : 'Denied by the user. Do not retry.',
    },
  };
}

export function makeArchiveTool(): ToolCall {
  return {
    id: `tool-archive-${Date.now()}`,
    name: 'search_mail',
    label: 'Found 12 unread newsletters',
    summary: '12 results',
    status: 'completed',
    duration: '0.6s',
    input: [{ label: 'Folder', value: 'Inbox' }],
    output: [
      { label: 'Product Weekly', value: 'This week in product' },
      { label: 'Figma', value: 'Your receipt for November' },
      { label: 'The Browser', value: 'Issue 218' },
      { label: '9 more', value: 'Newsletters and receipts' },
    ],
  };
}

export function makeArchiveApproval(): ApprovalRequest {
  return { ...APPROVAL_ARCHIVE, id: `approval-archive-${Date.now()}` };
}

export function contextUsageFor(thread: ChatThread | null): number {
  if (!thread) return 0;
  return thread.messages.reduce((count, message) => {
    for (const part of message.parts) {
      if (part.type === 'text') count += Math.ceil(part.text.length / 4);
      if (part.type === 'reasoning') count += Math.ceil(part.text.length / 4);
      if (part.type === 'tools') {
        count += part.tools.length * 220;
      }
      if (part.type === 'approval') count += 180;
    }
    return count;
  }, 1_240);
}
