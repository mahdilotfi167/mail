/* Pre-paint theme, language and density. Kept as a public file so the Tauri
 * CSP can stay `script-src 'self'` (no inline scripts). */
(function () {
  try {
    var stored = localStorage.getItem('mailagent:settings:v1');
    var settings = stored ? JSON.parse(stored) : {};
    var theme = settings.theme || localStorage.getItem('mailagent:theme:v1');
    var mode = theme === 'light' || theme === 'dark' ? theme : 'system';
    var dark = mode === 'dark' || (mode === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches);
    if (dark) document.documentElement.classList.add('dark');
    var lang = settings.language || localStorage.getItem('mailagent:language:v1');
    if (lang === 'fa') {
      document.documentElement.lang = 'fa';
      document.documentElement.dir = 'rtl';
    }
    var density = settings.density || localStorage.getItem('mailagent:density:v1');
    if (density === 'compact') document.documentElement.dataset.density = 'compact';
  } catch (_) {}
})();
