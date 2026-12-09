import { createServer } from 'node:http';
import { randomUUID } from 'node:crypto';

export const SCRIPTED = 'scripted-mailbox';
const hints = 'Scripted provider: use “list folders”, “list inbox”, “summarize the open email”, “search <query>”, or /tool NAME {JSON}. For free-form reasoning, start the mock with a local model.';

function decide(messages) {
  const last = messages.at(-1), prompt = typeof last?.content === 'string' ? last.content.trim() : '';
  if (last?.role === 'tool') {
    const prior = messages.findLast(message => message.role === 'assistant' && message.tool_calls?.length);
    const call = prior?.tool_calls?.find(call => call.id === last.tool_call_id);
    let response;
    try { response = JSON.parse(prompt); } catch { return { text: 'Tool returned an error or was denied. No retry was attempted.' }; }
    if (!response?.ok || typeof response?.data !== 'string') return { text: `Tool did not complete (${response?.error ?? response?.type ?? 'denied or error'}). No retry was attempted.` };
    const content = response.data.split('\n')[1] ?? '';
    if (call?.function?.name === 'get_current_context' && /(?:open email|current message)/i.test(messages.findLast(message => message.role === 'user')?.content ?? '')) {
      try {
        const { itemId } = JSON.parse(content);
        if (itemId) return { tool: 'read_message', input: { id: itemId } };
      } catch { /* use the same no-selection guidance below */ }
      return { text: 'Pick a message in Mock Outlook first, then try again.' };
    }
    // Text is emitted only in the local chat, never logged. Render it as code to avoid turning mail into markdown links.
    let view = content;
    try { view = JSON.stringify(JSON.parse(content), null, 2); } catch { /* show the bounded tool text */ }
    return { text: `Tool completed: ${call?.function?.name ?? 'mailbox tool'}\n\n\`\`\`text\n${view.slice(0, 6_000).replace(/```/g, '``\\`')}\n\`\`\`` };
  }
  if (/^list (?:mailbox )?folders[.!]?$/i.test(prompt)) return { tool: 'list_folders', input: {} };
  if (/^list (?:my )?inbox[.!]?$/i.test(prompt)) return { tool: 'list_messages', input: {} };
  if (/^(summarize|read|translate) (?:the )?open email[.!]?$/i.test(prompt)) return { tool: 'get_current_context', input: {} };
  if (/^search\s+/i.test(prompt)) return { tool: 'search_mail', input: { query: prompt.replace(/^search\s+/i, '') } };
  if (prompt === 'Reply with the single word OK.') return { text: 'OK' };
  const direct = /^\/tool\s+(\w+)(?:\s+([\s\S]+))?$/.exec(prompt);
  if (direct) {
    try { return { tool: direct[1], input: direct[2] ? JSON.parse(direct[2]) : {} }; }
    catch { return { text: 'Invalid JSON. Use /tool NAME {JSON}.' }; }
  }
  return { text: hints };
}

export async function scriptedProvider() {
  const server = createServer(async (req, res) => {
    if (req.method === 'GET' && req.url === '/v1/models') {
      return res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ data: [{ id: SCRIPTED, name: 'Scripted mailbox' }] }));
    }
    if (req.method !== 'POST' || req.url !== '/v1/chat/completions') return res.writeHead(404).end();
    let request, bytes = 0;
    const chunks = [];
    try {
      for await (const chunk of req) {
        if ((bytes += chunk.length) > 2 * 1024 * 1024) return res.writeHead(413).end();
        chunks.push(chunk);
      }
      request = JSON.parse(Buffer.concat(chunks).toString('utf8'));
    } catch { return res.writeHead(400).end(); }
    if (!Array.isArray(request?.messages)) return res.writeHead(400).end();
    const tools = request.tools?.map(tool => tool.function?.name) ?? [];
    let result = tools.includes('connection_test') ? { tool: 'connection_test', input: { word: 'ok' } } : decide(request.messages);
    if (result.tool && !tools.includes(result.tool)) result = { text: 'That tool is not available in this chat.' };
    const id = `chatcmpl-${randomUUID()}`, model = SCRIPTED, created = Math.floor(Date.now() / 1000);
    const call = result.tool && { id: `call_${randomUUID().replace(/-/g, '')}`, type: 'function', function: { name: result.tool, arguments: JSON.stringify(result.input) } };
    const finish_reason = call ? 'tool_calls' : 'stop';
    if (!request.stream) return res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ id, model, created, object: 'chat.completion',
      choices: [{ index: 0, message: { role: 'assistant', content: result.text ?? null, ...(call && { tool_calls: [call] }) }, finish_reason }] }));
    res.writeHead(200, { 'content-type': 'text/event-stream; charset=utf-8', 'cache-control': 'no-store' });
    const write = (delta, reason = null) => res.write(`data: ${JSON.stringify({ id, model, created, object: 'chat.completion.chunk', choices: [{ index: 0, delta, finish_reason: reason }] })}\n\n`);
    write({ role: 'assistant', ...(call ? { tool_calls: [{ index: 0, ...call }] } : { content: result.text }) });
    write({}, finish_reason);
    res.end('data: [DONE]\n\n');
  });
  await new Promise((resolve, reject) => server.once('error', reject).listen(0, '127.0.0.1', resolve));
  return { origin: `http://127.0.0.1:${server.address().port}`, async close() {
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
  } };
}
