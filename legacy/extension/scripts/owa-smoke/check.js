const button = document.querySelector('#run');
const conversationButton = document.querySelector('#run-conversation');
const conversationField = document.querySelector('#conversation-payload');
const status = document.querySelector('#status');
const messages = {
  connected: 'Connected. The server accepted a read-only Inbox lookup.',
  'conversation-ok': 'Conversation check passed. The returned message contained the synthetic marker.',
  'conversation-marker-missing': 'OWA returned a message body, but the synthetic marker was not found.',
  'conversation-body-missing': 'OWA returned the conversation but no readable UniqueBody for an ordinary message.',
  'invalid-conversation-payload': 'Use only the X-OWA-UrlPostData value from a fresh GetConversationItems request for the synthetic message.',
  'login-page': 'The OWA tab is on the sign-in page. Sign in, wait for the mailbox to load, then retry.',
  'service-redirect': 'The OWA service redirected the request. Check that the OWA tab is signed in, then retry.',
  'sign-in': 'Sign in to OWA, then try again.',
  'canary-missing': 'The OWA page did not expose a canary cookie. Confirm that you are signed in, then try again.',
  'canary-rejected': 'OWA did not accept the session canary.',
  'http-error': 'OWA did not accept the request.',
  'exchange-error': 'OWA returned an Exchange operation error.',
  'invalid-response': 'OWA did not return the expected response shape.',
  'network-error': 'The connection timed out or the request could not be completed.',
  'no-tab': 'Open the OWA tab and sign in, then try again.',
  'bridge-unavailable': 'Reload the OWA tab and try again. On a sign-in page, sign in first.',
};

async function run(message) {
  button.disabled = true;
  conversationButton.disabled = true;
  delete status.dataset.result;
  status.textContent = 'Checking OWA…';
  let reply;
  try {
    const tabs = await chrome.tabs.query({ url: `${globalThis.OWA_SMOKE_ORIGIN}/owa/*` });
    const tab = tabs.find(({ url }) => url && new URL(url).origin === globalThis.OWA_SMOKE_ORIGIN);
    reply = tab?.id === undefined ? { code: 'no-tab' } : await chrome.tabs.sendMessage(tab.id, message);
  } catch {
    reply = { code: 'bridge-unavailable' };
  } finally {
    button.disabled = false;
    conversationButton.disabled = false;
  }
  const code = Object.hasOwn(messages, reply?.code) ? reply.code : 'bridge-unavailable';
  const httpStatus = Number.isInteger(reply?.httpStatus) && reply.httpStatus >= 100 && reply.httpStatus <= 599 ? reply.httpStatus : null;
  status.textContent = messages[code] + (httpStatus === null ? '' : ` (HTTP ${httpStatus})`);
  status.dataset.result = code;
  console.info(`OWA_S2_RESULT ${code}${httpStatus === null ? '' : ` ${httpStatus}`}`);
}

button.addEventListener('click', () => void run({ type: 'owa-s2:check' }));
document.querySelector('#conversation').addEventListener('submit', (event) => {
  event.preventDefault();
  if (conversationButton.disabled) return;
  const conversationPayload = conversationField.value.trim();
  conversationField.value = '';
  void run({ type: 'owa-s2:conversation', conversationPayload });
});
