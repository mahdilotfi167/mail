export type CalendarPreference = 'auto' | 'jalali' | 'gregorian';

export type DigitPreference = 'auto' | 'persian' | 'latin';

export interface MailRef {
  id: string;
  sender: string;
  address: string;
  subject: string;
  preview: string;
  receivedAt: number;
  unread?: boolean;
  folder: string;
  attachmentCount?: number;
}

export interface ToolCall {
  id: string;
  name: string;
  label: string;
  summary: string;
  status: 'waiting' | 'running' | 'completed' | 'error';
  input: Array<{ label: string; value: string }>;
  output: Array<{ label: string; value: string }>;
  duration?: string;
  error?: string;
}

export type ApprovalStatus = 'pending' | 'approved' | 'denied';

export interface ApprovalRequest {
  id: string;
  toolName: string;
  title: string;
  description: string;
  risk: 'normal' | 'warning';
  warningLabel?: string;
  status: ApprovalStatus;
  details: Array<{ label: string; value: string; emphasize?: boolean }>;
  bodyPreview?: string;
  note?: string;
  approveDisabled?: boolean;
  denyDisabled?: boolean;
}

export type MessagePart =
  | { type: 'text'; text: string }
  | { type: 'reasoning'; text: string }
  | { type: 'tools'; tools: ToolCall[] }
  | { type: 'approval'; approval: ApprovalRequest };

export interface ChatMessage {
  id: string;
  role: 'user' | 'assistant';
  parts: MessagePart[];
  createdAt: number;
  status: 'complete' | 'streaming';
  citations?: MailRef[];
}

export type ThemeMode = 'light' | 'dark' | 'system';
