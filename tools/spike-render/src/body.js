/*
 * R2 spike — body-only route used for one-to-one engine comparison of mail
 * HTML (no app shell, no agent panel). Query: fixture, lang, theme, body.
 */
(function () {
  'use strict';

  var params = new URLSearchParams(window.location.search);
  var emails = window.__SPIKE_EMAILS__;
  var id = params.get('fixture') || 'e01';
  var lang = params.get('lang') === 'fa' ? 'fa' : 'en';
  var theme = params.get('theme') === 'dark' ? 'dark' : 'light';
  var bodyParam = params.get('body');
  var email = emails.find(function (item) { return item.id === id; }) || emails[0];
  var mode = bodyParam === 'paper' || bodyParam === 'adaptive' ? bodyParam : email.mode;

  document.documentElement.lang = lang;
  document.documentElement.dir = lang === 'fa' ? 'rtl' : 'ltr';
  document.documentElement.classList.toggle('dark', theme === 'dark');

  var frame = document.getElementById('frame');
  window.__spikeReady = false;

  frame.addEventListener('load', function () {
    var fonts = document.fonts && document.fonts.ready ? document.fonts.ready : Promise.resolve();
    fonts.then(function () {
      requestAnimationFrame(function () {
        setTimeout(function () { window.__spikeReady = true; }, 120);
      });
    });
  }, { once: true });

  frame.srcdoc = window.SpikeFrame.build(email, mode, theme);
})();
