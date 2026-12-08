#!/usr/bin/env node
/*
 * Generates 50 synthetic, sanitized, bilingual mail fixtures for the R2 spike.
 *
 * IMPORTANT: these are NOT the 50 real HTML emails from dump/ that R2 requires.
 * They exist only so the rendering harness can be built and exercised before a
 * real, sanitized sample is available. Do not report R2 as passed on this data.
 *
 * The generator runs an allowlist sanitizer at build time and writes
 * src/fixtures.js (a classic script, so the harness works from file:// too).
 */

import { writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import sanitizeHtml from 'sanitize-html';

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, '..');

const OUTPUT = join(root, 'src', 'fixtures.js');

/* ------------------------------------------------------------------ */
/* Deterministic RNG                                                   */
/* ------------------------------------------------------------------ */

function mulberry32(seed) {
  let a = seed >>> 0;
  return function random() {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const rnd = mulberry32(0x20261208);
const pick = (list) => list[Math.floor(rnd() * list.length)];

/* ------------------------------------------------------------------ */
/* A tiny deterministic PNG, used as inline (data:) mail imagery       */
/* ------------------------------------------------------------------ */

function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc ^= byte;
    for (let k = 0; k < 8; k += 1) {
      crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const typeBuffer = Buffer.from(type, 'ascii');
  const body = Buffer.concat([typeBuffer, data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
}

function makePng(width, height, paint) {
  const raw = Buffer.alloc((width * 3 + 1) * height);
  let offset = 0;
  for (let y = 0; y < height; y += 1) {
    raw[offset] = 0;
    offset += 1;
    for (let x = 0; x < width; x += 1) {
      const [r, g, b] = paint(x, y);
      raw[offset] = r;
      raw[offset + 1] = g;
      raw[offset + 2] = b;
      offset += 3;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;
  const png = Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
  return `data:image/png;base64,${png.toString('base64')}`;
}

const chartPng = makePng(360, 100, (x, y) => {
  const wave = Math.round(18 * Math.sin(x / 24) + 14 * Math.sin(y / 14));
  return [37 + ((x * 7) % 60), 105 + wave, 200 - Math.round(y / 2)];
});

const logoPng = makePng(80, 28, (x, y) => {
  const inside = x > 8 && x < 72 && y > 7 && y < 21;
  return inside ? [37, 105, 200] : [237, 244, 252];
});

/* ------------------------------------------------------------------ */
/* Sanitizer (approximation of crates/sanitize, not a substitute)      */
/* ------------------------------------------------------------------ */

const STYLE_VALUE = /^[#a-zA-Z0-9\s.,%()\-+/'"]+$/;
const STYLE_PROPS = [
  'color',
  'background-color',
  'font-weight',
  'font-style',
  'text-decoration',
  'text-align',
  'vertical-align',
  'border',
  'border-top',
  'border-bottom',
  'border-left',
  'border-right',
  'border-collapse',
  'border-color',
  'border-style',
  'border-width',
  'padding',
  'padding-top',
  'padding-bottom',
  'padding-left',
  'padding-right',
  'margin',
  'margin-top',
  'margin-bottom',
  'margin-left',
  'margin-right',
  'width',
  'max-width',
  'height',
  'line-height',
  'font-size',
];

const allowedStyles = Object.fromEntries(
  STYLE_PROPS.map((name) => [name, [STYLE_VALUE]]),
);

function stripRemoteImages(html) {
  let blocked = 0;
  const cleaned = html.replace(/<img\b[^>]*>/gi, (tag) => {
    const src = /\bsrc\s*=\s*["']([^"']+)["']/i.exec(tag)?.[1] ?? '';
    const alt = /\balt\s*=\s*["']([^"']*)["']/i.exec(tag)?.[1] ?? '';
    if (/^https?:/i.test(src)) {
      blocked += 1;
      return `<span style="display:inline-block;padding:8px 12px;border:1px dashed #a2b5be;color:#587381;font-size:12px">Remote image blocked${alt ? `: ${alt}` : ''}</span>`;
    }
    return tag;
  });
  return { html: cleaned, blocked };
}

function sanitize(html) {
  const remote = stripRemoteImages(html);
  const body = sanitizeHtml(remote.html, {
    allowedTags: [
      'p', 'div', 'span', 'br', 'strong', 'b', 'em', 'i', 'u', 's', 'del',
      'ins', 'a', 'ul', 'ol', 'li', 'blockquote', 'h1', 'h2', 'h3', 'h4',
      'table', 'thead', 'tbody', 'tfoot', 'tr', 'td', 'th', 'img', 'hr',
      'pre', 'code', 'sub', 'sup', 'small', 'center', 'bdi', 'dl', 'dt', 'dd',
    ],
    allowedAttributes: {
      a: ['href', 'title', 'dir', 'lang'],
      img: ['src', 'alt', 'width', 'height'],
      td: ['colspan', 'rowspan', 'align', 'valign', 'width', 'bgcolor', 'dir', 'lang'],
      th: ['colspan', 'rowspan', 'align', 'valign', 'width', 'bgcolor', 'dir', 'lang'],
      tr: ['align', 'valign', 'bgcolor', 'dir'],
      table: ['width', 'cellpadding', 'cellspacing', 'border', 'align', 'bgcolor', 'dir'],
      '*': ['dir', 'lang', 'style'],
    },
    allowedSchemes: ['http', 'https', 'mailto', 'data'],
    allowedSchemesByTag: { img: ['data'] },
    allowProtocolRelative: false,
    allowedStyles,
    transformTags: {
      script: () => ({ tagName: 'span', text: '' }),
      style: () => ({ tagName: 'span', text: '' }),
      iframe: () => ({ tagName: 'span', text: '' }),
      form: () => ({ tagName: 'span', text: '' }),
      object: () => ({ tagName: 'span', text: '' }),
      embed: () => ({ tagName: 'span', text: '' }),
    },
  });
  return { html: body, blocked: remote.blocked };
}

const decodeEntities = (text) =>
  text
    .replace(/&nbsp;/g, ' ')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
    .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)));

function previewOf(html) {
  const text = decodeEntities(html.replace(/<[^>]+>/g, ' '))
    .replace(/\s+/g, ' ')
    .trim();
  return text;
}

/* ------------------------------------------------------------------ */
/* Content                                                             */
/* ------------------------------------------------------------------ */

const enSenders = [
  ['Sara Ahmadi', 'sara.ahmadi@example.com'],
  ['Daniel Meyer', 'daniel.meyer@example.com'],
  ['Priya Raman', 'priya.raman@example.com'],
  ['Tom Becker', 'tom.becker@example.com'],
  ['Elena Rossi', 'elena.rossi@example.com'],
  ['Marcus Webb', 'marcus.webb@example.com'],
  ['Nadia Karimi', 'nadia.karimi@example.com'],
  ['Owen Clarke', 'owen.clarke@example.com'],
  ['Leila Haddad', 'leila.haddad@example.com'],
  ['Jonas Berg', 'jonas.berg@example.com'],
];

const faSenders = [
  ['سارا احمدی', 'sara.ahmadi@example.com'],
  ['علیرضا کریمی', 'alireza.karimi@example.com'],
  ['مریم رضایی', 'maryam.rezaei@example.com'],
  ['حسین موسوی', 'hossein.mousavi@example.com'],
  ['نگار شریفی', 'negar.sharifi@example.com'],
  ['امیر توکلی', 'amir.tavakoli@example.com'],
  ['زهرا کاظمی', 'zahra.kazemi@example.com'],
  ['محمد صادقی', 'mohammad.sadeghi@example.com'],
  ['پریسا نوری', 'parisa.nouri@example.com'],
  ['رضا فراهانی', 'reza.farahani@example.com'],
];

const enTopics = [
  {
    subject: 'Budget review for Q4',
    subjectFa: 'بازبینی بودجهٔ سه‌ماههٔ چهارم',
    place: 'Room 4B',
    item: 'the revised budget',
    amount: '$48,250',
    project: 'Atlas',
  },
  {
    subject: 'Deployment window on Thursday',
    subjectFa: 'پنجرهٔ انتشار روز پنجشنبه',
    place: 'Release channel #ops',
    item: 'the deployment checklist',
    amount: '2 hours',
    project: 'Harbor',
  },
  {
    subject: 'Notes from the customer call',
    subjectFa: 'یادداشت‌های تماس با مشتری',
    place: 'Support bridge',
    item: 'the customer notes',
    amount: '14 open items',
    project: 'Beacon',
  },
  {
    subject: 'Access request needs your approval',
    subjectFa: 'درخواست دسترسی به تأیید شما نیاز دارد',
    place: 'Identity portal',
    item: 'the access request',
    amount: '3 roles',
    project: 'Gatehouse',
  },
  {
    subject: 'Design review: reading pane',
    subjectFa: 'بازبینی طراحی: پنجرهٔ خواندن',
    place: 'Studio 2',
    item: 'the reading pane',
    amount: '6 screens',
    project: 'Lumen',
  },
  {
    subject: 'Invoice 2041 and payment terms',
    subjectFa: 'صورت‌حساب ۲۰۴۱ و شرایط پرداخت',
    place: 'Finance queue',
    item: 'invoice 2041',
    amount: '€12,400',
    project: 'Cobalt',
  },
  {
    subject: 'Weekly sync agenda',
    subjectFa: 'دستور جلسهٔ هفتگی',
    place: 'Main hall',
    item: 'the sync agenda',
    amount: '40 minutes',
    project: 'Atlas',
  },
  {
    subject: 'Release checklist before Friday',
    subjectFa: 'چک‌لیست انتشار پیش از جمعه',
    place: 'Build room',
    item: 'the release checklist',
    amount: '11 checks',
    project: 'Harbor',
  },
  {
    subject: 'Travel itinerary and hotel',
    subjectFa: 'برنامهٔ سفر و هتل',
    place: 'Terminal 2',
    item: 'the itinerary',
    amount: '3 nights',
    project: 'Beacon',
  },
  {
    subject: 'Proposal for the new onboarding flow',
    subjectFa: 'پیشنهاد برای جریان آنبوردینگ تازه',
    place: 'Product room',
    item: 'the onboarding proposal',
    amount: '5 steps',
    project: 'Lumen',
  },
];

const faTopics = [
  {
    subject: 'بررسی بودجهٔ سه‌ماههٔ چهارم',
    subjectEn: 'Q4 budget review',
    place: 'اتاق ۴ب',
    item: 'بودجهٔ بازنگری‌شده',
    amount: '۴۸٬۲۵۰ دلار',
    project: 'اطلس',
  },
  {
    subject: 'پنجرهٔ انتشار روز پنجشنبه',
    subjectEn: 'Thursday deployment window',
    place: 'کانال انتشار #ops',
    item: 'چک‌لیست انتشار',
    amount: '۲ ساعت',
    project: 'بندر',
  },
  {
    subject: 'یادداشت‌های تماس با مشتری',
    subjectEn: 'Customer call notes',
    place: 'پل پشتیبانی',
    item: 'یادداشت‌های مشتری',
    amount: '۱۴ مورد باز',
    project: 'فانوس',
  },
  {
    subject: 'درخواست دسترسی به تأیید شما نیاز دارد',
    subjectEn: 'Access request needs approval',
    place: 'سامانهٔ هویت',
    item: 'درخواست دسترسی',
    amount: '۳ نقش',
    project: 'دروازه',
  },
  {
    subject: 'بازبینی طراحی: پنجرهٔ خواندن',
    subjectEn: 'Design review: reading pane',
    place: 'استودیو ۲',
    item: 'پنجرهٔ خواندن',
    amount: '۶ صفحه',
    project: 'روشن',
  },
  {
    subject: 'صورت‌حساب ۲۰۴۱ و شرایط پرداخت',
    subjectEn: 'Invoice 2041 and payment terms',
    place: 'صف مالی',
    item: 'صورت‌حساب ۲۰۴۱',
    amount: '۱۲٬۴۰۰ یورو',
    project: 'کبالت',
  },
  {
    subject: 'دستور جلسهٔ هفتگی',
    subjectEn: 'Weekly sync agenda',
    place: 'سالن اصلی',
    item: 'دستور جلسه',
    amount: '۴۰ دقیقه',
    project: 'اطلس',
  },
  {
    subject: 'چک‌لیست انتشار پیش از جمعه',
    subjectEn: 'Release checklist before Friday',
    place: 'اتاق ساخت',
    item: 'چک‌لیست انتشار',
    amount: '۱۱ بررسی',
    project: 'بندر',
  },
  {
    subject: 'برنامهٔ سفر و هتل',
    subjectEn: 'Travel itinerary and hotel',
    place: 'ترمینال ۲',
    item: 'برنامهٔ سفر',
    amount: '۳ شب',
    project: 'فانوس',
  },
  {
    subject: 'پیشنهاد برای جریان آنبوردینگ تازه',
    subjectEn: 'Onboarding flow proposal',
    place: 'اتاق محصول',
    item: 'پیشنهاد آنبوردینگ',
    amount: '۵ گام',
    project: 'روشن',
  },
];

const enParagraphs = [
  'I went through {item} this morning and left comments in the shared document. The open questions are small, but two of them change the timeline for {project}.',
  'The main risk is the dependency on the reporting job. If it slips by a day, the rest of the plan still holds; if it slips by a week, we should move the review.',
  'Sara suggested we keep the current layout and test the change behind a flag first. That keeps the risk low and gives support something to compare against.',
  'Please send your feedback before Thursday so we can freeze the scope. If something is missing, reply here and I will add it to the list.',
  'Numbers look consistent after the correction. The difference is explained by the currency conversion on line 12, and finance has the receipt.',
  'I have attached the short version and the full data set. The short version is enough for the meeting; the full one is for the record.',
];

const faParagraphs = [
  'امروز صبح {item} را بررسی کردم و یادداشت‌ها را در سند مشترک گذاشتم. پرسش‌های باز کوچک‌اند، اما دو موردشان زمان‌بندی {project} را تغییر می‌دهد.',
  'خطر اصلی وابستگی به کار گزارش‌گیری است. اگر یک روز عقب بیفتد، بقیهٔ برنامه سر جایش می‌ماند؛ اگر یک هفته عقب بیفتد، باید بازبینی را جابه‌جا کنیم.',
  'سارا پیشنهاد داد چیدمان فعلی بماند و تغییر پشت یک پرچم آزمایش شود. این کار ریسک را کم می‌کند و پشتیبانی هم می‌تواند مقایسه کند.',
  'لطفاً بازخوردتان را پیش از پنجشنبه بفرستید تا دامنهٔ کار را قطعی کنیم. اگر چیزی جا افتاده، همین‌جا پاسخ دهید تا به فهرست اضافه کنم.',
  'پس از اصلاح، اعداد سازگارند. اختلاف با تبدیل ارز در سطر ۱۲ توضیح داده می‌شود و رسید در واحد مالی است.',
  'نسخهٔ کوتاه و مجموعهٔ دادهٔ کامل را پیوست کردم. نسخهٔ کوتاه برای جلسه کافی است و نسخهٔ کامل برای بایگانی.',
];

const mixedParagraphs = [
  'Summary in English: the <bdi dir="rtl">گزارش هفتگی</bdi> is ready, and the only blocker is the <code>reporting-worker</code> job.',
  'خلاصه به فارسی: تیم <bdi dir="ltr">Platform</bdi> تغییر را تأیید کرد؛ فقط <bdi dir="ltr">API v2</bdi> باید پیش از انتشار مستند شود.',
  'The word <bdi dir="rtl">هم‌اکنون</bdi> uses a ZWNJ (U+200C) and should keep its shape without stretching the line.',
];

const linkTargets = [
  ['https://example.com/atlas/budget-review', 'Budget review'],
  ['https://example.com/harbor/release-notes', 'Release notes'],
  ['https://example.com/beacon/customer-notes', 'Customer notes'],
];

/* ------------------------------------------------------------------ */
/* Shapes                                                              */
/* ------------------------------------------------------------------ */

function directionOf(text) {
  const stripped = text.replace(/https?:\/\/\S+/g, ' ').replace(/\S+@\S+/g, ' ');
  let rtl = 0;
  let ltr = 0;
  for (const ch of stripped) {
    if (!/\p{L}/u.test(ch)) continue;
    if (/[\u0590-\u05FF\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/u.test(ch)) rtl += 1;
    else ltr += 1;
  }
  return rtl > ltr ? 'rtl' : 'ltr';
}

function paragraphSet(lang, topic, count) {
  const lines = [];
  for (let i = 0; i < count; i += 1) {
    let template;
    if (lang === 'mixed' && i === 1) template = mixedParagraphs[(i + topic.subject.length) % mixedParagraphs.length];
    else if (lang === 'fa') template = faParagraphs[(i + topic.subject.length) % faParagraphs.length];
    else template = enParagraphs[(i + topic.subject.length) % enParagraphs.length];
    const line = template.replaceAll('{item}', topic.item).replaceAll('{project}', topic.project);
    const dirAttr = lang === 'mixed' ? '' : ` dir="${lang === 'fa' ? 'rtl' : 'ltr'}"`;
    lines.push(`<p${dirAttr}>${line}</p>`);
  }
  return lines.join('\n');
}

function greeting(lang, sender) {
  if (lang === 'fa') return '<p dir="rtl">سلام،</p>';
  if (lang === 'mixed') return '<p dir="ltr">Hello <bdi dir="rtl">همکاران</bdi>,</p>';
  return '<p dir="ltr">Hi there,</p>';
}

function signature(lang, sender, address) {
  const name = lang === 'fa' ? sender : sender;
  const dir = lang === 'fa' ? 'rtl' : 'ltr';
  return `<p dir="${dir}"><strong>${name}</strong><br><bdi dir="ltr">${address}</bdi><br><span>Product team · example.com</span></p>`;
}

function letter(ctx) {
  const { lang, topic, sender, address } = ctx;
  return [
    greeting(lang, sender),
    paragraphSet(lang, topic, 3),
    `<p ${lang === 'fa' ? 'dir="rtl"' : 'dir="ltr"'}>${lang === 'fa' ? 'با احترام،' : 'Best regards,'}</p>`,
    signature(lang, sender, address),
  ].join('\n');
}

function thread(ctx) {
  const { lang, topic, sender, address } = ctx;
  const quoteDir = lang === 'fa' ? 'ltr' : 'rtl';
  const quoteText = lang === 'fa'
    ? 'پیش‌نویس قبلی را دیدم. لطفاً بخش دوم را کوتاه‌تر کنید و عدد سطر ۱۲ را دوباره بررسی کنید.'
    : 'I saw the previous draft. Please shorten the second section and check the number on line 12 again.';
  const innerQuote = lang === 'fa'
    ? 'در جلسهٔ دیروز قرار شد نسخهٔ نهایی روز سه‌شنبه آماده شود.'
    : 'In yesterday\'s meeting we agreed the final version is due on Tuesday.';
  return [
    `<p dir="${lang === 'fa' ? 'rtl' : 'ltr'}">${lang === 'fa' ? 'پاسخ کوتاه من زیر نقل‌قول آمده است.' : 'My short reply is above the quoted history.'}</p>`,
    paragraphSet(lang, topic, 2),
    signature(lang, sender, address),
    `<div style="margin-top:24px;padding-top:12px;border-top:1px solid #e4eaec">`,
    `<p dir="ltr">On Mon, 7 Dec 2026 at 16:08, ${sender} &lt;${address}&gt; wrote:</p>`,
    `<blockquote dir="${quoteDir}">`,
    `<p>${quoteText}</p>`,
    `<blockquote dir="${quoteDir === 'rtl' ? 'ltr' : 'rtl'}">`,
    `<p>${innerQuote}</p>`,
    `</blockquote>`,
    `</blockquote>`,
    `</div>`,
  ].join('\n');
}

function newsletter(ctx) {
  const { lang, topic, sender, address } = ctx;
  const dir = lang === 'fa' ? 'rtl' : 'ltr';
  const title = lang === 'fa' ? topic.subject : topic.subject;
  const intro = lang === 'fa'
    ? 'این شماره به تغییرات محصول، زمان‌بندی انتشار و چند نکتهٔ کوتاه از تیم اختصاص دارد.'
    : 'This issue covers product changes, the release schedule, and a few short notes from the team.';
  const cta = lang === 'fa' ? 'خواندن گزارش کامل' : 'Read the full report';
  const remoteImage = rnd() < 0.35;
  const logo = remoteImage
    ? '<img src="https://images.example.com/logo.png" alt="Example logo" width="120" height="40">'
    : `<img src="${logoPng}" alt="Example logo" width="120" height="40">`;
  return `
<center dir="${dir}">
<table cellpadding="0" cellspacing="0" border="0" dir="${dir}" style="width:600px;max-width:100%;background-color:#ffffff;border:1px solid #e4eaec;border-collapse:collapse">
  <tr><td style="padding:20px 24px;border-bottom:3px solid #2569c8">${logo}</td></tr>
  <tr><td style="padding:24px 24px 8px">
    <h1 dir="${dir}" style="margin:0 0 12px;font-size:24px;line-height:32px;color:#253035">${title}</h1>
    <p dir="${dir}" style="margin:0;color:#587381;font-size:15px;line-height:24px">${intro}</p>
  </td></tr>
  <tr><td style="padding:16px 24px"><img src="${chartPng}" alt="Quarterly trend" width="552" style="width:100%;max-width:552px;height:auto;border:0"></td></tr>
  <tr><td style="padding:8px 24px 16px">
    <table width="100%" cellpadding="0" cellspacing="0" border="0"><tr>
      <td width="50%" valign="top" style="padding:0 12px 0 0">
        <h2 dir="${dir}" style="margin:0 0 8px;font-size:17px;line-height:24px;color:#253035">${lang === 'fa' ? 'چه چیزی تغییر کرد' : 'What changed'}</h2>
        <ul dir="${dir}" style="margin:0;padding-left:18px;color:#253035;font-size:14px;line-height:22px">
          <li>${lang === 'fa' ? 'نمای خواندن تازه با پشتیبانی راست‌به‌چپ' : 'A new reading pane with RTL support'}</li>
          <li>${lang === 'fa' ? 'جست‌وجوی سریع‌تر در پوشه‌های بزرگ' : 'Faster search across large folders'}</li>
          <li>${lang === 'fa' ? 'یادآور جلسه با منطقهٔ زمانی' : 'Meeting reminders with time zones'}</li>
        </ul>
      </td>
      <td width="50%" valign="top" style="padding:0 0 0 12px">
        <h2 dir="${dir}" style="margin:0 0 8px;font-size:17px;line-height:24px;color:#253035">${lang === 'fa' ? 'زمان‌بندی' : 'Schedule'}</h2>
        <p dir="${dir}" style="margin:0;color:#253035;font-size:14px;line-height:22px">${lang === 'fa' ? 'انتشار: پنجشنبه، ساعت ۲۲:۰۰' : 'Release: Thursday, 22:00'}<br>${lang === 'fa' ? 'بازبینی: یکشنبه' : 'Review: Sunday'}<br>${lang === 'fa' ? 'مالک: تیم پلتفرم' : 'Owner: Platform team'}</p>
      </td>
    </tr></table>
  </td></tr>
  <tr><td align="center" style="padding:8px 24px 28px">
    <table cellpadding="0" cellspacing="0" border="0"><tr><td align="center" bgcolor="#2569c8" style="border-radius:8px">
      <a href="https://example.com/${topic.project.toLowerCase()}/report" style="display:inline-block;padding:10px 20px;color:#ffffff;font-weight:700;text-decoration:none;font-size:14px">${cta}</a>
    </td></tr></table>
  </td></tr>
  <tr><td style="padding:16px 24px;border-top:1px solid #e4eaec;color:#587381;font-size:12px;line-height:18px" dir="${dir}">
    ${lang === 'fa' ? 'این پیام برای اعضای تیم فرستاده شده است.' : 'You are receiving this because you are on the team list.'}<br>
    <span dir="ltr">${sender} · ${address}</span>
  </td></tr>
</table>
</center>`;
}

function report(ctx) {
  const { lang, topic, sender, address } = ctx;
  const dir = lang === 'fa' ? 'rtl' : 'ltr';
  const fa = lang === 'fa';
  const rows = [
    [fa ? 'زیرساخت' : 'Infrastructure', fa ? '۱۲٬۴۰۰' : '12,400', fa ? '۱۸٪' : '18%', fa ? 'در محدوده' : 'On track'],
    [fa ? 'پشتیبانی' : 'Support', fa ? '۸٬۹۵۰' : '8,950', fa ? '۱۲٪' : '12%', fa ? 'در محدوده' : 'On track'],
    [fa ? 'طراحی' : 'Design', fa ? '۶٬۳۰۰' : '6,300', fa ? '۹٪' : '9%', fa ? 'نیازمند بررسی' : 'Needs review'],
    [fa ? 'آموزش' : 'Training', fa ? '۲٬۱۰۰' : '2,100', fa ? '۳٪' : '3%', fa ? 'در محدوده' : 'On track'],
  ];
  const bodyRows = rows.map((row) => `<tr>${row.map((cell, index) => `<td dir="${dir}" style="padding:8px 10px;border-bottom:1px solid #e4eaec;${index === 3 ? 'color:#00775b' : ''}">${cell}</td>`).join('')}</tr>`).join('');
  return `
<h2 dir="${dir}" style="margin:0 0 12px;font-size:20px;line-height:28px;color:#253035">${topic.subject}</h2>
<p dir="${dir}" style="margin:0 0 16px;color:#587381">${fa ? 'جدول زیر خلاصهٔ هزینه‌ها تا پایان هفتهٔ گذشته است.' : 'The table below summarizes spend through the end of last week.'}</p>
<table width="100%" cellpadding="0" cellspacing="0" border="0" dir="${dir}" style="border-collapse:collapse;font-size:14px;line-height:20px;color:#253035">
  <thead><tr style="background-color:#f2f5f6">
    <th align="${fa ? 'right' : 'left'}" style="padding:8px 10px;border-bottom:2px solid #e4eaec">${fa ? 'دسته' : 'Category'}</th>
    <th align="${fa ? 'right' : 'left'}" style="padding:8px 10px;border-bottom:2px solid #e4eaec">${fa ? 'مبلغ' : 'Amount'}</th>
    <th align="${fa ? 'right' : 'left'}" style="padding:8px 10px;border-bottom:2px solid #e4eaec">${fa ? 'سهم' : 'Share'}</th>
    <th align="${fa ? 'right' : 'left'}" style="padding:8px 10px;border-bottom:2px solid #e4eaec">${fa ? 'وضعیت' : 'Status'}</th>
  </tr></thead>
  <tbody>${bodyRows}</tbody>
</table>
<p dir="${dir}" style="margin:16px 0 0;color:#253035"><b>${fa ? 'جمع کل:' : 'Total:'}</b> <span style="font-variant-numeric:tabular-nums">${fa ? '۲۹٬۷۵۰' : '29,750'}</span> ${fa ? 'دلار' : 'USD'}</p>
<p dir="${dir}" style="margin:20px 0 0"><a href="https://example.com/${topic.project.toLowerCase()}/ledger">${fa ? 'سند کامل در سامانهٔ مالی' : 'Full ledger in the finance system'}</a></p>
${signature(lang, sender, address)}`;
}

function technical(ctx) {
  const { lang, topic, sender, address } = ctx;
  const dir = lang === 'fa' ? 'rtl' : 'ltr';
  const fa = lang === 'fa';
  return `
<h2 dir="${dir}" style="margin:0 0 8px;font-size:20px;line-height:28px;color:#253035">${topic.subject}</h2>
<p dir="${dir}" style="margin:0 0 12px;color:#253035">${fa ? 'پس از ادغام تغییر، این مراحل را روی محیط آزمایشی اجرا کنید.' : 'After the change is merged, run these steps against the staging environment.'}</p>
<ol dir="${dir}" style="margin:0 0 16px;padding-left:20px;color:#253035;line-height:24px">
  <li>${fa ? 'مهاجرت پایگاه داده را اجرا کنید.' : 'Run the database migration.'}</li>
  <li>${fa ? 'سرویس گزارش‌گیری را دوباره راه‌اندازی کنید.' : 'Restart the reporting service.'}</li>
  <li>${fa ? 'صفحهٔ سلامت را بررسی کنید.' : 'Check the health endpoint.'}</li>
</ol>
<pre dir="ltr" style="margin:0 0 16px;padding:12px;background-color:#f2f5f6;border:1px solid #e4eaec;border-radius:8px;overflow-x:auto"><code>curl -sS https://staging.example.com/health | jq .
{
  "status": "ok",
  "queue": 0,
  "version": "2026.12.8"
}</code></pre>
<p dir="${dir}" style="margin:0 0 12px;color:#253035">${fa ? 'اگر مقدار صف بیشتر از ۱۰۰ ماند، انتشار را متوقف کنید و به کانال عملیات اطلاع دهید.' : 'If the queue stays above 100, stop the release and notify the operations channel.'}</p>
<p dir="${dir}" style="margin:0 0 16px">${fa ? 'پیوندها:' : 'Links:'} <a href="https://example.com/${topic.project.toLowerCase()}/runbook">${fa ? 'راهنمای عملیات' : 'Runbook'}</a> · <a href="https://example.com/status">${fa ? 'وضعیت سرویس' : 'Status page'}</a></p>
<p dir="ltr" style="margin:0 0 8px;color:#587381;font-size:12px;word-break:break-all">Long identifier: spike-2026-12-08-${'a1b2c3d4'.repeat(6)}</p>
${signature(lang, sender, address)}`;
}

const shapes = [
  { name: 'letter', render: letter, mode: 'adaptive' },
  { name: 'thread', render: thread, mode: 'adaptive' },
  { name: 'newsletter', render: newsletter, mode: 'paper' },
  { name: 'report', render: report, mode: 'paper' },
  { name: 'technical', render: technical, mode: 'paper' },
];

/* ------------------------------------------------------------------ */
/* Build 50 fixtures                                                   */
/* ------------------------------------------------------------------ */

function makeEmail(index) {
  const shape = shapes[Math.floor(index / 10) % shapes.length];
  const slot = index % 10;
  const lang = slot % 5 === 4 ? (index % 2 === 0 ? 'mixed' : 'mixed') : slot % 2 === 0 ? 'fa' : 'en';
  const isFa = lang === 'fa';
  const isMixed = lang === 'mixed';
  const enTopic = enTopics[slot];
  const faTopic = faTopics[slot];
  const topic = isFa ? faTopic : enTopic;
  const [sender, address] = isFa ? faSenders[slot] : enSenders[slot];
  const altSender = isMixed ? faSenders[(slot + 3) % 10] : null;
  const subject = isMixed
    ? (index % 4 === 0 ? `${faTopic.subject} — ${enTopic.subject}` : `${enTopic.subject} / ${faTopic.subject}`)
    : topic.subject;
  const bodyLang = isFa ? 'fa' : isMixed ? 'mixed' : 'en';
  const raw = shape.render({
    lang: bodyLang,
    topic: { ...topic, subject },
    sender: isMixed ? enSenders[slot][0] : sender,
    address: isMixed ? enSenders[slot][1] : address,
  });
  const { html, blocked } = sanitize(raw);
  const date = new Date(Date.UTC(2026, 11, 8, 7, 12) - index * 3_723_000 - (index % 7) * 61_000);
  const dir = isFa ? 'rtl' : isMixed ? directionOf(subject) : 'ltr';
  const mode = shape.mode;
  const category = ['blue', 'green', 'orange', 'purple', 'teal', 'gray'][index % 6];
  const attachments = [];
  if (shape.name === 'report' || shape.name === 'newsletter') {
    attachments.push({ name: isFa ? 'گزارش-هفتگی.pdf' : 'weekly-report.pdf', size: '248 KB', type: 'pdf' });
  }
  if (index % 7 === 0) attachments.push({ name: 'budget-2026.xlsx', size: '1.2 MB', type: 'sheet' });
  if (index % 9 === 0) attachments.push({ name: isFa ? 'تصویر-جلسه.png' : 'meeting-notes.png', size: '820 KB', type: 'image' });
  const aiSummary = {
    en: [
      `${sender} shares ${topic.item} for ${topic.project}.`,
      blocked > 0 ? 'One remote image was blocked by policy.' : 'The message is self-contained; no remote content.',
      'Action: reply before Thursday with feedback or approval.',
    ],
    fa: [
      `${sender} ${topic.item} را برای ${topic.project} فرستاده است.`,
      blocked > 0 ? 'یک تصویر راه‌دور توسط سیاست مسدود شد.' : 'پیام خودبسنده است؛ محتوای راه‌دور ندارد.',
      'اقدام: پیش از پنجشنبه بازخورد یا تأیید را بفرستید.',
    ],
  };
  const recipients = isFa
    ? ['من', 'تیم محصول', 'پشتیبانی']
    : ['me', 'Product team', 'Support'];
  return {
    id: `e${String(index + 1).padStart(2, '0')}`,
    index,
    shape: shape.name,
    lang: isMixed ? 'mixed' : bodyLang,
    subject,
    subjectDir: dir,
    fromName: isMixed ? enSenders[slot][0] : sender,
    fromAddress: isMixed ? enSenders[slot][1] : address,
    altName: altSender?.[0] ?? null,
    to: recipients,
    date: date.toISOString(),
    preview: previewOf(html).slice(0, 180),
    bodyHtml: html,
    bodyDir: isFa ? 'rtl' : isMixed ? 'auto' : 'ltr',
    mode,
    blockedRemote: blocked,
    unread: index % 4 === 0 || index < 3,
    flagged: index % 11 === 1,
    attachments,
    category,
    external: index % 3 === 1,
    aiSummary,
    sanitizedAt: 'build',
    synthetic: true,
  };
}

const emails = Array.from({ length: 50 }, (_, index) => makeEmail(index));

/* ------------------------------------------------------------------ */
/* Emit                                                               */
/* ------------------------------------------------------------------ */

const banner = `/* AUTO-GENERATED by scripts/generate-fixtures.mjs.
 * 50 SYNTHETIC sanitized bilingual mail fixtures. These are placeholders for
 * the real dump/ sample that PLAN-platform R2 requires. Do not treat a render
 * of this file as R2 evidence for real mail. Regenerate with: npm run fixtures
 */
`;

const output = `${banner}window.__SPIKE_EMAILS__ = ${JSON.stringify(emails, null, 2)};\n`;
writeFileSync(OUTPUT, output, 'utf8');

const manifest = {
  synthetic: true,
  note: 'Synthetic fixtures only. R2 requires 50 real sanitized emails from dump/.',
  emails: emails.map((email) => ({
    id: email.id,
    lang: email.lang,
    shape: email.shape,
    mode: email.mode,
    subject: email.subject,
    blockedRemote: email.blockedRemote,
  })),
};
writeFileSync(join(root, 'src', 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`, 'utf8');


const stats = {
  total: emails.length,
  byLang: emails.reduce((acc, email) => {
    acc[email.lang] = (acc[email.lang] ?? 0) + 1;
    return acc;
  }, {}),
  paper: emails.filter((email) => email.mode === 'paper').length,
  withBlockedRemote: emails.filter((email) => email.blockedRemote > 0).length,
  withAttachments: emails.filter((email) => email.attachments.length > 0).length,
};
console.log(`Wrote ${OUTPUT}`);
console.log(JSON.stringify(stats, null, 2));
