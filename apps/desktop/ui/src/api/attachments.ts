/**
 * Attachment bytes, native open/save, external links and the remote-image
 * proxy. Browser dev and tests get deterministic stand-ins.
 */
import { invoke } from '@tauri-apps/api/core';
import type { Attachment } from './types';
import { isTauri } from './native';

function svgDataUrl(label: string): string {
  const safe = label.replace(/[<>&"]/g, '');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="rgb(219, 234, 254)"/><text x="160" y="96" font-family="sans-serif" font-size="16" text-anchor="middle" fill="rgb(29, 78, 216)">${safe}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** Fetches one attachment's raw bytes. */
export async function getAttachmentBytes(
  accountId: string,
  messageId: string,
  attachment: Attachment,
): Promise<Blob> {
  if (isTauri()) {
    const bytes = await invoke<ArrayBuffer>('get_attachment_bytes', {
      accountId,
      messageId,
      attachmentId: attachment.id,
    });
    return new Blob([bytes], { type: attachment.mime || 'application/octet-stream' });
  }
  if (attachment.kind === 'image' || attachment.mime.startsWith('image/')) {
    return new Blob([decodeURIComponent(svgDataUrl(attachment.name).split(',')[1] ?? '')], { type: 'image/svg+xml' });
  }
  return new Blob([`Mock attachment: ${attachment.name}`], { type: attachment.mime || 'text/plain' });
}

/** Saves one attachment through a native save dialog. */
export async function saveAttachment(
  accountId: string,
  messageId: string,
  attachment: Attachment,
): Promise<string | null> {
  if (!isTauri()) return attachment.name;
  return invoke<string | null>('save_attachment', {
    accountId,
    messageId,
    attachmentId: attachment.id,
    name: attachment.name,
  });
}

/** Saves several attachments into one chosen folder. */
export async function saveAttachments(
  accountId: string,
  messageId: string,
  attachments: Attachment[],
): Promise<string[]> {
  if (!isTauri()) return attachments.map((attachment) => attachment.name);
  return invoke<string[]>('save_attachments', {
    accountId,
    messageId,
    attachments: attachments.map((attachment) => ({ id: attachment.id, name: attachment.name })),
  });
}

/** Writes an attachment to a private temp file and opens it with the OS. */
export async function openAttachment(
  accountId: string,
  messageId: string,
  attachment: Attachment,
  confirmedDangerous = false,
): Promise<void> {
  if (!isTauri()) return;
  await invoke('open_attachment', {
    accountId,
    messageId,
    attachmentId: attachment.id,
    name: attachment.name,
    confirmedDangerous,
  });
}

/** Opens an http(s) link in the system browser after native validation. */
export async function openExternalUrl(url: string): Promise<void> {
  if (isTauri()) {
    await invoke('open_external_url', { url });
    return;
  }
  if (typeof window !== 'undefined') {
    window.open(url, '_blank', 'noopener,noreferrer');
  }
}

export interface RemoteImage {
  url: string;
  /** `data:image/...;base64,...` from the native proxy. */
  dataUrl: string;
}

/** Fetches remote images through the native proxy (no cookies, no referrer). */
export async function loadRemoteImages(
  messageId: string,
  urls: string[],
): Promise<RemoteImage[]> {
  if (!urls.length) return [];
  if (isTauri()) {
    return invoke<RemoteImage[]>('load_remote_images', { messageId, urls });
  }
  return urls.map((url) => ({ url, dataUrl: svgDataUrl('remote image') }));
}

/** Persists "Always show from this sender". */
export async function setTrustedImageSender(email: string, trusted: boolean): Promise<void> {
  if (isTauri()) {
    await invoke('set_trusted_image_sender', { email, trusted });
    return;
  }
  try {
    const key = 'mailagent:trusted-image-senders:v1';
    const current = new Set<string>(JSON.parse(localStorage.getItem(key) ?? '[]'));
    if (trusted) current.add(email.toLowerCase());
    else current.delete(email.toLowerCase());
    localStorage.setItem(key, JSON.stringify([...current]));
  } catch {
    /* ignore */
  }
}

export function isTrustedImageSender(email: string): boolean {
  try {
    const values: string[] = JSON.parse(localStorage.getItem('mailagent:trusted-image-senders:v1') ?? '[]');
    return values.includes(email.toLowerCase());
  } catch {
    return false;
  }
}
