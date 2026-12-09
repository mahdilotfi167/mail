/**
 * Start or locate the synthetic Exchange server used by connect_mock.
 *
 * The binary is built by CI once (`cargo build -p mock-exchange`). This module
 * never invokes cargo: a second build in the test harness would be slow and is
 * exactly what the desktop packaging workstream is trying to avoid.
 */
import { spawn } from 'node:child_process';
import { accessSync, constants, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const delay = (ms) => new Promise((done) => setTimeout(done, ms));
const isWindows = process.platform === 'win32';

const candidates = [
  'target/debug/mock-exchange',
  'target/release/mock-exchange',
  'tools/mock-exchange/target/debug/mock-exchange',
  'tools/mock-exchange/target/release/mock-exchange',
];

function isExecutable(path) {
  try {
    if (!statSync(path).isFile()) return false;
    if (isWindows) return path.toLowerCase().endsWith('.exe');
    accessSync(path, constants.X_OK);
    return true;
  } catch {
    return false;
  }
}

export function discoverMockBinary({ root = process.cwd(), explicit, env = process.env } = {}) {
  const requested = explicit || env.DESKTOP_SMOKE_MOCK_SERVER;
  if (requested) {
    const path = resolve(root, requested);
    if (!isExecutable(path)) {
      throw new Error(`mock Exchange binary is not executable: ${path}`);
    }
    return path;
  }
  for (const relative of candidates) {
    const path = join(root, relative);
    if (isExecutable(path)) return path;
  }
  return null;
}

export class MockExchangeProcess {
  constructor({ binary, endpoint, verbose = false } = {}) {
    this.binary = binary;
    this.endpoint = endpoint;
    this.verbose = verbose;
    this.child = null;
    this.exited = null;
    this.output = [];
  }

  logs() {
    return this.output.join('').trim();
  }

  addOutput(chunk) {
    const text = String(chunk);
    this.output.push(text);
    if (this.output.join('').length > 16_000) this.output.shift();
    if (this.verbose) process.stderr.write(text);
  }

  async start(timeoutMs = 15_000) {
    if (this.endpoint) {
      await this.waitForHealth(timeoutMs);
      return this.endpoint;
    }
    if (!this.binary) throw new Error('no mock Exchange binary');

    this.child = spawn(this.binary, ['--none', '--listen', '127.0.0.1:0'], {
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
    });
    this.child.stdout.on('data', (chunk) => this.addOutput(chunk));
    this.child.stderr.on('data', (chunk) => this.addOutput(chunk));
    this.child.once('exit', (code, signal) => {
      this.exited = { code, signal };
    });
    this.child.once('error', (error) => {
      this.exited = { code: null, signal: null, error };
    });

    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      if (this.exited) {
        const reason = this.exited.error?.message
          ?? (this.exited.signal ? `signal ${this.exited.signal}` : `code ${this.exited.code}`);
        throw new Error(`mock Exchange exited before listening (${reason})\n${this.logs()}`);
      }
      const match = this.logs().match(/listening on (http:\/\/[^\s]+)/);
      if (match) {
        this.endpoint = match[1];
        await this.waitForHealth(Math.max(1000, deadline - Date.now()));
        return this.endpoint;
      }
      await delay(200);
    }
    throw new Error(`mock Exchange did not print its endpoint\n${this.logs()}`);
  }

  async waitForHealth(timeoutMs) {
    const health = new URL('/health', this.endpoint).toString();
    const deadline = Date.now() + timeoutMs;
    let lastError = null;
    while (Date.now() < deadline) {
      try {
        const response = await fetch(health, { signal: AbortSignal.timeout(1000) });
        if (response.ok) return;
        lastError = `HTTP ${response.status}`;
      } catch (error) {
        lastError = error instanceof Error ? error.message : String(error);
      }
      await delay(200);
    }
    throw new Error(`mock Exchange health check failed: ${lastError}`);
  }

  async stop() {
    if (!this.child || this.exited) return;
    this.child.kill('SIGTERM');
    const stopped = await Promise.race([
      new Promise((done) => this.child.once('exit', () => done(true))),
      delay(3000).then(() => false),
    ]);
    if (!stopped && !this.exited) {
      this.child.kill('SIGKILL');
      await delay(250);
    }
  }
}
