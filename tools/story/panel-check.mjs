// Local check of electron/panel.html: runs its inline <script> in node:vm against a minimal DOM stub and two
// state fixtures, and records every panelAPI call. No dependencies. Run: bun tools/story/panel-check.mjs
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const html = readFileSync(join(here, '../../electron/panel.html'), 'utf8');
const fixture = (n) => JSON.parse(readFileSync(join(here, `panel-state-${n}.json`), 'utf8'));
const clone = (o) => JSON.parse(JSON.stringify(o));

const script = html.match(/<script>([\s\S]*)<\/script>/)[1];
const markup = html.replace(/<script>[\s\S]*<\/script>/, '').replace(/<style>[\s\S]*<\/style>/, '');

class El {
  constructor(attrs = {}, text = '') {
    this.id = attrs.id || '';
    this.hidden = 'hidden' in attrs;
    this.disabled = false; this.checked = false; this.value = ''; this.title = '';
    this.textContent = text; this.className = attrs.class || ''; this.style = {};
    this.children = []; this.handlers = {}; this.onclick = null;
    this.dataset = {};
    for (const [k, v] of Object.entries(attrs)) if (k.startsWith('data-')) this.dataset[k.slice(5).replace(/-(\w)/g, (_, c) => c.toUpperCase())] = v;
    this.attrs = attrs;
    const cls = new Set(this.className.split(/\s+/).filter(Boolean));
    this.classList = {
      add: (c) => cls.add(c), remove: (c) => cls.delete(c), contains: (c) => cls.has(c),
      toggle: (c, on) => { (on === undefined ? !cls.has(c) : on) ? cls.add(c) : cls.delete(c); },
    };
  }
  set innerHTML(_) { this.children = []; }
  get innerHTML() { return ''; }
  appendChild(c) { this.children.push(c); return c; }
  addEventListener(t, f) { (this.handlers[t] ||= []).push(f); }
  closest() { return null; }
  click() { if (!this.hidden && !this.disabled) this.fire('click'); }
  fire(t) { for (const f of this.handlers[t] || []) f({ target: this, button: 0 }); }
}

