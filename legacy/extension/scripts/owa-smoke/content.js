(() => {
  if (location.origin !== globalThis.OWA_SMOKE_ORIGIN) return;
  const marker = 'OWA-S2-SYNTHETIC-READ-8472';

  async function boundedJson(response, limit) {
    if (!response.body || Number(response.headers.get('content-length')) > limit) return null;
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let text = '';
    let size = 0;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) return JSON.parse(text + decoder.decode());
        size += value.byteLength;
        if (size > limit) return null;
        text += decoder.decode(value, { stream: true });
      }
    } finally {
      await reader.cancel().catch(() => {});
    }
  }

  function conversationResult(message, conversationId) {
    const conversation = message?.Conversation;
    if (conversation?.ConversationId?.Id !== conversationId || !Array.isArray(conversation.ConversationNodes)) {
      return 'invalid-response';
    }
    let hasBody = false;
    for (const node of conversation.ConversationNodes) {
      if (!Array.isArray(node?.Items)) continue;
      for (const item of node.Items) {
        if (item?.__type !== 'Message:#Exchange' || item.IsDraft === true) continue;
        const body = item.UniqueBody;
        if (typeof body?.Value !== 'string' || !body.Value) continue;
        let text;
        if (body.BodyType === 'Text') text = body.Value;
        if (body.BodyType === 'HTML' || body.BodyType === 'Html') {
          // Template contents are inert. Never insert mail HTML into the page.
          const template = document.createElement('template');
          template.innerHTML = body.Value;
          template.content.querySelectorAll('script, style, template, noscript').forEach((element) => element.remove());
          text = template.content.textContent;
        }
        if (typeof text !== 'string') continue;
        hasBody = true;
        if (text.includes(marker)) return 'conversation-ok';
      }
    }
    return hasBody ? 'conversation-marker-missing' : 'conversation-body-missing';
  }

  function parseConversationRequest(input) {
    if (typeof input !== 'string' || input.length > 12_000) return null;
    try {
      // Only accept the JSON payload, never a request export or header list.
      const trimmed = input.trim();
      const isRaw = trimmed.startsWith('{');
      const json = isRaw ? trimmed : decodeURIComponent(trimmed);
      const envelope = JSON.parse(json);
      const conversations = envelope?.Body?.Conversations;
      const id = conversations?.[0]?.ConversationId?.Id;
      if (envelope?.__type !== 'GetConversationItemsJsonRequest:#Exchange' ||
          envelope.Header?.__type !== 'JsonRequestHeaders:#Exchange' ||
          envelope.Body?.__type !== 'GetConversationItemsRequest:#Exchange' ||
          !Array.isArray(conversations) || conversations.length !== 1 ||
          conversations[0]?.__type !== 'ConversationRequestType:#Exchange' ||
          conversations[0]?.ConversationId?.__type !== 'ItemId:#Exchange' ||
          conversations[0]?.SyncState ||
          typeof id !== 'string' || !/^[A-Za-z0-9+/_=-]{8,512}$/.test(id)) return null;
      return { encoded: isRaw ? encodeURIComponent(json) : trimmed, conversationId: id };
    } catch { return null; }
  }

  async function check(conversationPayload) {
    const loginPath = /^\/owa\/auth(?:\/|$)/i.test(location.pathname);
    const visiblePassword = Array.from(document.querySelectorAll('input[type="password"]')).some((input) =>
      input.getClientRects().length > 0 && getComputedStyle(input).visibility === 'visible');
    if (loginPath || visiblePassword) {
      return { code: 'login-page' };
    }
    const canary = document.cookie.match(/(?:^|;\s*)x-owa-canary=([^;]+)/i)?.[1];
    if (!canary) return { code: 'canary-missing' };

    const readConversation = conversationPayload !== undefined;
    const observed = readConversation ? parseConversationRequest(conversationPayload) : null;
    if (readConversation && !observed) return { code: 'invalid-conversation-payload' };
    const action = readConversation ? 'GetConversationItems' : 'GetFolder';
    const encoded = observed?.encoded ?? encodeURIComponent(JSON.stringify({
      __type: 'GetFolderJsonRequest:#Exchange',
      Header: {
        __type: 'JsonRequestHeaders:#Exchange',
        RequestServerVersion: 'Exchange2013',
        TimeZoneContext: {
          __type: 'TimeZoneContext:#Exchange',
          TimeZoneDefinition: { __type: 'TimeZoneDefinitionType:#Exchange', Id: 'UTC' },
        },
      },
      Body: {
        // The distinguished selector and IdOnly shape request less than OWA's count lookup.
        __type: 'GetFolderRequest:#Exchange',
        FolderShape: { __type: 'FolderResponseShape:#Exchange', BaseShape: 'IdOnly' },
        FolderIds: [{ __type: 'DistinguishedFolderId:#Exchange', Id: 'inbox' }],
        ShapeName: null,
      },
    }));
    const url = new URL('/owa/service.svc', globalThis.OWA_SMOKE_ORIGIN);
    url.searchParams.set('action', action);
    let response;
    try {
      response = await fetch(url, {
        method: 'POST', credentials: 'same-origin', mode: 'same-origin', redirect: 'manual',
        cache: 'no-store', signal: AbortSignal.timeout(10_000),
        headers: {
          Action: action, 'Content-Type': 'application/json; charset=utf-8',
          'X-OWA-CANARY': canary, 'X-Requested-With': 'XMLHttpRequest',
          'X-OWA-UrlPostData': encoded,
        },
      });
    } catch { return { code: 'network-error' }; }

    const httpStatus = response.status;
    if (response.type === 'opaqueredirect') return { code: 'service-redirect' };
    if (httpStatus === 401 || httpStatus === 440) return { code: 'sign-in', httpStatus };
    if (httpStatus === 449) return { code: 'canary-rejected', httpStatus };
    if (!response.ok) return { code: 'http-error', httpStatus };
    if (!/\bjson\b/i.test(response.headers.get('content-type') ?? '')) return { code: 'invalid-response', httpStatus };
    try {
      const body = await boundedJson(response, readConversation ? 128 * 1024 : 64 * 1024);
      const messages = body?.Body?.ResponseMessages?.Items;
      if (body?.Body?.ResponseClass === 'Error' || (Array.isArray(messages) && messages.some((m) => m?.ResponseClass === 'Error'))) {
        return { code: 'exchange-error', httpStatus };
      }
      const message = Array.isArray(messages) && messages.length === 1 ? messages[0] : null;
      if (message?.ResponseClass !== 'Success' || message.ResponseCode !== 'NoError') {
        return { code: 'invalid-response', httpStatus };
      }
      if (observed) return { code: conversationResult(message, observed.conversationId), httpStatus };
      const id = message?.Folders?.[0]?.FolderId?.Id;
      return {
        code: typeof id === 'string' && id.length > 0 ? 'connected' : 'invalid-response', httpStatus,
      };
    } catch { return { code: 'invalid-response', httpStatus }; }
  }

  chrome.runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== chrome.runtime.id || sender.url !== chrome.runtime.getURL('check.html')) return;
    if (message?.type !== 'owa-s2:check' && message?.type !== 'owa-s2:conversation') return;
    void check(message.type === 'owa-s2:conversation' ? message.conversationPayload ?? null : undefined)
      .then(reply, () => reply({ code: 'network-error' }));
    return true;
  });
})();
