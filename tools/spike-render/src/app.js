/*
 * R2 rendering spike — shell and synthetic mail preview.
 * Plain DOM on purpose: this spike tests engines, tokens, fonts and RTL, not
 * the production React stack. Layout follows DESIGN.md §5.1 and §7.3–7.7.
 */
(function () {
  'use strict';

  var fixtures = window.__SPIKE_EMAILS__;
  var params = new URLSearchParams(window.location.search);
  var state = {
    fixture: params.get('fixture') || 'e01',
    uiLang: params.get('lang') === 'fa' ? 'fa' : 'en',
    theme: params.get('theme') === 'dark' ? 'dark' : 'light',
    density: params.get('density') === 'compact' ? 'compact' : 'comfortable',
    body: params.get('body') || 'auto',
    agent: params.get('agent') !== '0',
    controls: params.get('controls') !== '0',
    staticView: params.get('static') === '1',
  };

  var dictionary = {
    en: {
      mail: 'Mail', calendar: 'Calendar', people: 'People', tasks: 'Tasks',
      agent: 'Agent', settings: 'Settings', favorites: 'Favorites',
      folders: 'Folders', categories: 'Categories', inbox: 'Inbox',
      drafts: 'Drafts', sent: 'Sent', junk: 'Junk', archive: 'Archive',
      trash: 'Trash', outbox: 'Outbox', sync: 'Synced just now',
      search: 'Search mail', focused: 'Focused', other: 'Other',
      messages: 'Messages', unread: 'Unread', to: 'to', me: 'me',
      external: 'External', aiSummary: 'AI summary', askAi: 'Ask AI',
      remoteBlocked: 'Pictures in this message are hidden to protect your privacy.',
      showPictures: 'Show pictures', alwaysShow: 'Always show from sender',
      attachments: 'Attachments', saveAll: 'Save all',
      reply: 'Reply', replyAll: 'Reply all', forward: 'Forward',
      delete: 'Delete', move: 'Move to', flag: 'Flag', categorize: 'Categorize',
      more: 'More', assistant: 'Assistant', local: 'Local',
      you: 'You', summarize: 'Summarize this thread',
      assistantReply: 'Here is the short version. The thread is about the Q4 budget; two open questions change the timeline.',
      toolLine: 'Searched Inbox for “budget” · 12 results',
      approvalTitle: 'Draft a reply to the thread',
      approvalBody: 'The assistant prepared a reply that mentions the revised budget and asks for approval by Thursday.',
      approve: 'Approve and save draft', deny: 'Deny',
      composer: 'Ask about this email…', newMessage: 'New message',
      privacy: 'Stays on this device', today: 'Today',
      msgCount: 'messages', subject: 'Subject',
    },
    fa: {
      mail: 'ایمیل', calendar: 'تقویم', people: 'مخاطبان', tasks: 'کارها',
      agent: 'دستیار', settings: 'تنظیمات', favorites: 'موردعلاقه‌ها',
      folders: 'پوشه‌ها', categories: 'دسته‌ها', inbox: 'صندوق ورودی',
      drafts: 'پیش‌نویس‌ها', sent: 'ارسال‌شده', junk: 'هرزنامه',
      archive: 'بایگانی', trash: 'حذف‌شده‌ها', outbox: 'صندوق خروجی',
      sync: 'همین حالا همگام شد', search: 'جست‌وجوی ایمیل',
      focused: 'مهم', other: 'دیگر', messages: 'پیام‌ها', unread: 'خوانده‌نشده',
      to: 'به', me: 'من', external: 'خارجی', aiSummary: 'خلاصهٔ هوش مصنوعی',
      askAi: 'پرسش از دستیار',
      remoteBlocked: 'تصاویر این پیام برای حفظ حریم خصوصی پنهان شده‌اند.',
      showPictures: 'نمایش تصاویر', alwaysShow: 'همیشه از این فرستنده',
      attachments: 'پیوست‌ها', saveAll: 'ذخیرهٔ همه',
      reply: 'پاسخ', replyAll: 'پاسخ به همه', forward: 'ارسال',
      delete: 'حذف', move: 'انتقال به', flag: 'پرچم', categorize: 'دسته‌بندی',
      more: 'بیشتر', assistant: 'دستیار', local: 'محلی',
      you: 'شما', summarize: 'این رشته را خلاصه کن',
      assistantReply: 'خلاصهٔ کوتاه: این رشته دربارهٔ بودجهٔ سه‌ماههٔ چهارم است؛ دو پرسش باز زمان‌بندی را تغییر می‌دهد.',
      toolLine: 'جست‌وجو در صندوق ورودی برای «بودجه» · ۱۲ نتیجه',
      approvalTitle: 'پیش‌نویس پاسخ به این رشته',
      approvalBody: 'دستیار پاسخی آماده کرده که بودجهٔ بازنگری‌شده را ذکر می‌کند و تأیید تا پنجشنبه را می‌خواهد.',
      approve: 'تأیید و ذخیرهٔ پیش‌نویس', deny: 'رد',
      composer: 'دربارهٔ این ایمیل بپرسید…', newMessage: 'پیام تازه',
      privacy: 'روی همین دستگاه می‌ماند', today: 'امروز',
      msgCount: 'پیام', subject: 'موضوع',
    },
  };

  var icons = {
    mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/>',
    calendar: '<rect x="3" y="4" width="18" height="17" rx="2"/><path d="M8 2v4M16 2v4M3 10h18"/>',
    users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>',
    tasks: '<path d="M9 6h11M9 12h11M9 18h11"/><path d="m3 6 1.5 1.5L7 5M3 12l1.5 1.5L7 11M3 18l1.5 1.5L7 17"/>',
    sparkles: '<path d="m12 3 1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9Z"/><path d="M19 15l.9 2.1L22 18l-2.1.9L19 21l-.9-2.1L16 18l2.1-.9Z"/>',
    settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.1-1.55 1.7 1.7 0 0 0-1.88.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9a1.7 1.7 0 0 0 1.55 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.55 1Z"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>',
    filter: '<path d="M4 5h16l-6 7v5l-4 2v-7Z"/>',
    reply: '<path d="m9 17-5-5 5-5"/><path d="M4 12h9a7 7 0 0 1 7 7"/>',
    replyAll: '<path d="m7 17-5-5 5-5"/><path d="m12 17-5-5 5-5"/><path d="M7 12h7a7 7 0 0 1 7 7"/>',
    forward: '<path d="m15 17 5-5-5-5"/><path d="M20 12h-9a7 7 0 0 0-7 7"/>',
    archive: '<rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v11a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8M10 12h4"/>',
    trash: '<path d="M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14M10 11v5M14 11v5"/>',
    flag: '<path d="M4 21V4h9l-1 3h8l-2 5 2 5h-9l-1-3H4"/>',
    tag: '<path d="M20 12 12 20l-8-8V4h8Z"/><circle cx="8" cy="8" r="1"/>',
    paperclip: '<path d="m21 11-8.5 8.5a5 5 0 0 1-7-7L14 4a3.5 3.5 0 0 1 5 5l-8.5 8.5a2 2 0 0 1-3-3L16 6"/>',
    chevron: '<path d="m6 9 6 6 6-6"/>',
    shield: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z"/><path d="m9 12 2 2 4-4"/>',
    drive: '<rect x="3" y="4" width="18" height="7" rx="1"/><rect x="3" y="13" width="18" height="7" rx="1"/><path d="M7 7.5h.01M7 16.5h.01"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    refresh: '<path d="M21 12a9 9 0 1 1-3-6.7L21 8"/><path d="M21 3v5h-5"/>',
    file: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/>',
    image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="m21 15-5-5L5 20"/>',
  };

  function icon(name, options) {
    var mirror = options && options.mirror ? ' data-mirror-rtl' : '';
    return '<svg class="icon"' + mirror + ' viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + icons[name] + '</svg>';
  }

  function t(key) {
    return dictionary[state.uiLang][key] || dictionary.en[key] || key;
  }

  function esc(value) {
    return String(value == null ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function detectDirection(text) {
    var stripped = String(text || '')
      .replace(/https?:\/\/\S+/g, ' ')
      .replace(/\S+@\S+/g, ' ');
    var rtl = 0;
    var ltr = 0;
    var first = null;
    for (var i = 0; i < stripped.length; i += 1) {
      var ch = stripped[i];
      if (!/\p{L}/u.test(ch)) continue;
      var isRtl = /[\u0590-\u05FF\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/u.test(ch);
      if (!first) first = isRtl ? 'rtl' : 'ltr';
      if (isRtl) rtl += 1;
      else ltr += 1;
    }
    if (rtl > ltr) return 'rtl';
    if (ltr > rtl) return 'ltr';
    return first || 'ltr';
  }

  function locale() {
    return state.uiLang === 'fa' ? 'fa-IR-u-ca-persian-nu-arabext' : 'en-US';
  }

  function fmtNumber(value) {
    return new Intl.NumberFormat(locale()).format(value);
  }

  function fmtTime(iso) {
    return new Intl.DateTimeFormat(locale(), {
      hour: '2-digit', minute: '2-digit', hour12: state.uiLang !== 'fa', timeZone: 'UTC',
    }).format(new Date(iso));
  }

  function fmtFullDate(iso) {
    return new Intl.DateTimeFormat(locale(), {
      weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit',
      hour12: state.uiLang !== 'fa', timeZone: 'UTC',
    }).format(new Date(iso));
  }

  function selectedEmail() {
    for (var i = 0; i < fixtures.length; i += 1) {
      if (fixtures[i].id === state.fixture) return fixtures[i];
    }
    return fixtures[0];
  }

  function modeFor(email) {
    if (state.body === 'paper' || state.body === 'adaptive') return state.body;
    return email.mode;
  }

  function initials(name) {
    var clean = String(name || '?').trim();
    var parts = clean.split(/\s+/);
    if (parts.length === 1) return parts[0].slice(0, 2);
    return parts[0].charAt(0) + parts[parts.length - 1].charAt(0);
  }

  function categoryLabel(name) {
    var labels = {
      blue: ['Projects', 'پروژه‌ها'],
      green: ['Finance', 'مالی'],
      orange: ['Operations', 'عملیات'],
      purple: ['Design', 'طراحی'],
      teal: ['Support', 'پشتیبانی'],
      gray: ['Other', 'دیگر'],
    };
    var pair = labels[name] || labels.gray;
    return state.uiLang === 'fa' ? pair[1] : pair[0];
  }

  function railItem(name, label, active) {
    return '<button class="rail-item" type="button" title="' + esc(label) + '" aria-label="' + esc(label) + '"' +
      (active ? ' aria-current="page"' : '') + '>' + icon(name) + '</button>';
  }

  function folderRow(iconName, label, count, active) {
    return '<button class="folder-row" type="button"' + (active ? ' aria-current="true"' : '') + '>' +
      icon(iconName) +
      '<span class="folder-label">' + esc(label) + '</span>' +
      (count ? '<span class="folder-count">' + esc(fmtNumber(count)) + '</span>' : '') +
      '</button>';
  }

  function messageRow(email, selected) {
    var subjectDir = detectDirection(email.subject);
    var attachments = email.attachments.length
      ? '<span class="row-flags">' + icon('paperclip') + '</span>'
      : '';
    var flag = email.flagged
      ? '<span class="row-flags" style="color:var(--content-negative-primary)">' + icon('flag') + '</span>'
      : '';
    return '<button class="message-row" type="button" role="option" aria-selected="' + selected + '" data-unread="' + email.unread + '" data-id="' + email.id + '">' +
      '<span class="unread-dot" aria-hidden="true"></span>' +
      '<span class="avatar" aria-hidden="true">' + esc(initials(email.fromName)) + '</span>' +
      '<span class="row-main">' +
        '<span class="row-line1"><span class="row-sender" dir="auto">' + esc(email.fromName) + '</span><span class="row-time">' + esc(fmtTime(email.date)) + '</span></span>' +
        '<span class="row-subject" dir="' + subjectDir + '">' + esc(email.subject) + '</span>' +
        '<span class="row-line3"><span class="row-preview" dir="auto">' + esc(email.preview) + '</span>' + attachments + flag + '</span>' +
      '</span>' +
    '</button>';
  }

  function reader(left) {
    var email = selectedEmail();
    var mode = modeFor(email);
    var paper = mode === 'paper';
    var subjectDir = detectDirection(email.subject);
    var summary = email.aiSummary[state.uiLang] || email.aiSummary.en;
    var external = email.external
      ? '<span class="badge badge-external">' + esc(t('external')) + '</span>'
      : '';
    var banner = email.blockedRemote > 0
      ? '<div class="banner" role="status">' + icon('shield') +
          '<span class="banner-text">' + esc(t('remoteBlocked')) + '</span>' +
          '<span class="banner-actions"><button class="text-btn" type="button">' + esc(t('showPictures')) + '</button>' +
          '<button class="text-btn" type="button">' + esc(t('alwaysShow')) + '</button></span>' +
        '</div>'
      : '';
    var attachments = email.attachments.length
      ? '<div class="attachments" aria-label="' + esc(t('attachments')) + '">' +
          email.attachments.map(function (file) {
            var fileIcon = file.type === 'image' ? 'image' : 'file';
            return '<div class="attachment">' + icon(fileIcon) +
              '<span class="attachment-name" title="' + esc(file.name) + '">' + esc(file.name) + '</span>' +
              '<span class="attachment-size">' + esc(file.size) + '</span></div>';
          }).join('') +
        '</div>'
      : '';
    var summaryItems = summary.map(function (line) {
      return '<li>' + esc(line) + '</li>';
    }).join('');
    var recipientLine = t('to') + ' ' + esc(t('me')) + ', ' + esc(email.to[1] || '') + ', +1';
    return '<article class="reader" aria-label="' + esc(email.subject) + '">' +
      '<div class="reader-toolbar">' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('reply')) + '" title="' + esc(t('reply')) + '">' + icon('reply', { mirror: true }) + '</button>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('replyAll')) + '" title="' + esc(t('replyAll')) + '">' + icon('replyAll', { mirror: true }) + '</button>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('forward')) + '" title="' + esc(t('forward')) + '">' + icon('forward', { mirror: true }) + '</button>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('archive')) + '" title="' + esc(t('archive')) + '">' + icon('archive') + '</button>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('delete')) + '" title="' + esc(t('delete')) + '">' + icon('trash') + '</button>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('flag')) + '" title="' + esc(t('flag')) + '" aria-pressed="' + (email.flagged ? 'true' : 'false') + '">' + icon('flag') + '</button>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('categorize')) + '" title="' + esc(t('categorize')) + '">' + icon('tag') + '</button>' +
        '<span class="toolbar-spacer"></span>' +
        '<button class="btn btn-ghost" type="button">' + icon('sparkles') + ' ' + esc(t('askAi')) + '</button>' +
        (left ? icon('chevron') : '') + (left ? icon('chevron', { mirror: true }) : '') +
      '</div>' +
      '<div class="reader-scroll">' +
        '<h1 class="subject" dir="' + subjectDir + '">' + esc(email.subject) + '</h1>' +
        '<span class="cat cat-' + esc(email.category) + '">' + esc(categoryLabel(email.category)) + '</span>' +
        '<div class="sender-block" style="margin-block-start:12px">' +
          '<span class="avatar avatar-lg" aria-hidden="true">' + esc(initials(email.fromName)) + '</span>' +
          '<div class="sender-main">' +
            '<div class="sender-line"><span class="sender-name" dir="auto">' + esc(email.fromName) + '</span>' + external + '</div>' +
            '<div class="sender-address" dir="ltr">' + esc(email.fromAddress) + '</div>' +
            '<div class="recipients">' + recipientLine + '</div>' +
          '</div>' +
          '<div class="sender-date">' + esc(fmtFullDate(email.date)) + '</div>' +
        '</div>' +
        banner +
        '<section class="ai-block" aria-label="' + esc(t('aiSummary')) + '">' +
          '<div class="ai-head">' + icon('sparkles') + '<span class="badge badge-ai">AI</span>' + esc(t('aiSummary')) + '</div>' +
          '<ul>' + summaryItems + '</ul>' +
        '</section>' +
        attachments +
        '<div class="body-wrap ' + (paper ? 'paper' : '') + '">' +
          '<iframe class="body-frame" id="mail-body" title="' + esc(t('subject')) + '" sandbox="" referrerpolicy="no-referrer"></iframe>' +
        '</div>' +
      '</div>' +
    '</article>';
  }

  function agentPanel() {
    var summary = selectedEmail().aiSummary[state.uiLang] || selectedEmail().aiSummary.en;
    return '<aside class="agent" aria-label="' + esc(t('assistant')) + '">' +
      '<div class="agent-head">' + icon('sparkles') + '<span class="agent-title">' + esc(t('assistant')) + '</span>' +
        '<span class="badge badge-neutral">' + icon('drive') + esc(t('local')) + '</span>' +
        '<button class="icon-btn" type="button" aria-label="' + esc(t('clock')) + '">' + icon('clock') + '</button>' +
      '</div>' +
      '<div class="agent-scroll">' +
        '<div class="chat-user">' + esc(t('summarize')) + '</div>' +
        '<div class="chat-assistant">' + esc(summary[0]) + ' ' + esc(summary[2]) + '</div>' +
        '<div class="ai-block"><div class="ai-head">' + icon('sparkles') + '<span class="badge badge-ai">AI</span>' + esc(t('aiSummary')) + '</div>' +
          '<ul>' + summary.map(function (line) { return '<li>' + esc(line) + '</li>'; }).join('') + '</ul></div>' +
        '<div class="tool-line" role="status"><span class="tool-tile">' + icon('search') + '</span><span class="tool-summary">' + esc(t('toolLine')) + '</span>' + icon('chevron') + '</div>' +
        '<div class="approval-card">' +
          '<div class="approval-title">' + icon('shield') + ' ' + esc(t('approvalTitle')) + '</div>' +
          '<p class="approval-body">' + esc(t('approvalBody')) + '</p>' +
          '<div class="approval-actions"><button class="btn btn-primary" type="button">' + esc(t('approve')) + '</button>' +
          '<button class="btn" type="button">' + esc(t('deny')) + '</button></div>' +
        '</div>' +
      '</div>' +
      '<div class="agent-composer"><textarea class="composer-input" placeholder="' + esc(t('composer')) + '"></textarea></div>' +
    '</aside>';
  }

  function devbar() {
    var options = fixtures.map(function (email) {
      return '<option value="' + email.id + '"' + (email.id === state.fixture ? ' selected' : '') + '>' + esc(email.id + ' · ' + email.shape + ' · ' + email.lang) + '</option>';
    }).join('');
    return '<div class="devbar" aria-label="spike controls">' +
      '<label>fixture <select id="dev-fixture">' + options + '</select></label>' +
      '<label>lang <select id="dev-lang"><option value="en"' + (state.uiLang === 'en' ? ' selected' : '') + '>en</option><option value="fa"' + (state.uiLang === 'fa' ? ' selected' : '') + '>fa</option></select></label>' +
      '<label>theme <select id="dev-theme"><option value="light"' + (state.theme === 'light' ? ' selected' : '') + '>light</option><option value="dark"' + (state.theme === 'dark' ? ' selected' : '') + '>dark</option></select></label>' +
      '<label>density <select id="dev-density"><option value="comfortable"' + (state.density === 'comfortable' ? ' selected' : '') + '>comfortable</option><option value="compact"' + (state.density === 'compact' ? ' selected' : '') + '>compact</option></select></label>' +
      '<label>body <select id="dev-body"><option value="auto"' + (state.body === 'auto' ? ' selected' : '') + '>auto</option><option value="adaptive"' + (state.body === 'adaptive' ? ' selected' : '') + '>adaptive</option><option value="paper"' + (state.body === 'paper' ? ' selected' : '') + '>paper</option></select></label>' +
      '<label>agent <select id="dev-agent"><option value="1"' + (state.agent ? ' selected' : '') + '>on</option><option value="0"' + (!state.agent ? ' selected' : '') + '>off</option></select></label>' +
      '<button id="dev-next" type="button">next →</button>' +
    '</div>';
  }

  function shell() {
    var selected = selectedEmail();
    var folders = [
      ['inbox', 'inbox', 12], ['drafts', 'drafts', 3], ['sent', 'sent', 0],
      ['archive', 'archive', 0], ['trash', 'trash', 0], ['junk', 'junk', 0],
    ];
    return '<div class="app" data-density="' + state.density + '">' +
      '<nav class="rail" aria-label="' + esc(t('mail')) + '">' +
        railItem('mail', t('mail'), true) +
        railItem('calendar', t('calendar'), false) +
        railItem('users', t('people'), false) +
        railItem('tasks', t('tasks'), false) +
        railItem('sparkles', t('agent'), false) +
        '<span class="rail-spacer"></span>' +
        railItem('settings', t('settings'), false) +
        '<button class="rail-avatar" type="button" aria-label="Account">SA</button>' +
      '</nav>' +
      '<aside class="sidebar" aria-label="' + esc(t('folders')) + '">' +
        '<div class="account">' +
          '<span class="avatar" aria-hidden="true">SA</span>' +
          '<span class="account-name">Sara Ahmadi<span class="account-address">sara@example.com</span></span>' +
          icon('chevron') +
        '</div>' +
        '<div class="folders">' +
          '<div class="folder-group">' + esc(t('favorites')) + '</div>' +
          folderRow('inbox', t('inbox'), 12, true) +
          folderRow('sent', t('sent'), 0, false) +
          '<div class="folder-group">' + esc(t('folders')) + '</div>' +
          folders.slice(1).map(function (entry) { return folderRow(entry[1], t(entry[1]), entry[2], false); }).join('') +
          '<div class="folder-group">' + esc(t('categories')) + '</div>' +
          '<div style="padding:4px 8px"><span class="cat cat-teal">' + esc(state.uiLang === 'fa' ? 'مالی' : 'Finance') + '</span> ' +
          '<span class="cat cat-orange">' + esc(state.uiLang === 'fa' ? 'پروژه‌ها' : 'Projects') + '</span></div>' +
        '</div>' +
        '<div class="sync-line"><span class="sync-dot"></span>' + esc(t('sync')) + '</div>' +
      '</aside>' +
      '<section class="list-pane" aria-label="' + esc(t('messages')) + '">' +
        '<div class="list-toolbar">' +
          '<input class="search" type="search" dir="auto" placeholder="' + esc(t('search')) + '" aria-label="' + esc(t('search')) + '">' +
          '<button class="icon-btn" type="button" aria-label="Filter">' + icon('filter') + '</button>' +
        '</div>' +
        '<div class="list-head"><span class="count">' + esc(fmtNumber(fixtures.length)) + '</span> ' + esc(t('msgCount')) +
          '<span style="flex:1"></span><span>' + esc(t('focused')) + ' · ' + esc(t('other')) + '</span></div>' +
        '<div class="message-list" role="listbox" aria-label="' + esc(t('messages')) + '" aria-multiselectable="true">' +
          fixtures.map(function (email) { return messageRow(email, email.id === selected.id); }).join('') +
        '</div>' +
      '</section>' +
      reader(true) +
      (state.agent ? agentPanel() : '') +
    '</div>' +
    (state.controls ? devbar() : '');
  }

  function applyDocumentState() {
    var root = document.documentElement;
    root.lang = state.uiLang;
    root.dir = state.uiLang === 'fa' ? 'rtl' : 'ltr';
    root.classList.toggle('dark', state.theme === 'dark');
    root.dataset.density = state.density;
    root.dataset.controls = state.controls ? 'on' : 'off';
    root.dataset.static = state.staticView ? 'on' : 'off';
    document.body.dataset.density = state.density;
  }

  function syncUrl() {
    var next = new URLSearchParams();
    next.set('fixture', state.fixture);
    next.set('lang', state.uiLang);
    next.set('theme', state.theme);
    next.set('density', state.density);
    next.set('body', state.body);
    next.set('agent', state.agent ? '1' : '0');
    next.set('controls', state.controls ? '1' : '0');
    if (state.staticView) next.set('static', '1');
    history.replaceState(null, '', '?' + next.toString());
  }

  function setReady() {
    var iframe = document.getElementById('mail-body');
    var email = selectedEmail();
    var mode = modeFor(email);
    window.__spikeReady = false;
    var finish = function () {
      var fonts = document.fonts && document.fonts.ready ? document.fonts.ready : Promise.resolve();
      fonts.then(function () {
        requestAnimationFrame(function () {
          setTimeout(function () { window.__spikeReady = true; }, 120);
        });
      });
    };
    if (iframe) {
      iframe.addEventListener('load', function () { setTimeout(finish, 350); }, { once: true });
      iframe.srcdoc = window.SpikeFrame.build(email, mode, state.theme);
      setTimeout(finish, 3000);
    } else {
      finish();
    }
  }

  function wire() {
    document.querySelectorAll('.message-row').forEach(function (row) {
      row.addEventListener('click', function () {
        state.fixture = row.dataset.id;
        state.controls = true;
        syncUrl();
        render();
      });
    });
    var bind = function (id, key, parse) {
      var element = document.getElementById(id);
      if (!element) return;
      element.addEventListener('change', function () {
        state[key] = parse ? parse(element.value) : element.value;
        syncUrl();
        render();
      });
    };
    bind('dev-fixture', 'fixture');
    bind('dev-lang', 'uiLang');
    bind('dev-theme', 'theme');
    bind('dev-density', 'density');
    bind('dev-body', 'body');
    bind('dev-agent', 'agent', function (value) { return value === '1'; });
    var next = document.getElementById('dev-next');
    if (next) {
      next.addEventListener('click', function () {
        var current = selectedEmail().index;
        var following = fixtures[(current + 1) % fixtures.length];
        state.fixture = following.id;
        syncUrl();
        render();
      });
    }
  }

  function render() {
    applyDocumentState();
    document.getElementById('app').innerHTML = shell();
    wire();
    setReady();
  }

  render();
})();
