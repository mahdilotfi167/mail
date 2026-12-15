#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFile, cp, lstat, mkdir, readFile, readdir, readlink, realpath, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { cli, CliError, parseJson, privateRun, requireArgs, waitFor } from './common.mjs';

const identifier = 'ir.bluteam.mailagent';
const usage = 'prepare-a.mjs RUN APP INSPECTOR [STOP_PID]';
const source = join(process.env.XDG_DATA_HOME || join(homedir(), '.local', 'share'), identifier);

async function desktopProcesses(binary) {
  const found = [];
  for (const name of await readdir('/proc')) {
    if (!/^\d+$/.test(name)) continue;
    try {
      const exe = (await readlink(`/proc/${name}/exe`)).replace(/ \(deleted\)$/, '');
      if (exe === binary || exe.endsWith('/mail-agent-desktop')) found.push({ pid: Number(name), exe });
    } catch (error) {
      if (!['ENOENT', 'ESRCH', 'EACCES', 'EPERM'].includes(error.code)) throw error;
    }
  }
  return found;
}

function savedAccount(session) {
  const endpoint = new URL(session.endpoint);
  const mailbox = session.mailbox ?? session.username;
  if (endpoint.origin !== 'https://email.bluteam.ir' || endpoint.username || endpoint.password || endpoint.search || endpoint.hash ||
      endpoint.pathname.toLowerCase() !== '/ews/exchange.asmx' || !/^me\.lotfi@[^@]+$/i.test(mailbox) || typeof session.username !== 'string') {
    throw new CliError('Saved desktop session is not the expected live mailbox');
  }
  // Match crates/app-runtime/src/account.rs; don't seed legacy or mock stores.
  endpoint.pathname = '/EWS/Exchange.asmx';
  const username = session.username.trim();
  const domain = session.domain?.trim();
  const authUser = domain && !username.includes('\\') && !username.includes('@') ? `${domain}\\${username}` : username;
  const digest = createHash('sha256').update(`${endpoint.href}|${mailbox.toLowerCase()}|${authUser.toLowerCase()}`).digest('hex').slice(0, 32);
  return `exchange-${endpoint.hostname.replace(/[^\da-z]/g, '-').slice(0, 16)}-${digest}.sqlite`;
}

await cli('prepare-a', async () => {
  const args = process.argv.slice(2);
  if (args[0] === '--help') return { usage };
  requireArgs(args, 3, 4);
  process.umask(0o077);
  const [path, app, inspector, stopPid] = args;
  const dir = await privateRun(path);
  const binary = await realpath(app);
  const inspectBinary = await realpath(inspector);
  if (!(await lstat(source)).isDirectory()) throw new CliError('Desktop source must be a real data directory');
  const dbName = savedAccount(parseJson(await readFile(join(source, 'session.json'), 'utf8')));
  const processes = await desktopProcesses(binary);
  if (stopPid) {
    if (!/^[1-9]\d*$/.test(stopPid) || processes.length !== 1 ||
        processes[0].pid !== Number(stopPid) || await readlink(`/proc/${stopPid}/exe`) !== binary) {
      throw new CliError('STOP_PID does not match the executable of the sole running desktop app');
    }
    process.kill(Number(stopPid), 'SIGTERM');
    await waitFor(async () => !(await desktopProcesses(binary)).length, 5000);
  } else if (processes.length) {
    throw new CliError('Exit the regular app first, or pass its verified STOP_PID');
  }

  // These paths must not already exist. Never overwrite an earlier backup or
  // point the driver at the original user directory.
  const backup = join(dir, 'original-backup');
  const isolated = join(dir, 'desktop', 'data', identifier);
  await mkdir(join(dir, 'desktop'), { mode: 0o700 });
  await mkdir(join(dir, 'desktop', 'data'), { mode: 0o700 });
  await mkdir(backup, { mode: 0o700 });
  const backupData = join(backup, identifier);
  await cp(source, backupData, { recursive: true, errorOnExist: true, force: false, preserveTimestamps: true });
  if ((await desktopProcesses(binary)).length) throw new CliError('Desktop restarted during backup; discard this run directory');
  await mkdir(isolated, { mode: 0o700 });
  const entries = await readdir(backupData, { withFileTypes: true });
  if (!entries.some((entry) => entry.isFile() && entry.name === dbName)) throw new CliError('No store for the saved Exchange account');
  for (const name of [dbName, `${dbName}-wal`]) {
    if (entries.some((entry) => entry.isFile() && entry.name === name)) {
      await copyFile(join(backupData, name), join(isolated, name));
    }
  }
  let report;
  try { report = JSON.parse(execFileSync(inspectBinary, [join(isolated, dbName)], { encoding: 'utf8', timeout: 15_000, stdio: ['ignore', 'pipe', 'ignore'] })); }
  catch { throw new CliError('Encrypted working-copy inspection failed; not starting the app'); }
  if (!report.ok || report.report?.pendingWrites !== 0) throw new CliError('Working copy has pending writes or was not validated');
  await copyFile(join(backupData, 'session.json'), join(isolated, 'session.json'));
  // Don't inherit provider config, web caches, or credentials from unrelated
  // settings. The saved EWS password stays in the unchanged OS keychain.
  await writeFile(join(isolated, 'settings.json'), JSON.stringify({
    markRead: 'never', readingPane: 'right', notifications: false, notificationPreview: false, triage: false, providers: [],
  }), { mode: 0o600 });
  return { backup, dataDir: isolated, exchangeStores: 1, pendingWrites: 0 };
});
