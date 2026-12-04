export type ProviderId = 'codex' | 'openrouter' | 'custom';

export type CodexPhase = 'signed-out' | 'pending' | 'connected' | 'error';

export type CalendarPreference = 'auto' | 'jalali' | 'gregorian';

export type DigitPreference = 'auto' | 'persian' | 'latin';

export interface CodexSession {
  phase: CodexPhase;
  userCode?: string;
  verificationUrl?: string;
  expiresAt?: number;
  startedAt?: number;
  email?: string;
  plan?: string;
  error?: string;
}

export interface ProviderProfile {
  model: string;
  apiKey: string;
  baseURL: string;
  saved: boolean;
  savedAt?: number;
  /** Mock-only flag: whether the provider's origin grant was approved. */
  hostAccess: boolean;
  /** Mock-only flag: whether the model catalog has been requested. */
  catalogLoaded: boolean;
  codex: CodexSession;
}

export interface AgentSettings {
  instructions: string;
  timeZone: string;
  autoApproveMoves: boolean;
  maxSteps: number;
  calendar: CalendarPreference;
  digits: DigitPreference;
}

export interface OwaStatus {
  connected: boolean;
  tabOpen: boolean;
  canary: boolean;
  serverVersion: string;
  requestVersion: string;
  lastCheckedAt: number;
}

export interface DemoState {
  selectedProvider: ProviderId;
  profiles: Record<ProviderId, ProviderProfile>;
  agent: AgentSettings;
  owa: OwaStatus;
}

export interface ModelInfo {
  id: string;
  name: string;
  provider: ProviderId;
  description: string;
  contextWindow: number;
  tools: boolean;
}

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
  status: 'running' | 'completed' | 'error';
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
}

export type MessagePart =
  | { type: 'text'; text: string }
  | { type: 'reasoning'; text: string; seconds: number }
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

export interface ChatThread {
  id: string;
  title: string;
  updatedAt: number;
  messages: ChatMessage[];
}

export interface CalendarEvent {
  id: string;
  title: string;
  start: number;
  end: number;
  location?: string;
  attendees?: number;
  tone: 'brand' | 'positive' | 'warning';
}

export type ThemeMode = 'light' | 'dark' | 'system';
