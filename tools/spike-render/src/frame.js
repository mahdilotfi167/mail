/*
 * R2 spike — builds the sandboxed mail body document.
 *
 * Production uses a custom mail:// protocol in Rust. The spike uses srcdoc with
 * sandbox="" (no allow-scripts, no allow-same-origin, no allow-forms) and a
 * strict CSP. Styles and fonts are same-origin static files, so the harness
 * must be served over HTTP (npm run serve), not opened from file://.
 */
(function () {
  'use strict';

  var base = new URL('.', window.location.href);
  var origin = window.location.origin === 'null' ? '' : window.location.origin;

  function asset(name) {
    return new URL(name, base).href;
  }

  function csp() {
    var styleSources = "'unsafe-inline'";
    var fontSources = "'none'";
    if (origin) {
      styleSources += ' ' + origin;
      fontSources = origin;
    }
    return [
      "default-src 'none'",
      'img-src data:',
      'style-src ' + styleSources,
      'font-src ' + fontSources,
      "base-uri 'none'",
      "form-action 'none'",
      "frame-src 'none'",
      "object-src 'none'",
    ].join('; ');
  }

  function build(email, mode, theme) {
    var dark = theme === 'dark';
    var paper = mode === 'paper';
    var classes = [];
    var htmlClasses = [];
    if (paper) {
      htmlClasses.push('theme-paper');
      classes.push('mode-paper');
    } else if (dark) {
      htmlClasses.push('dark');
    }
    var lang = email.lang === 'fa' ? 'fa' : 'en';
    var dir = email.bodyDir === 'auto' ? 'auto' : email.bodyDir === 'rtl' ? 'rtl' : 'ltr';

    return [
      '<!doctype html>',
      '<html lang="' + lang + '" dir="' + dir + '" class="' + htmlClasses.join(' ') + '">',
      '<head>',
      '<meta charset="utf-8">',
      '<meta name="viewport" content="width=device-width, initial-scale=1">',
      '<meta http-equiv="Content-Security-Policy" content="' + csp() + '">',
      '<link rel="stylesheet" href="' + asset('tokens.css') + '">',
      '<link rel="stylesheet" href="' + asset('fonts.css') + '">',
      '<link rel="stylesheet" href="' + asset('frame.css') + '">',
      '</head>',
      '<body class="' + classes.join(' ') + '" data-fixture="' + email.id + '">',
      email.bodyHtml,
      '</body>',
      '</html>',
    ].join('');
  }

  window.SpikeFrame = { build: build, csp: csp };
})();