function parseAttrs(str) {
  const a = {};
  for (const m of str.matchAll(/([\w-]+)(?:="([^"]*)")?/g)) a[m[1]] = m[2] ?? '';
  return a;
}

function load(state) {
  const byId = new Map(), all = [];
  for (const m of markup.matchAll(/<(\w+)((?:\s[^>]*)?)>(?:([^<]*)<\/\1>)?/g)) {
    const attrs = parseAttrs(m[2] || '');
    if (!attrs.id && !Object.keys(attrs).some((k) => k.startsWith('data-'))) continue;
    const el = new El(attrs, m[3] || '');
    all.push(el);
    if (attrs.id) byId.set(attrs.id, el);
  }
  const calls = [], cbs = [];
  const sel = (q) => {
    const m = q.match(/^\[([\w-]+)(?:="([^"]*)")?\]$/);
    if (!m) throw new Error('stub: unsupported selector ' + q);
    return all.filter((e) => m[1] in e.attrs && (m[2] === undefined || e.attrs[m[1]] === m[2]));
  };
  const document = {
    getElementById: (id) => byId.get(id) || null,
    querySelector: (q) => sel(q)[0] || null,
    querySelectorAll: (q) => sel(q),
    createElement: () => new El(),
  };
  const api = {
    onState: (cb) => cbs.push(cb),
    getState: () => ({ then() {} }), // the test pushes states itself
    triggerDigit: (d) => calls.push(['triggerDigit', d]),
    updateConfig: (p) => calls.push(['updateConfig', p]),
    storyAction: (op, args) => calls.push(['storyAction', op, args]),
    selectMonitor: () => {}, setAutoStart: () => {}, hidePanel: () => {}, spawnExtra: () => {},
    clearExtra: () => {}, quitApp: () => {}, bindHyprland: () => {}, checkUpdate: () => {}, installUpdate: () => {},
  };
  const window = { panelAPI: api };
  vm.runInNewContext(script, { window, document, setTimeout: () => 0, console });
  const page = {
    byId, calls,
    mode: (m) => all.find((e) => e.dataset.mode === m),
    $: (id) => { const e = byId.get(id); if (!e) throw new Error('no element #' + id); return e; },
    push: (st) => cbs.forEach((f) => f(st)),
    reset: () => { calls.length = 0; },
  };
  page.push(state);
  return page;
}

let failed = 0;
const ok = (cond, msg) => { if (!cond) { failed++; console.log('FAIL ' + msg); } else console.log('ok   ' + msg); };
const eq = (a, b, msg) => ok(JSON.stringify(a) === JSON.stringify(b), `${msg}${JSON.stringify(a) === JSON.stringify(b) ? '' : ` (got ${JSON.stringify(a)}, want ${JSON.stringify(b)})`}`);

// Every element id the script names must exist in the HTML (literal $('id') and getElementById('id')).
{
  const ids = new Set([...markup.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
  const used = [...script.matchAll(/\$\('([^']+)'\)|getElementById\('([^']+)'\)/g)].map((m) => m[1] || m[2]);
  const missing = [...new Set(used)].filter((i) => !ids.has(i) && !/-$/.test(i));
  eq(missing, [], 'script references only ids present in the HTML');
}

const REASON = 'Story mode needs the Native renderer. It comes to this platform in a later update.';
const HIDDEN_IN_STORY = ['sec-coats', 'sec-scale', 'btn-extra', 'btn-clear-extra', 'row-kind', 'row-vrm', 'dg-6', 'dg-7'];

// Step 1: mode switch
{
  const st = fixture('sandbox');
  st.story = { available: false, reason: REASON };
  const p = load(st);
  ok(p.$('btn-gm-story').disabled, 'step1: Story pill disabled when unavailable');
  ok(!p.$('story-reason').hidden && p.$('story-reason').textContent === REASON, 'step1: reason shown');
  p.$('btn-gm-story').click(); // a disabled pill must not send anything
  const q = load(fixture('sandbox'));
  ok(!q.$('btn-gm-story').disabled && q.$('story-reason').hidden, 'step1: available -> Story pill enabled, no reason');
  q.$('btn-gm-story').click();
  eq(q.calls, [['updateConfig', { gameMode: 'story' }]], 'step1: Story pill sends gameMode story');
}

// Step 2: cat-count warning (main cat + extras)
{
  const mk = (extras) => { const st = fixture('sandbox'); st.settings.extraCats = Array.from({ length: extras }, () => ({ coat: 'black', mode: 'roam', scale: 0.85 })); return st; };
  const w21 = load(mk(20)).$('cat-warn');
  ok(!w21.hidden && w21.textContent === '21 cats: above 20 the overlay uses noticeably more CPU.', 'step2: 21 cats show the warning');
  ok(load(mk(19)).$('cat-warn').hidden, 'step2: 20 cats do not');
  const s = fixture('story'); s.story.cats = Array.from({ length: 21 }, (_, i) => ({ ...s.story.cats[0], label: 'Cat ' + (i + 1) }));
  ok(!load(s).$('cat-warn').hidden, 'step2: warning in Story too (21 story cats)');
}

// Step 3: onboarding
{
  const st = fixture('story');
  st.story.onboarded = false; st.story.cats = [];
  const p = load(st);
  ok(!p.$('story-onboard').hidden && p.$('story-play').hidden, 'step3: onboarding shown, play view hidden');
  eq(p.$('onb-type-0').children.length, 10, 'step3: ten types');
  p.$('onb-male-1').click(); // Male on card 2 -> Female on card 1
  p.$('onb-type-1').value = 'calico'; p.$('onb-type-1').fire('change');
  p.$('onb-col-1').value = 'orange'; p.$('onb-col-1').fire('change');
  eq(p.$('onb-sw-1').style.background, '#e8913a', 'step3: swatch follows the colour');
  p.$('onb-confirm').click();
  ok(!p.$('onb-confirm-box').hidden && p.$('onb-confirm').hidden, 'step3: Confirm opens the second step');
  ok(html.includes("These can't be changed later unless you reset story data. Start?"), 'step3: confirm text exact');
  p.$('onb-back').click();
  ok(p.$('onb-confirm-box').hidden, 'step3: Back returns to the cards');
  eq(p.calls, [], 'step3: nothing sent before Start');
  p.$('onb-confirm').click(); p.$('onb-start').click();
  eq(p.calls, [['storyAction', 'onboard', { cats: [
    { type: 'kitsune', colour: 'black', sex: 'female' },
    { type: 'calico', colour: 'orange', sex: 'male' },
  ] }]], 'step3: Start sends exactly one onboard, one male one female, picks kept');
}

// Step 4: play view
{
  const p = load(fixture('story'));
  eq([p.$('story-cash').textContent, p.$('story-gems').textContent], ['Cash 60', 'Gems 2'], 'step4: counters');
  eq(p.$('sel-cat').children.map((o) => o.textContent), ['Cat 1 ♂', 'Cat 2 ♀'], 'step4: story cats in the picker');
  p.$('sel-cat').value = '1'; p.$('sel-cat').fire('change');
  eq(['food', 'water', 'sleep', 'happiness'].map((k) => [p.$('need-' + k).style.width, p.$('need-' + k + '-v').textContent]),
    [['55%', '55'], ['40%', '40'], ['20%', '20'], ['35%', '35']], 'step4: bars show the picked cat');
  eq([p.$('buy-food').textContent, p.$('buy-water').textContent, p.$('buy-treat').textContent],
    ['Food (15 cash)', 'Water (8 cash)', 'Treat (1 gem)'], 'step4: shop labels from state prices');
  ok(p.$('btn-wake').hidden, 'step4: Wake hidden for an awake cat');
  p.$('buy-food').click();
  p.$('tgt-water').click(); p.$('buy-water').click();
  eq(p.calls, [['storyAction', 'buy', { item: 'food', target: 1 }], ['storyAction', 'buy', { item: 'water', target: 'all' }]], 'step4: Buy payloads');
  p.reset();
  const sleepBtn = p.mode('sleep'), followBtn = p.mode('follow');
  ok(followBtn.disabled, 'step4: Follow only for cat 0');
  sleepBtn.click();
  eq(p.calls, [['storyAction', 'mode', { cat: 1, mode: 'sleep' }]], 'step4: Sleep on cat 1 sends one mode, no updateConfig');
  const st = fixture('story'); st.story.cats[1].asleep = true; st.story.notice = 'Not enough cash';
  p.push(st);
  ok(!p.$('btn-wake').hidden, 'step4: Wake shown for a sleeping cat');
  eq(p.$('story-notice').textContent, 'Not enough cash', 'step4: notice shown');
  p.reset(); p.$('btn-wake').click();
  eq(p.calls, [['storyAction', 'wake', { cat: 1 }]], 'step4: Wake payload');
  const sb = load(fixture('sandbox'));
  sb.mode('sleep').click();
  eq(sb.calls, [['updateConfig', { mode: 'sleep' }]], 'step4: sandbox Sleep still sends updateConfig');
}

// Step 5: hidden controls
{
  const story = load(fixture('story')), sandbox = load(fixture('sandbox'));
  HIDDEN_IN_STORY.forEach((id) => ok(story.$(id).hidden && !sandbox.$(id).hidden, `step5: #${id} hidden in Story only`));
  ok(!story.$('btn-quit').hidden && !story.$('chk-yarn').hidden && !story.$('sel-mon').hidden, 'step5: kept controls stay');
}

// Step 6: reset data
{
  const p = load(fixture('story'));
  p.$('btn-reset').click();
  eq(p.calls, [], 'step6: first click sends nothing');
  ok(!p.$('reset-box').hidden, 'step6: confirm shown');
  p.$('reset-cancel').click();
  ok(p.$('reset-box').hidden && p.calls.length === 0, 'step6: Cancel sends nothing');
  p.$('btn-reset').click(); p.$('reset-delete').click();
  eq(p.calls, [['storyAction', 'reset', {}]], 'step6: Delete sends one reset');
  const e = fixture('story'); e.story.error = 'Your story save could not be read: bad json. The file is kept at /x/story.json.';
  const q = load(e);
  ok(!q.$('story-error').hidden && !q.$('story-reset').hidden && q.$('story-play').hidden, 'step6: error view offers Reset data only');
}

console.log(failed ? `\n${failed} check(s) FAILED` : '\nall panel checks passed');
process.exit(failed ? 1 : 0);
