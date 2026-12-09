import { createServer } from 'node:http';
import { createMockHandler } from './routes.mjs';

const MAX_BODY = 200_000;

export async function serveMailbox(mailbox, port = 8787) {
  const handle = createMockHandler(mailbox);
  const server = createServer({ maxHeaderSize: 16 * 1024, requestTimeout: 15_000 }, async (request, res) => {
    try {
      const port = server.address().port;
      // Check Host as well as binding to loopback, to prevent DNS-rebinding access.
      if (![ `127.0.0.1:${port}`, `localhost:${port}` ].includes(request.headers.host) || !request.url?.startsWith('/') || request.url.startsWith('//')) {
        return res.writeHead(403).end();
      }
      const origin = `http://${request.headers.host}`;
      const url = new URL(request.url, origin);
      if (url.origin !== origin) return res.writeHead(403).end();
      const chunks = [];
      let size = 0;
      for await (const chunk of request) {
        if ((size += chunk.length) > MAX_BODY) return res.writeHead(413, { connection: 'close' }).end();
        chunks.push(chunk);
      }
      const result = await handle({ url, method: request.method, incoming: request.headers, body: Buffer.concat(chunks).toString('utf8') });
      res.writeHead(result.status, result.headers).end(result.body);
    } catch { if (!res.headersSent) res.writeHead(500).end(); else res.end(); }
  });
  await new Promise((resolve, reject) => server.once('error', reject).listen(port, '127.0.0.1', resolve));
  return { origin: `http://127.0.0.1:${server.address().port}`, async close() {
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
  } };
}
