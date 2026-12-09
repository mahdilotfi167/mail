/* Runs before the first paint: theme, interface language and direction. */
(function () {
  try {
    var theme = localStorage.getItem('owaagent:theme:v1') || 'system';
    var prefersDark =
      window.matchMedia &&
      window.matchMedia('(prefers-color-scheme: dark)').matches;
    var dark = theme === 'dark' || (theme === 'system' && prefersDark);
    document.documentElement.classList.toggle('dark', dark);

    var language = localStorage.getItem('owaagent:locale:v1');
    if (language !== 'fa' && language !== 'en') {
      var browserLanguage = ((typeof chrome !== 'undefined' && chrome.i18n && chrome.i18n.getUILanguage()) || navigator.language || 'en').toLowerCase();
      language = browserLanguage.indexOf('fa') === 0 ? 'fa' : 'en';
    }
    document.documentElement.lang = language;
    document.documentElement.dir = language === 'fa' ? 'rtl' : 'ltr';
  } catch (error) {
    /* Storage can be unavailable in hardened browser modes. */
  }
})();
