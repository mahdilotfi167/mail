import { CODEX_ALARM } from './providers/codex/protocol';
import { handleCodex, pollCodex, restoreCodexAlarm } from './providers/codex/worker';
import { errorKey } from './providers/network';
import { isExchangePage, savedExchangeServer } from './owa/server-config';

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.type !== 'owaagent:bridge-config' || sender.id !== chrome.runtime.id || !sender.tab || sender.frameId !== 0 || !sender.url) return;
  const url = sender.url;
  void savedExchangeServer().then(server => respond(server && isExchangePage(url, server.origin) ? server : null), () => respond(null));
  return true;
});

function initializeStorage() {
  void chrome.storage.local.setAccessLevel({ accessLevel: 'TRUSTED_CONTEXTS' }).catch(() => undefined);
  void restoreCodexAlarm().catch(() => undefined);
}

chrome.runtime.onInstalled.addListener(() => {
  initializeStorage();
  void chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true }).catch((error: unknown) => {
    console.error('Could not configure the AI Mail Agent side panel.', error);
  });
});

chrome.runtime.onStartup.addListener(initializeStorage);

chrome.alarms.onAlarm.addListener(({ name }) => {
  if (name === CODEX_ALARM) void pollCodex().catch(() => undefined);
});

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.type !== 'owaagent:codex' || sender.id !== chrome.runtime.id ||
      ![chrome.runtime.getURL('sidepanel.html'), chrome.runtime.getURL('options.html')].includes(sender.url?.split(/[?#]/)[0] ?? '')) return;
  if (!['start', 'poll', 'cancel', 'disconnect', 'status', 'access', 'reject'].includes(message.command?.action)) return;
  if ((message.command.action === 'reject' || message.command.stale != null) &&
      (typeof message.command.stale?.loginId !== 'string' || typeof message.command.stale?.revision !== 'string')) return;
  void handleCodex(message.command).then(
    value => respond({ ok: true, value }),
    error => respond({ ok: false, error: errorKey(error, 'codexBackend') }),
  );
  return true;
});
