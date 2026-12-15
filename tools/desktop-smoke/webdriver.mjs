/**
 * Minimal W3C WebDriver client and tauri-driver supervisor.
 *
 * No npm dependencies: the harness must run directly from CI with
 * `node tools/desktop-smoke/run.mjs`, without a root package.json script.
 */
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import net from 'node:net';

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export class WebDriverError extends Error {
  constructor(message, detail) {
    super(message);
    this.name = 'WebDriverError';
    this.detail = detail;
  }
}

export function getFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.once('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      const port = typeof address === 'object' && address ? address.port : null;
      server.close((error) => (error ? reject(error) : resolve(port)));
    });
  });
}

async function waitForStatus(url, deadline, driver) {
  let lastError = null;
  while (Date.now() < deadline) {
    if (driver.exited) {
      throw new WebDriverError(
        `tauri-driver exited before becoming ready (${describeExit(driver.exited)})`,
        driver.logs(),
      );
    }
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(1000) });
      if (response.ok) return;
      lastError = `HTTP ${response.status}`;
    } catch (error) {
      lastError = error instanceof Error ? error.message : String(error);
    }
    await delay(250);
  }
  throw new WebDriverError(`tauri-driver did not become ready: ${lastError}`, driver.logs());
}

function describeExit(exit) {
  if (exit.error) return exit.error.message;
  return exit.signal ? `signal ${exit.signal}` : `code ${exit.code}`;
}

export class TauriDriver {
  constructor({ driver = 'tauri-driver', nativeDriver, port, nativePort, cwd, verbose = false, onStderr } = {}) {
    this.options = { driver, nativeDriver, port, nativePort, cwd, verbose, onStderr };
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
    if (this.output.join('').length > 32_000) this.output.shift();
    if (this.options.verbose) process.stderr.write(text);
  }

  async start(timeoutMs = 15_000) {
    const { driver, nativeDriver, port, nativePort, cwd } = this.options;
    const args = [
      '--port', String(port),
      '--native-port', String(nativePort),
    ];
    if (nativeDriver) args.push('--native-driver', nativeDriver);

    this.child = spawn(driver, args, {
      cwd,
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
    });
    this.child.stdout.on('data', (chunk) => this.addOutput(chunk));
    this.child.stderr.on('data', (chunk) => {
      this.addOutput(chunk);
      this.options.onStderr?.(String(chunk));
    });
    this.child.once('exit', (code, signal) => {
      this.exited = { code, signal };
    });
    this.child.once('error', (error) => {
      this.exited = { code: null, signal: null, error };
    });

    await waitForStatus(`http://127.0.0.1:${port}/status`, Date.now() + timeoutMs, this);
  }

  async stop() {
    if (!this.child || this.exited) return;
    this.child.kill('SIGTERM');
    const stopped = await Promise.race([
      once(this.child, 'exit').then(() => true),
      delay(3000).then(() => false),
    ]);
    if (!stopped && !this.exited) {
      this.child.kill('SIGKILL');
      await Promise.race([once(this.child, 'exit'), delay(1000)]);
    }
  }
}

export class WebDriverClient {
  constructor({ baseUrl, requestTimeoutMs = 10_000 }) {
    this.baseUrl = baseUrl.replace(/\/$/, '');
    this.requestTimeoutMs = requestTimeoutMs;
    this.sessionId = null;
  }

  async request(method, path, body, timeoutMs = this.requestTimeoutMs) {
    let response;
    try {
      response = await fetch(`${this.baseUrl}${path}`, {
        method,
        headers: body === undefined ? undefined : { 'content-type': 'application/json' },
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: AbortSignal.timeout(timeoutMs),
      });
    } catch (error) {
      throw new WebDriverError(
        `${method} ${path} failed: ${error instanceof Error ? error.message : String(error)}`,
      );
    }

    const text = await response.text();
    let payload = text;
    try {
      payload = text ? JSON.parse(text) : null;
    } catch {
      /* keep the raw text for diagnostics */
    }

    const value = payload && typeof payload === 'object' ? payload.value : undefined;
    if (!response.ok) {
      throw new WebDriverError(`${method} ${path} -> HTTP ${response.status}`, payload);
    }
    if (value && typeof value === 'object' && typeof value.error === 'string') {
      throw new WebDriverError(value.message || value.error, value);
    }
    return value;
  }

  async createSession(application) {
    const value = await this.request('POST', '/session', {
      capabilities: {
        alwaysMatch: {
          browserName: 'wry',
          'tauri:options': { application },
        },
        firstMatch: [{}],
      },
    });
    if (!value || typeof value.sessionId !== 'string') {
      throw new WebDriverError('WebDriver did not return a session id', value);
    }
    this.sessionId = value.sessionId;
    return value;
  }

  async setTimeouts({ script = 60_000, pageLoad = 60_000, implicit = 0 } = {}) {
    if (!this.sessionId) throw new WebDriverError('no WebDriver session');
    await this.request('POST', `/session/${this.sessionId}/timeouts`, {
      script,
      pageLoad,
      implicit,
    });
  }

  async execute(script, args = []) {
    return this.request('POST', `/session/${this.sessionId}/execute/sync`, { script, args });
  }

  async executeAsync(script, args = [], timeoutMs) {
    return this.request(
      'POST',
      `/session/${this.sessionId}/execute/async`,
      { script, args },
      timeoutMs ?? Math.max(this.requestTimeoutMs, 60_000),
    );
  }

  async getTitle() {
    return this.request('GET', `/session/${this.sessionId}/title`);
  }

  async getWindowHandle() {
    return this.request('GET', `/session/${this.sessionId}/window`);
  }

  async getWindowHandles() {
    return this.request('GET', `/session/${this.sessionId}/window/handles`);
  }

  async switchToWindow(handle) {
    return this.request('POST', `/session/${this.sessionId}/window`, { handle });
  }

  async quit() {
    if (!this.sessionId) return;
    try {
      await this.request('DELETE', `/session/${this.sessionId}`);
    } catch {
      /* best effort: the driver may already be stopping */
    } finally {
      this.sessionId = null;
    }
  }
}
