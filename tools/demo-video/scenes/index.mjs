import assert from 'node:assert/strict';

const assistant = (p) => p.getByRole('complementary', {name: 'Assistant'});
const button = (p, name) => p.getByRole('button', {name, exact: true});
const row = (p, id) => p.locator(`[data-message-id="${id}"]`);
const composerBody = (p) => p.getByPlaceholder('Write your message…');
const summary = /budget thread is the most relevant/;
const strings = {review: 'Browser mock · In-page review'};

async function ask(d, prompt, answer, pace = 1) {
  const panel = assistant(d.page);
  await d.click(button(panel, 'New chat'));
  await d.cue('empty', panel.getByRole('heading', {name: 'Ask about your mail'}));
  await d.camera({x: 1035, y: 500, width: 405, height: 360});
  await d.type(panel.getByPlaceholder('Ask about your mail…'), prompt, {pace});
  await d.wait(480);
  await d.click(button(panel, 'Send'));
  await d.waitIdle('pending', button(panel, 'Stop'));
  await d.cue('answer', panel.getByText(answer));
  await d.camera({x: 1035, y: 12, width: 405, height: 420});
  return panel;
}

export const scenes = {
  'hero-summarize': {seconds: 9, fixedDuration: true, disclosure: 'Scripted demo · Synthetic mailbox', poster: 'answer', delayMs: 1400,
    captions: [{at: 'ready', text: 'Ask your mail', ms: 1750, side: 'top'}, {at: 'answer', text: 'Review a sample summary.', ms: 1900}],
    async run(d) {
      await d.cue('ready', assistant(d.page));
      await d.wait(515);
      const panel = await ask(d, 'Summarize unread', summary, .89);
      assert.equal(await button(panel, 'Review').count(), 0);
      await d.wait(1810);
      await d.camera(row(d.page, 'c-budget'), 1);
      await d.click(row(d.page, 'c-budget'));
      const reader = d.page.getByRole('article', {name: 'Message'}).first();
      await d.cue('budget', reader.getByRole('heading', {name: /Q4 budget review/}).first());
      await d.wait(1100);
    }},
  'compose-send': {seconds: 9, disclosure: 'Browser mock · Synthetic mailbox', poster: 'composed',
    captions: [{at: 'ready', text: 'Write', ms: 1700, side: 'top'}, {at: 'sent', text: 'Send from the composer.', ms: 1700, side: 'top'}],
    async run(d) {
      const p = d.page;
      await d.wait(540);
      await d.press('KeyC', 'C');
      const to = p.getByPlaceholder('Type a name or address');
      await d.cue('ready', to);
      await d.camera({x: 408, y: 226, width: 624, height: 400}, 1.65);
      await d.type(to, 'sara@bluteam.ir', {focus: false});
      await d.press('Enter');
      await d.type(p.getByLabel('Subject'), 'Budget follow-up');
      await d.type(composerBody(p), 'Hi Sara, I’ll send the sheet Thursday.', {pace: .72});
      await d.cue('composed', composerBody(p));
      await d.wait(600);
      await d.camera({x: 0, y: 0, width: 1440, height: 900}, 1);
      await d.click(button(p, 'Send'));
      await composerBody(p).waitFor({state: 'hidden'});
      await d.cue('sent', p.getByText(/Sending… Undo/));
      await d.camera(p.getByText(/Sending… Undo/), 1.8);
      await d.wait(1860);
    }},
  approval: {seconds: 12, disclosure: `Scripted demo · ${strings.review}`, poster: 'sheet', delayMs: 1300, approval: true,
    captions: [{at: 'answer', text: 'Review a proposed draft.', ms: 1700}, {at: 'details', text: 'You see the exact draft.', ms: 1700, side: 'top'},
      {at: 'approved', text: 'Confirm the review decision.', ms: 1500, side: 'top'}],
    async run(d) {
      const p = d.page;
      await d.wait(580);
      const panel = await ask(d, 'Draft a reply to Sara about the budget', /I can prepare that reply/, .83);
      await d.cue('review', panel.getByText('Waiting for your approval', {exact: true}));
      await d.wait(970);
      await d.click(button(panel, 'Review'));
      const dialog = p.getByRole('dialog', {name: 'Approval required'});
      await d.cue('sheet', dialog);
      // The explanation increases the sheet height; reserve space for its
      // expanded footer rather than framing only the collapsed sheet.
      await d.camera(dialog, 1.15);
      const approve = dialog.getByRole('button', {name: /Approve and save draft/});
      await d.wait(1090);
      assert.ok(await approve.isEnabled());
      await d.click(dialog.getByRole('button', {name: /Agent.s explanation/}));
      await d.cue('details', dialog.getByRole('button', {name: /Agent.s explanation/}));
      await d.wait(1390);
      await d.click(approve);
      await dialog.waitFor({state: 'hidden'});
      await d.cue('approved', panel.getByText('Approved by you', {exact: true}));
      await p.getByText('Approved by you', {exact: true}).last().waitFor();
      assert.equal(await p.getByText('Approved by you', {exact: true}).count(), 2);
      await d.camera({x: 0, y: 0, width: 1440, height: 900}, 1);
      await d.wait(1680);
    }},
  'appearance-rtl-dark': {seconds: 9, disclosure: 'Browser mock · Synthetic mailbox', poster: 'atlas',
    captions: [{at: 'appearance', text: 'Light and dark.', ms: 2200}, {at: 'rtl', text: 'Persian uses a right-to-left layout.', ms: 2600}],
    async run(d) {
      const p = d.page;
      await d.wait(650);
      await d.press('Control+Comma', 'Ctrl+,');
      await p.waitForURL(/#\/settings\/appearance$/);
      const dark = button(p, 'Dark');
      await d.cue('appearance', dark);
      await d.camera({x: 278, y: 0, width: 830, height: 475}, 1.48);
      await d.wait(520);
      await d.click(dark);
      await p.waitForFunction(() => document.documentElement.classList.contains('dark'));
      assert.equal(await dark.getAttribute('aria-pressed'), 'true');
      await d.cue('dark', dark);
      await d.wait(1400);
      await d.click(button(p, 'Persian'));
      await p.waitForFunction(() => document.documentElement.lang === 'fa' && document.documentElement.dir === 'rtl');
      await d.cue('rtl', p.getByRole('button', {name: 'فارسی', exact: true, pressed: true}));
      await d.camera({x: 365, y: 0, width: 815, height: 485}, 1.48);
      await d.wait(1600);
      await d.press('Control+Digit1', 'Ctrl+1');
      await p.waitForURL(/#\/mail\/f-inbox$/);
      await d.camera({x: 500, y: 0, width: 670, height: 410}, 1.6);
      await d.click(row(p, 'c-atlas'));
      const reader = p.getByRole('article').first();
      await reader.getByText(/به‌روزرسانی اطلس/).first().waitFor();
      assert.ok(await p.evaluate(async () => (await document.fonts.load('400 14px "Vazirmatn Variable"', 'فارسی')).length));
      await d.cue('atlas', reader);
      await d.wait(3480);
    }},
};
