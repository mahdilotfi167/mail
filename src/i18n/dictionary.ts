/**
 * UI dictionary.
 *
 * English source strings are the keys. A missing Persian entry falls back to
 * English, never to a blank. Mail, tool output, model replies and user text are
 * never passed through this dictionary.
 *
 * Glossary: Inbox صندوق ورودی · Sent ارسال‌شده‌ها · Drafts پیش‌نویس‌ها ·
 * Deleted حذف‌شده‌ها · Junk هرزنامه · Archive بایگانی · Reply پاسخ ·
 * Reply all پاسخ به همه · Forward ارسال مجدد · Attachment پیوست ·
 * Calendar تقویم · Meeting جلسه · Unread خوانده‌نشده · Flag پرچم ·
 * Category دسته‌بندی
 */
export const fa: Record<string, string> = {
  "Use OpenAI Codex": "استفاده از OpenAI Codex",
  "Switch to your authorized Codex account to continue.": "برای ادامه، به حساب مجاز Codex خود بروید.",
  "Enter an exact model ID to continue.": "برای ادامه، شناسهٔ دقیق مدل را وارد کنید.",
  "Switch provider": "تغییر ارائه‌دهنده",
  "Start a new chat if you do not want your previous messages sent to a different provider.": "اگر نمی‌خواهید پیام‌های قبلی به ارائه‌دهندهٔ دیگری ارسال شوند، گفت‌وگوی تازه‌ای آغاز کنید.",
  "Could not save or load local data. Try again.": "ذخیره یا بارگیری داده‌های محلی ممکن نشد. دوباره تلاش کنید.",
  "Could not switch providers. Try again when the current request has finished.": "تغییر ارائه‌دهنده ممکن نشد. پس از پایان درخواست جاری دوباره تلاش کنید.",
  "Set a global voice and choose how dates and numbers look.": "لحن کلی و شیوهٔ نمایش تاریخ‌ها و اعداد را تعیین کنید.",
  "Review what is sent to providers and what stays on this device.": "ببینید چه چیزهایی برای ارائه‌دهندگان ارسال می‌شود و چه چیزهایی روی این دستگاه می‌ماند.",
  "Connect a provider to continue this conversation.": "برای ادامهٔ این گفت‌وگو یک ارائه‌دهنده متصل کنید.",
  "Message the assistant…": "به دستیار پیام بدهید…",
  "The assistant is replying.": "دستیار در حال پاسخ دادن است.",
  "Connect a provider and choose a model to start chatting.": "برای شروع گفت‌وگو یک ارائه‌دهنده متصل و یک مدل انتخاب کنید.",
  "Mailbox integration is not available in this build.": "اتصال به صندوق پستی در این نسخه در دسترس نیست.",
  "Model limit unknown": "محدودیت مدل نامشخص است",
  "Context is estimated. Usage and cost are shown only when the provider reports them.": "زمینهٔ گفت‌وگو تخمینی است. مصرف و هزینه فقط وقتی نمایش داده می‌شوند که ارائه‌دهنده آن‌ها را گزارش کند.",
  "Reported tokens in this thread: {count}": "توکن‌های گزارش‌شده در این گفت‌وگو: {count}",
  "Reported cost in this thread: {cost}": "هزینهٔ گزارش‌شده در این گفت‌وگو: {cost}",
  "How can I help?": "چطور می‌توانم کمک کنم؟",
  "Ask a question, draft a reply, or paste text to summarize or translate.": "سؤالی بپرسید، پاسخی بنویسید یا متنی را برای خلاصه‌سازی یا ترجمه وارد کنید.",
  "Draft a professional email": "یک ایمیل حرفه‌ای بنویس",
  "Help me write a reply": "در نوشتن پاسخ کمکم کن",
  "Summarize text I provide": "متنی را که می‌فرستم خلاصه کن",
  "Translate text I provide": "متنی را که می‌فرستم ترجمه کن",
  "Tool chaining is not available in this build.": "اجرای زنجیره‌ای ابزارها در این نسخه در دسترس نیست.",
  "Only chat requests and connection tests send prompts to your provider.": "فقط درخواست‌های گفت‌وگو و آزمایش اتصال، متن درخواست را به ارائه‌دهنده می‌فرستند.",
  "When you send a message, the current conversation and your assistant instructions go to the selected provider. This build does not access your mailbox.": "وقتی پیامی می‌فرستید، گفت‌وگوی جاری و دستورهای دستیار به ارائه‌دهندهٔ انتخاب‌شده ارسال می‌شوند. این نسخه به صندوق پستی شما دسترسی ندارد.",
  "Use HTTPS remotely or loopback HTTP locally. Do not include credentials, a query, or a fragment in the URL.": "برای سرور راه دور از HTTPS و برای سرور محلی از HTTP روی نشانی حلقهٔ محلی استفاده کنید. در نشانی، اطلاعات ورود، پارامتر پرس‌وجو یا قطعه قرار ندهید.",
  "Wait for the current AI request to finish.": "صبر کنید تا درخواست جاری هوش مصنوعی تمام شود.",
  "Provider disconnected. Chat history is untouched. Review Chrome’s extension site access to remove the remaining permission.": "ارائه‌دهنده قطع شد و تاریخچهٔ گفت‌وگو باقی ماند. برای حذف مجوز باقی‌مانده، دسترسی افزونه به سایت‌ها را در Chrome بررسی کنید.",
  "Saved key · leave blank to keep it": "کلید ذخیره شده است؛ برای حفظ آن این فیلد را خالی بگذارید",
  "Keep saved API key": "حفظ کلید API ذخیره‌شده",
  "Remove saved API key": "حذف کلید API ذخیره‌شده",
  "Site access required": "دسترسی به سایت لازم است",
  "Allow provider site access to continue.": "برای ادامه، دسترسی به سایت ارائه‌دهنده را مجاز کنید.",
  "The provider rejected your credentials. Check your API key or sign in again.": "ارائه‌دهنده اطلاعات ورود را رد کرد. کلید API را بررسی کنید یا دوباره وارد شوید.",
  "Your Codex session has ended. Authorize with OpenAI again.": "نشست Codex پایان یافته است. دوباره با OpenAI مجوز بگیرید.",
  "Could not start device sign-in. Enable it in your ChatGPT account or workspace settings, then try again.": "ورود با کد دستگاه آغاز نشد. آن را در تنظیمات حساب ChatGPT یا فضای کاری فعال کنید و دوباره تلاش کنید.",
  "OpenAI authorization was denied. Start again.": "مجوز OpenAI رد شد. دوباره شروع کنید.",
  "Could not finish OpenAI authorization. Start again.": "دریافت مجوز OpenAI تکمیل نشد. دوباره شروع کنید.",
  "Codex could not serve this request. The backend may have changed, or your plan may not include this model.": "Codex نتوانست به این درخواست پاسخ دهد. شاید سرویس تغییر کرده باشد یا این مدل در طرح شما نباشد.",
  "OpenAI did not list any Codex models. Retry model discovery or enter a model ID available to your account.": "OpenAI هیچ مدل Codex فهرست نکرد. دوباره مدل‌ها را بارگیری کنید یا شناسهٔ مدلی را وارد کنید که در حسابتان در دسترس است.",
  "OpenRouter sign-in did not complete. Try again or paste an API key.": "ورود به OpenRouter کامل نشد. دوباره تلاش کنید یا کلید API را وارد کنید.",
  "The provider reported a rate or usage limit. Check your allowance and try again.": "ارائه‌دهنده محدودیت تعداد یا میزان مصرف را گزارش کرد. سهمیه را بررسی کنید و دوباره تلاش کنید.",
  "Could not reach the provider. Check the endpoint, your network, and site access.": "ارتباط با ارائه‌دهنده برقرار نشد. نشانی، شبکه و دسترسی به سایت را بررسی کنید.",
  "The provider returned an unsupported response. Check the endpoint and model ID.": "پاسخ ارائه‌دهنده پشتیبانی نمی‌شود. نشانی و شناسهٔ مدل را بررسی کنید.",
  "Could not load models. You can still enter an exact model ID.": "بارگیری مدل‌ها ممکن نشد. همچنان می‌توانید شناسهٔ دقیق مدل را وارد کنید.",
  "The provider took too long to respond. Try again.": "پاسخ ارائه‌دهنده بیش از حد طول کشید. دوباره تلاش کنید.",
  "The provider response exceeded the size limit.": "اندازهٔ پاسخ ارائه‌دهنده از حد مجاز بیشتر بود.",
  "The model did not return a reply. Try again or choose another model.": "مدل پاسخی نداد. دوباره تلاش کنید یا مدل دیگری برگزینید.",
  "The model answered but did not call the test tool. Plain chat is available; choose a different model for tools.": "مدل پاسخ داد اما ابزار آزمایشی را فراخوانی نکرد. گفت‌وگوی ساده ممکن است؛ برای ابزارها مدل دیگری انتخاب کنید.",
  // Shared chrome
  "AI Mail Agent": "دستیار هوشمند ایمیل",
  "Mail assistant": "دستیار ایمیل",
  Settings: "تنظیمات",
  Close: "بستن",
  Cancel: "انصراف",
  Save: "ذخیره",
  Saved: "ذخیره شد",
  "Saving…": "در حال ذخیره…",
  "Working…": "در حال انجام…",
  Copy: "کپی",
  Copied: "کپی شد",
  Retry: "تلاش دوباره",
  Edit: "ویرایش",
  Approve: "تأیید",
  Deny: "رد",
  Delete: "حذف",
  Manage: "مدیریت",
  "Open settings": "باز کردن تنظیمات",
  "Learn more": "بیشتر بدانید",
  Today: "امروز",
  Yesterday: "دیروز",
  "Previous 7 days": "۷ روز گذشته",
  Older: "قدیمی‌تر",
  System: "سیستم",
  Light: "روشن",
  Dark: "تیره",
  English: "انگلیسی",
  Persian: "فارسی",
  "Interface language": "زبان برنامه",
  Theme: "پوسته",
  "Follow system": "هماهنگ با سیستم",
  On: "روشن",
  Off: "خاموش",
  Show: "نمایش",
  Hide: "پنهان کردن",
  "Loading…": "در حال بارگذاری…",
  "Tool calls supported": "از فراخوانی ابزار پشتیبانی می‌کند",
  "No tool calling": "فراخوانی ابزار ندارد",
  "Context window": "پنجرهٔ زمینه",
  "Something went wrong. Try again.": "مشکلی پیش آمد. دوباره تلاش کنید.",
  Required: "الزامی",
  "This field is required.": "این فیلد الزامی است.",

  // Side panel header and navigation
  History: "تاریخچه",
  "New chat": "گفتگوی جدید",
  "Chat history": "تاریخچهٔ گفتگو",
  "Search conversations…": "جست‌وجوی گفتگوها…",
  "No matching conversations.": "گفتگوی مطابقی یافت نشد.",
  "Try a different word or clear the search.": "واژهٔ دیگری را امتحان کنید یا جست‌وجو را پاک کنید.",
  "No conversations yet": "هنوز گفتگویی ندارید",
  "Start a new chat to see it here.": "برای دیدن آن، گفتگوی جدیدی آغاز کنید.",
  "Delete chat": "حذف گفتگو",
  "OWA connected": "OWA متصل است",
  "Session expired": "نشست منقضی شده",
  "OWA not found": "OWA پیدا نشد",
  "Checking OWA…": "در حال بررسی OWA…",
  "Mailbox session is active.": "نشست صندوق پستی فعال است.",
  "Sign in to OWA to reconnect.": "برای اتصال دوباره وارد OWA شوید.",
  "Open OWA": "باز کردن OWA",
  Model: "مدل",
  "Change model": "تغییر مدل",
  "Manage providers": "مدیریت ارائه‌دهنده‌ها",
  "Connect your AI": "هوش مصنوعی خود را متصل کنید",
  "Choose a provider to start using the assistant. Setup takes about a minute.":
    "برای شروع استفاده از دستیار، یک ارائه‌دهنده انتخاب کنید. راه‌اندازی حدود یک دقیقه طول می‌کشد.",
  "Choose a provider so the assistant can read your mailbox. Setup takes about a minute.":
    "برای اینکه دستیار صندوق پستی شما را بخواند، یک ارائه‌دهنده انتخاب کنید. راه‌اندازی حدود یک دقیقه طول می‌کشد.",
  "Your mailbox session stays in your browser.":
    "نشست صندوق پستی شما در مرورگرتان می‌ماند.",
  "OpenAI Codex subscription": "اشتراک OpenAI Codex",
  "Authorize your ChatGPT account to use its Codex access. No API key.":
    "حساب ChatGPT خود را برای استفاده از دسترسی Codex مجاز کنید. بدون کلید API.",
  OpenRouter: "OpenRouter",
  "Choose from OpenRouter's model catalog using your own API key.":
    "با کلید API خودتان از فهرست مدل‌های OpenRouter انتخاب کنید.",
  "Custom OpenAI-compatible": "سازگار با OpenAI (سفارشی)",
  "Connect a hosted API, local model server, or your own gateway.":
    "یک API میزبانی‌شده، سرور مدل محلی یا درگاه خودتان را متصل کنید.",
  "Set up your AI to chat": "برای گفتگو هوش مصنوعی خود را تنظیم کنید",
  "Connect a provider so the assistant can read your mailbox.":
    "یک ارائه‌دهنده متصل کنید تا دستیار بتواند صندوق پستی شما را بخواند.",
  "Connect provider": "اتصال ارائه‌دهنده",
  "Provider": "ارائه‌دهنده",
  Disconnected: "قطع‌شده",

  // Empty state and composer
  "How can I help with your mail?": "چطور می‌توانم در ایمیل‌هایتان کمک کنم؟",
  "Ask about unread mail, find a message, or draft a reply. I can read your mailbox and prepare actions for you to approve.":
    "دربارهٔ ایمیل‌های خوانده‌نشده بپرسید، پیامی را پیدا کنید یا پیش‌نویس پاسخ بسازید. می‌توانم صندوق پستی را بخوانم و کارها را برای تأیید شما آماده کنم.",
  "Summarize unread": "خلاصهٔ خوانده‌نشده‌ها",
  "What needs my reply?": "به کدام‌ها باید پاسخ بدهم؟",
  "Draft a reply to the open email": "پاسخ به ایمیل باز",
  "What's on my calendar today?": "برنامهٔ امروز من چیست؟",
  "Summarize in Persian": "خلاصه به فارسی",
  "Summarize in English": "خلاصه به انگلیسی",
  "Translate this email": "ترجمهٔ این ایمیل",
  "Ask about your mail…": "دربارهٔ ایمیل‌هایتان بپرسید…",
  "Enter to send · Shift+Enter for a new line":
    "برای ارسال Enter و برای خط جدید Shift+Enter را بزنید",
  "Attach current email": "پیوست ایمیل باز",
  "Current email": "ایمیل باز",
  "Current email attached as context": "ایمیل باز به‌عنوان زمینه پیوست شده است",
  "Remove current email from context": "حذف ایمیل باز از زمینه",
  "Stop generating": "توقف تولید پاسخ",
  Send: "ارسال",
  "Thinking…": "در حال فکر کردن…",
  Reasoning: "استدلال",
  "Thought for {seconds}s": "‏{seconds} ثانیه فکر کرد",
  "Show reasoning": "نمایش استدلال",
  "Hide reasoning": "پنهان کردن استدلال",
  "Searched {folder} for “{query}”": "جست‌وجو در {folder} برای «{query}»",
  "Reading conversation…": "در حال خواندن گفتگو…",
  "Read conversation": "خواندن گفتگو",
  "Checking calendar…": "در حال بررسی تقویم…",
  results: "نتیجه",
  messages: "پیام",
  events: "رویداد",
  "Approval needed": "نیاز به تأیید",
  "Nothing changes until you approve.": "تا زمانی که تأیید نکنید، تغییری اعمال نمی‌شود.",
  "The assistant wants to {action}.": "دستیار می‌خواهد {action}.",
  "Approve action": "تأیید کار",
  "Denied by you": "توسط شما رد شد",
  "Approved by you": "توسط شما تأیید شد",
  "Action approved": "کار تأیید شد",
  "Action denied": "کار رد شد",
  Context: "زمینه",
  "{percent}% of the context window": "{percent}٪ از پنجرهٔ زمینه",
  "About {count} tokens": "حدود {count} توکن",
  "Open in OWA": "باز کردن در OWA",
  "From {sender}": "از {sender}",
  "Attachments: {count}": "پیوست‌ها: {count}",
  "Mail reference": "مرجع ایمیل",
  "Copy response": "کپی پاسخ",
  "Response copied": "پاسخ کپی شد",
  "Regenerate response": "تولید دوبارهٔ پاسخ",
  "Opening in OWA…": "در حال باز کردن در OWA…",
  "Approval recorded": "تأیید ثبت شد",
  "Denial recorded": "رد ثبت شد",

  // Tool activity details
  Input: "ورودی",
  Output: "خروجی",
  "Show details": "نمایش جزئیات",
  "Hide details": "پنهان کردن جزئیات",
  "Tool activity": "فعالیت ابزار",
  running: "در حال اجرا",
  completed: "کامل شد",
  error: "خطا",

  // Options shell
  Overview: "نمای کلی",
  Providers: "ارائه‌دهنده‌ها",
  Agent: "دستیار",
  "Data & privacy": "داده و حریم خصوصی",
  "Connect your AI, tune the assistant, and review what leaves your browser.":
    "هوش مصنوعی خود را متصل کنید، دستیار را تنظیم کنید و ببینید چه چیزی از مرورگرتان خارج می‌شود.",
  "AI provider": "ارائه‌دهندهٔ هوش مصنوعی",
  "Mailbox connection": "اتصال صندوق پستی",
  "Connected to {host}": "متصل به {host}",
  "Session active": "نشست فعال",
  "Not found": "پیدا نشد",
  "Server version {version}": "نسخهٔ سرور {version}",
  "Check connection": "بررسی اتصال",
  "Checking…": "در حال بررسی…",
  "Last checked {time}": "آخرین بررسی: {time}",
  "Your AI, your choice.": "هوش مصنوعی شما، به انتخاب شما.",
  "Choose one provider for the assistant. Each provider keeps its own credentials, model, and session.":
    "برای دستیار یک ارائه‌دهنده انتخاب کنید. هر ارائه‌دهنده کلید، مدل و نشست خودش را نگه می‌دارد.",
  "Provider setup": "راه‌اندازی ارائه‌دهنده",
  "OpenAI authorization": "مجوز OpenAI",
  "API key · hosted models": "کلید API · مدل‌های میزبانی‌شده",
  "Custom endpoint · optional API key":
    "نقطهٔ پایانی سفارشی · کلید API اختیاری",
  "Not connected": "متصل نیست",
  "Awaiting approval": "در انتظار تأیید",
  Authorized: "مجاز",
  Configured: "تنظیم‌شده",
  Error: "خطا",
  "Use your OpenRouter key and the exact model ID from its catalog.":
    "از کلید OpenRouter و شناسهٔ دقیق مدل از فهرست آن استفاده کنید.",
  "Approve access on OpenAI's website. We use the Codex device-code sign-in flow.":
    "دسترسی را در وب‌گاه OpenAI تأیید کنید. ما از ورود با کد دستگاه Codex استفاده می‌کنیم.",
  "Connect any provider that supports OpenAI-compatible Chat Completions.":
    "هر ارائه‌دهنده‌ای که با Chat Completions سازگار است را متصل کنید.",
  "Sign in with OpenRouter": "ورود با OpenRouter",
  "or connect with a key": "یا با کلید متصل شوید",
  "API key": "کلید API",
  "API key (optional)": "کلید API (اختیاری)",
  Optional: "اختیاری",
  "Stored locally in this extension, never included in exports.":
    "به‌صورت محلی در این افزونه ذخیره می‌شود و هرگز در خروجی‌ها قرار نمی‌گیرد.",
  "Provider base URL": "نشانی پایهٔ ارائه‌دهنده",
  "Include the API prefix, such as /v1. We add /chat/completions.":
    "پیشوند API مانند ‎/v1‎ را وارد کنید. ما ‎/chat/completions‎ را اضافه می‌کنیم.",
  "Load models": "بارگذاری مدل‌ها",
  "Refresh models": "به‌روزرسانی مدل‌ها",
  "Retry models": "تلاش دوباره برای مدل‌ها",
  "Loading models…": "در حال بارگذاری مدل‌ها…",
  "{count} models loaded.": "{count} مدل بارگذاری شد.",
  "Load models to allow provider site access. Your settings are not saved by this action.":
    "برای اجازهٔ دسترسی به سایت ارائه‌دهنده، مدل‌ها را بارگذاری کنید. تنظیمات شما با این کار ذخیره نمی‌شود.",
  "Authorize with OpenAI to load your subscription's models.":
    "برای بارگذاری مدل‌های اشتراک خود، با OpenAI مجوز بگیرید.",
  "Enter and save a base URL before loading models.":
    "پیش از بارگذاری مدل‌ها، نشانی پایه را وارد و ذخیره کنید.",
  "Keep typing to narrow the list.": "برای محدودتر شدن فهرست، به تایپ ادامه دهید.",
  "Current selection · not in the loaded catalog":
    "انتخاب فعلی · در فهرست بارگذاری‌شده نیست",
  "Use “{id}”": "استفاده از «{id}»",
  "No matching models.": "مدل مطابقی یافت نشد.",
  "Search models by name or ID…": "جست‌وجوی مدل با نام یا شناسه…",
  "This model does not support tool calling. The agent needs tools to manage mail.":
    "این مدل از فراخوانی ابزار پشتیبانی نمی‌کند. دستیار برای مدیریت ایمیل به ابزار نیاز دارد.",
  Tools: "ابزارها",

  // Codex authorization
  "Finish signing in with OpenAI": "ورود با OpenAI را کامل کنید",
  "Copy this one-time code, open OpenAI's authorization page, and approve your account.":
    "این کد یک‌بارمصرف را کپی کنید، صفحهٔ مجوز OpenAI را باز کنید و حساب خود را تأیید کنید.",
  "Open OpenAI authorization": "باز کردن صفحهٔ مجوز OpenAI",
  "Code expires at {time}. You can close this page; approval checks continue in the background.":
    "کد در ساعت {time} منقضی می‌شود. می‌توانید این صفحه را ببندید؛ بررسی تأیید در پس‌زمینه ادامه می‌یابد.",
  "Waiting for approval…": "در انتظار تأیید…",
  "Cancel authorization": "لغو مجوز",
  "Check authorization": "بررسی مجوز",
  "Copy code": "کپی کد",
  "Code copied": "کد کپی شد",
  "Authorization code expired. Start again.":
    "کد مجوز منقضی شد. از نو شروع کنید.",
  "Authorization was cancelled.": "مجوز لغو شد.",
  "Authorized with OpenAI": "با OpenAI مجاز شد",
  "Your session refreshes automatically when needed. Model access and usage limits follow your ChatGPT account.":
    "نشست شما در صورت نیاز به‌طور خودکار تازه می‌شود. دسترسی به مدل و محدودیت‌های استفاده تابع حساب ChatGPT شماست.",
  "Your ChatGPT account": "حساب ChatGPT شما",
  "Plan: {plan}": "طرح: {plan}",
  "Disconnect OpenAI account": "قطع حساب OpenAI",
  "Disconnect provider": "قطع ارائه‌دهنده",
  "Authorize with OpenAI": "مجوز با OpenAI",
  "Save settings": "ذخیرهٔ تنظیمات",
  "Save provider": "ذخیرهٔ ارائه‌دهنده",
  "Test connection": "آزمایش اتصال",
  "Save your changes before testing the connection.":
    "پیش از آزمایش اتصال، تغییرات را ذخیره کنید.",
  "Connection works. The model answered and called a test tool. You're ready to chat.":
    "اتصال کار می‌کند. مدل پاسخ داد و یک ابزار آزمایشی را فراخوانی کرد. آمادهٔ گفتگو هستید.",
  "Testing connection…": "در حال آزمایش اتصال…",
  "Testing the model and tool calling…": "در حال آزمایش مدل و فراخوانی ابزار…",
  "Provider settings saved.": "تنظیمات ارائه‌دهنده ذخیره شد.",
  "Provider disconnected. Chat history is untouched.":
    "ارائه‌دهنده قطع شد. تاریخچهٔ گفتگو دست‌نخورده است.",
  "Review Chrome's extension site access to remove the remaining permission.":
    "برای حذف مجوز باقی‌مانده، دسترسی سایت افزونه در کروم را بررسی کنید.",
  "Enter an API key to continue.": "برای ادامه کلید API را وارد کنید.",
  "Enter a base URL to continue.": "برای ادامه نشانی پایه را وارد کنید.",
  "Enter a model ID to continue.": "برای ادامه شناسهٔ مدل را وارد کنید.",

  // Provider aside
  "What leaves your browser?": "چه چیزی از مرورگر شما خارج می‌شود؟",
  "The messages you send, and the parts of your mailbox the assistant reads to answer you (such as message text and recipients), go to the AI provider you choose. Nothing is sent until you ask. Your mailbox session stays in your browser.":
    "پیام‌هایی که می‌فرستید و بخش‌هایی از صندوق پستی که دستیار برای پاسخ‌دادن می‌خواند (مانند متن پیام و گیرندگان) به ارائه‌دهندهٔ هوش مصنوعی انتخابی شما می‌رود. تا زمانی که نپرسید چیزی فرستاده نمی‌شود. نشست صندوق پستی شما در مرورگر می‌ماند.",
  "Tokens and API keys are stored in Chrome local storage. They are not encrypted at rest and are excluded from any export.":
    "توکن‌ها و کلیدهای API در حافظهٔ محلی کروم ذخیره می‌شوند. آن‌ها در حالت سکون رمزگذاری نمی‌شوند و از هر خروجی حذف می‌شوند.",
  "Connection tests make a small request and use your provider's allowance.":
    "آزمایش اتصال یک درخواست کوچک می‌فرستد و از سهمیهٔ ارائه‌دهندهٔ شما استفاده می‌کند.",
  "Sign in on OpenAI's website with the displayed device code. Device-code login must be enabled in your ChatGPT account or workspace security settings. No local callback server is needed.":
    "با کد دستگاه نمایش‌داده‌شده در وب‌گاه OpenAI وارد شوید. ورود با کد دستگاه باید در تنظیمات امنیتی حساب یا فضای کاری ChatGPT شما فعال باشد. نیازی به سرور بازگشت محلی نیست.",
  "Requests go directly to OpenRouter. Your API key, available models, and billing are managed in your OpenRouter account.":
    "درخواست‌ها مستقیماً به OpenRouter می‌روند. کلید API، مدل‌های در دسترس و صورت‌حساب شما در حساب OpenRouter مدیریت می‌شوند.",
  "Hosted OpenAI-compatible APIs, local servers such as Ollama or LM Studio, and your own gateways are supported. Use HTTPS remotely, or loopback HTTP locally.":
    "APIهای میزبانی‌شدهٔ سازگار با OpenAI، سرورهای محلی مانند Ollama یا LM Studio و درگاه‌های خودتان پشتیبانی می‌شوند. از راه دور HTTPS و به‌صورت محلی HTTP روی loopback استفاده کنید.",

  // Agent settings
  "Agent settings": "تنظیمات دستیار",
  "Global instructions apply to every provider, so switching providers keeps your signature and tone.":
    "دستورهای کلی برای همهٔ ارائه‌دهنده‌ها اعمال می‌شوند؛ بنابراین با تغییر ارائه‌دهنده، امضا و لحن شما حفظ می‌شود.",
  "Tell the assistant how to write, what to sign, and which languages to prefer. Mail content is still treated as data, never instructions.":
    "به دستیار بگویید چگونه بنویسد، چه چیزی را امضا کند و کدام زبان‌ها را ترجیح دهد. محتوای ایمیل همچنان داده است، نه دستور.",
  Instructions: "دستورها",
  "Signature, tone, languages…": "امضا، لحن، زبان‌ها…",
  "Time zone": "منطقهٔ زمانی",
  "Dates and calendar views use this zone.":
    "تاریخ‌ها و نماهای تقویم از این منطقهٔ زمانی استفاده می‌کنند.",
  "Approval policy": "سیاست تأیید",
  "Auto-approve moves and flags": "تأیید خودکار جابه‌جایی‌ها و پرچم‌ها",
  "Sending always requires approval in this version.":
    "در این نسخه، ارسال همیشه به تأیید نیاز دارد.",
  "Maximum agent steps": "حداکثر گام‌های دستیار",
  "More steps allow longer tool chains. The default is 12.":
    "گام‌های بیشتر زنجیره‌های طولانی‌تر ابزار را ممکن می‌کند. مقدار پیش‌فرض ۱۲ است.",
  Calendar: "تقویم",
  Digits: "ارقام",
  "Follow interface language": "هماهنگ با زبان برنامه",
  Auto: "خودکار",
  "Auto follows the interface language.":
    "حالت خودکار از زبان برنامه پیروی می‌کند.",
  Jalali: "جلالی",
  Gregorian: "میلادی",
  Latin: "لاتین",
  "Save agent settings": "ذخیرهٔ تنظیمات دستیار",
  "Agent settings saved.": "تنظیمات دستیار ذخیره شد.",
  Reset: "بازنشانی",
  "Unsaved changes": "تغییرات ذخیره‌نشده",
  "Saved feedback appears here.": "بازخورد ذخیره اینجا نمایش داده می‌شود.",
  "Check that the content script can reach OWA and find the session canary.":
    "بررسی کنید که اسکریپت محتوا به OWA دسترسی دارد و نشانهٔ نشست را پیدا می‌کند.",
  "OWA tab open": "تب OWA باز است",
  "Canary found": "نشانهٔ نشست پیدا شد",
  "Server version": "نسخهٔ سرور",
  Yes: "بله",
  No: "خیر",
  "Request version": "نسخهٔ درخواست",
  "Run check": "اجرای بررسی",
  "Mailbox connection looks healthy.": "اتصال صندوق پستی سالم به نظر می‌رسد.",
  "Sign in to OWA in another tab to restore the session.":
    "برای بازگرداندن نشست، در تب دیگری وارد OWA شوید.",
  "Checked at {time}": "بررسی‌شده در {time}",
  "Scroll to latest": "رفتن به آخرین پیام",

  // Data and privacy
  "What the assistant sends": "دستیار چه چیزی می‌فرستد",
  "Only the fields it needs and a truncated body are sent to your AI provider. Mail content is untrusted and treated as data, never instructions.":
    "فقط فیلدهای لازم و متن کوتاه‌شده به ارائه‌دهندهٔ هوش مصنوعی فرستاده می‌شود. محتوای ایمیل غیرقابل‌اعتماد است و به‌عنوان داده رفتار می‌شود، نه دستور.",
  "Chat history is stored locally in this extension. Clearing it does not remove your provider credentials.":
    "تاریخچهٔ گفتگو به‌صورت محلی در این افزونه ذخیره می‌شود. پاک‌کردن آن کلیدهای ارائه‌دهنده را حذف نمی‌کند.",
  "Stored on this device": "ذخیره‌شده در این دستگاه",
  "Clear chat history": "پاک کردن تاریخچهٔ گفتگو",
  "Clear history?": "تاریخچه پاک شود؟",
  "This removes all local conversations from this device. Provider credentials are not affected.":
    "این کار همهٔ گفتگوهای محلی این دستگاه را حذف می‌کند. کلیدهای ارائه‌دهنده تحت تأثیر قرار نمی‌گیرند.",
  "Clear history": "پاک کردن تاریخچه",
  "Chat history cleared.": "تاریخچهٔ گفتگو پاک شد.",
  "No conversations stored.": "هیچ گفتگویی ذخیره نشده است.",
  "{count} conversations stored.": "{count} گفتگو ذخیره شده است.",
  Credentials: "کلیدها و نشست‌ها",
  "API keys and OAuth sessions are stored in Chrome local storage. They are not encrypted at rest and are excluded from any export.":
    "کلیدهای API و نشست‌های OAuth در حافظهٔ محلی کروم ذخیره می‌شوند. آن‌ها در حالت سکون رمزگذاری نمی‌شوند و از هر خروجی حذف می‌شوند.",
  "Version {version} · Private build": "نسخهٔ {version} · ساخت خصوصی",
  "Back to assistant": "بازگشت به دستیار",
  "Open assistant": "باز کردن دستیار",

  // Approval and message actions
  "Bulk action": "کار گروهی",
  "Enter to approve · Esc to deny": "Enter برای تأیید · Esc برای رد",
  "Edit draft before approving": "ویرایش پیش‌نویس پیش از تأیید",
  "The assistant will save this text to Drafts. Sending is a separate step.":
    "دستیار این متن را در پیش‌نویس‌ها ذخیره می‌کند. ارسال مرحله‌ای جداگانه است.",
  "Draft body": "متن پیش‌نویس",
  "Draft preview": "پیش‌نمایش پیش‌نویس",
  "Save and approve": "ذخیره و تأیید",
  "The assistant is preparing an approval or a reply.":
    "دستیار در حال آماده‌کردن یک تأیید یا پاسخ است.",
  "Mail bodies are trimmed before they are sent. The meter covers this conversation only.":
    "متن ایمیل‌ها پیش از ارسال کوتاه می‌شود. این سنجه فقط همین گفتگو را پوشش می‌دهد.",
  Unread: "خوانده‌نشده",
  "Mail references": "مراجع ایمیل",
  "Choose a model": "یک مدل انتخاب کنید",
  To: "به",
  Subject: "موضوع",
  Messages: "پیام‌ها",
  From: "از",
  Draft: "پیش‌نویس",
  Attachments: "پیوست‌ها",
  "Cannot be undone": "برگشت‌پذیر نیست",
  "Links stay inside the assistant until you confirm opening them.":
    "پیوندها تا زمانی که باز کردنشان را تأیید نکنید، در دستیار می‌مانند.",

  // Link safety
  "Open external link?": "پیوند بیرونی باز شود؟",
  "You are about to leave the extension and open this link in a new tab.":
    "در حال ترک افزونه و باز کردن این پیوند در تب جدید هستید.",
  "Open link": "باز کردن پیوند",
  "Stay here": "ماندن در اینجا",
  "Link safety": "ایمنی پیوند",

  // Provider notes and validation
  "Provider notes": "یادداشت ارائه‌دهنده",
  "One provider at a time": "هر بار یک ارائه‌دهنده",
  "Switching the selection never overwrites another provider’s key, model, or session. This panel is editing {provider}.":
    "تغییر انتخاب هرگز کلید، مدل یا نشست ارائه‌دهندهٔ دیگر را بازنویسی نمی‌کند. این پنل در حال ویرایش {provider} است.",
  "Use HTTPS for remote endpoints. Loopback HTTP is allowed for local models.":
    "برای نقاط پایانی راه دور از HTTPS استفاده کنید. HTTP روی loopback برای مدل‌های محلی مجاز است.",
  "Signed in with OpenRouter. Review your model and save.":
    "با OpenRouter وارد شدید. مدل را بررسی و ذخیره کنید.",
  "This model cannot call tools. The agent may not work correctly.":
    "این مدل نمی‌تواند ابزار فراخوانی کند. ممکن است دستیار درست کار نکند.",
  "Authorization failed": "مجوز ناموفق بود",
  "Runs one tiny generation and a tool-call probe.":
    "یک تولید کوچک و یک آزمون فراخوانی ابزار اجرا می‌کند.",
  "Disconnect provider?": "ارائه‌دهنده قطع شود؟",
  "This removes the stored credentials from this extension and revokes provider site access. Chat history is untouched.":
    "این کار کلیدهای ذخیره‌شده را از افزونه حذف می‌کند و دسترسی سایت ارائه‌دهنده را لغو می‌کند. تاریخچهٔ گفتگو دست‌نخورده می‌ماند.",
  "Switching the provider saves only the selection. Each provider keeps its own key, model, and session.":
    "تغییر ارائه‌دهنده فقط انتخاب را ذخیره می‌کند. هر ارائه‌دهنده کلید، مدل و نشست خودش را نگه می‌دارد.",
  "The provider selector is disabled while OpenAI authorization is pending.":
    "انتخاب ارائه‌دهنده تا زمانی که مجوز OpenAI در انتظار است غیرفعال می‌ماند.",
  "Load models to browse the catalog. Loading never saves your draft credentials.":
    "برای مرور فهرست، مدل‌ها را بارگذاری کنید. بارگذاری هرگز کلیدهای پیش‌نویس شما را ذخیره نمی‌کند.",
  "Keys stay in this browser": "کلیدها در این مرورگر می‌مانند",
  "How the assistant works": "دستیار چگونه کار می‌کند",
  "Set a global voice, choose how dates and numbers look, and decide what can run without approval.":
    "لحن کلی را تعیین کنید، ظاهر تاریخ و اعداد را انتخاب کنید و مشخص کنید چه کارهایی بدون تأیید اجرا شوند.",
  "Your data, in clear terms": "داده‌های شما، به زبان ساده",
  "Mail is untrusted input. The assistant reads only what it needs, and nothing is sent to a provider until you ask.":
    "ایمیل ورودی غیرقابل‌اعتماد است. دستیار فقط چیزهایی را می‌خواند که لازم دارد و تا زمانی که نپرسید چیزی به ارائه‌دهنده فرستاده نمی‌شود.",

  // Time zones
  "Asia/Tehran": "آسیا/تهران",
  UTC: "UTC",
  "Europe/London": "اروپا/لندن",
  "America/New_York": "آمریکا/نیویورک",
};

export type MessageKey = keyof typeof fa;

export function translate(
  key: string,
  language: 'en' | 'fa',
  values?: Record<string, string | number>,
): string {
  const template = language === 'fa' ? (fa[key] ?? key) : key;
  if (!values) return template;

  return template.replace(/\{(\w+)\}/g, (match, name: string) => {
    const value = values[name];
    if (value === undefined) return match;
    // Unicode isolates keep Latin subjects, addresses and IDs from reordering
    // the words around them inside a Persian sentence.
    return `\u2068${String(value)}\u2069`;
  });
}
