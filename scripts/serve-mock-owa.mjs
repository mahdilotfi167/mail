import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { importDump } from './owa-mock/import.mjs';
import { createMailbox } from './owa-mock/mailbox.mjs';
import { serveMailbox } from './owa-mock/server.mjs';

try {
  const { values } = parseArgs({ options: { dump: { type: 'string', default: 'dump' }, port: { type: 'string', default: '8787' },
    help: { type: 'boolean', short: 'h' } } });
  if (values.help) console.log('Usage: npm run mock:owa -- [--dump PATH] [--port 8787]');
  else {
    const port = Number(values.port);
    if (!/^\d+$/.test(values.port) || !Number.isInteger(port) || port < 0 || port > 65535) throw new Error('Use a port between 0 and 65535.');
    const mailbox = createMailbox(await importDump(resolve(values.dump)));
    const server = await serveMailbox(mailbox, port);
    const { messages, events, folders } = mailbox.stats();
    console.log(`Mock Exchange: ${server.origin}\nOpen Outlook: ${server.origin}/owa/\nLoaded ${messages} messages, ${events} calendar entries and ${folders} folders.`);
    console.log('Writes are in memory only and lost on restart. The dump is read-only. Nothing is delivered.');
    const stop = () => { void server.close(); };
    process.once('SIGINT', stop);
    process.once('SIGTERM', stop);
  }
} catch (error) {
  console.error(error?.code === 'EADDRINUSE' ? 'Mock port is in use. Choose another with --port.' : `Mock Outlook: ${error.message}`);
  process.exitCode = 1;
}
