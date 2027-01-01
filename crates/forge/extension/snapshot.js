// forge browser snapshot: the page's text in reading order, with every
// element a bot can act on named by a ref (`@e3`) that `click` and `fill`
// take. It runs in Pixelbots's own isolated world, so the page's scripts can't
// see or change the refs; they last until the page is left.
//
// What fields hold is said as `forgeShows` has it: 'all' in the run's own
// browser, true in your Chrome where you let bots type, and else nothing, as
// someone may have typed it there.
(() => {
  // A field for a password, a code or a payment card: those are for a person
  // to fill in.
  const forPeople = (el) =>
    el.type === 'password' ||
    /(?:^|\s)(?:cc-|current-password|new-password|one-time-code)/i.test(el.getAttribute('autocomplete') || '') ||
    [el.getAttribute('name') || '', el.id].some((name) =>
      /passw|passcode|card.?(?:num|no(?![a-z]))|cvc|cvv|security.?code|one.?time.?(?:code|pass|pin)|(?:^|[^a-z])otp(?![a-z])/i.test(name));
  const forge = (globalThis.__forge ??= { refs: new Map(), next: 1, of: new WeakMap(), forPeople });
  const shows = globalThis.forgeShows;
  const tells = (el) => (shows === 'all' ? el.type !== 'password' : shows === true && !forPeople(el));
  const MAX = 40000;
  const lines = [];
  let size = 0;
  const push = (depth, text) => {
    if (size > MAX) return;
    const line = '  '.repeat(Math.min(depth, 8)) + text;
    size += line.length + 1;
    lines.push(size > MAX ? '… (the page goes on: this is as much as a snapshot holds)' : line);
  };
  const clean = (s, n) => {
    s = (s || '').replace(/\s+/g, ' ').trim();
    return s.length > n ? s.slice(0, n - 1) + '…' : s;
  };
  const quote = (s) => JSON.stringify(s);
  const shown = (el) => {
    const style = getComputedStyle(el);
    if (style.display === 'none' || style.visibility === 'hidden' || style.visibility === 'collapse') return false;
    if (el.getAttribute('aria-hidden') === 'true') return false;
    if (el.hidden) return false;
    const rect = el.getBoundingClientRect();
    return rect.width > 0 || rect.height > 0 || style.display === 'contents';
  };
  const ref = (el) => {
    let n = forge.of.get(el);
    if (!n) {
      n = forge.next++;
      forge.of.set(el, n);
      forge.refs.set(n, new WeakRef(el));
    }
    return '[@e' + n + ']';
  };
  const label = (el) => {
    const by = el.getAttribute('aria-labelledby');
    if (by) {
      const text = by.split(/\s+/).map((id) => document.getElementById(id)?.innerText || '').join(' ');
      if (text.trim()) return text;
    }
    if (el.getAttribute('aria-label')) return el.getAttribute('aria-label');
    if (el.labels && el.labels.length) return Array.from(el.labels).map((l) => l.innerText).join(' ');
    if (el.placeholder) return el.placeholder;
    if (el.alt) return el.alt;
    if (el.title) return el.title;
    if (el.tagName === 'INPUT' && ['submit', 'button', 'reset'].includes(el.type)) return el.value;
    // Its text is what it holds.
    if (el.tagName === 'TEXTAREA') return '';
    return el.innerText || el.textContent || '';
  };
  const ROLES = {
    A: 'link', BUTTON: 'button', SELECT: 'combobox', TEXTAREA: 'textbox', SUMMARY: 'button',
    DETAILS: 'group', IMG: 'img', H1: 'heading 1', H2: 'heading 2', H3: 'heading 3',
    H4: 'heading 4', H5: 'heading 5', H6: 'heading 6', LI: 'listitem', TABLE: 'table', TR: 'row',
    NAV: 'navigation', MAIN: 'main', FORM: 'form', DIALOG: 'dialog', LABEL: 'label',
  };
  const INPUTS = {
    checkbox: 'checkbox', radio: 'radio', submit: 'button', button: 'button', reset: 'button',
    range: 'slider', file: 'file', image: 'button',
  };
  const ACTS = new Set(['link', 'button', 'textbox', 'combobox', 'checkbox', 'radio', 'slider',
    'switch', 'tab', 'menuitem', 'option', 'searchbox', 'spinbutton', 'file']);
  const roleOf = (el) => {
    const given = el.getAttribute('role');
    if (given) return given.split(/\s+/)[0];
    if (el.tagName === 'A') return el.hasAttribute('href') ? 'link' : null;
    if (el.tagName === 'INPUT') return el.type === 'hidden' ? null : INPUTS[el.type] || 'textbox';
    if (el.isContentEditable && el.parentElement && !el.parentElement.isContentEditable) return 'textbox';
    return ROLES[el.tagName] || null;
  };
  const state = (el, role) => {
    const parts = [];
    if (role === 'checkbox' || role === 'radio' || role === 'switch') parts.push(el.checked || el.getAttribute('aria-checked') === 'true' ? 'checked' : 'unchecked');
    if (el.disabled || el.getAttribute('aria-disabled') === 'true') parts.push('disabled');
    if (el.getAttribute('aria-expanded')) parts.push(el.getAttribute('aria-expanded') === 'true' ? 'expanded' : 'collapsed');
    const value = (text, n) => {
      if (tells(el)) parts.push('value=' + quote(clean(text, n)));
      else if (text) parts.push('value=(hidden)');
    };
    if (['INPUT', 'TEXTAREA'].includes(el.tagName) && ['textbox', 'searchbox', 'spinbutton', 'combobox'].includes(role)) value(el.value, 200);
    if (role === 'combobox' && el.tagName === 'SELECT') {
      value(el.selectedOptions[0]?.text, 100);
      parts.push('options=' + quote(Array.from(el.options).slice(0, 30).map((o) => clean(o.text, 40)).join(' | ')));
    }
    if (role === 'link' && el.href) parts.push('-> ' + clean(el.getAttribute('href'), 120));
    return parts.length ? ' ' + parts.join(' ') : '';
  };
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'SVG', 'HEAD', 'META', 'LINK']);
  const walk = (node, depth) => {
    if (size > MAX) return;
    if (node.nodeType === Node.TEXT_NODE) {
      const text = clean(node.textContent, 400);
      if (text) push(depth, 'text: ' + quote(text));
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE || SKIP.has(node.tagName.toUpperCase())) return;
    const el = node;
    if (!shown(el)) return;
    if (el.tagName === 'IFRAME' || el.tagName === 'FRAME') {
      push(depth, 'frame ' + quote(clean(el.getAttribute('src'), 120)) + ' (not read: snapshot reads the top page)');
      return;
    }
    const role = roleOf(el);
    if (role && (ACTS.has(role) || role.startsWith('heading') || role === 'img' || role === 'dialog')) {
      const name = clean(label(el), 120);
      const acts = ACTS.has(role) && !el.disabled;
      push(depth, role + (name ? ' ' + quote(name) : '') + state(el, role) + (acts ? ' ' + ref(el) : ''));
      // A control's own text is its name; what's inside a link or a
      // button isn't read again.
      if (ACTS.has(role) || role.startsWith('heading') || role === 'img') return;
      for (const child of el.childNodes) walk(child, depth + 1);
      return;
    }
    const inner = role && ['list', 'listitem', 'table', 'row', 'navigation', 'main', 'form', 'group'].includes(role);
    if (inner) push(depth, role);
    for (const child of el.shadowRoot ? el.shadowRoot.childNodes : el.childNodes) walk(child, depth + (inner ? 1 : 0));
  };
  push(0, 'page ' + quote(clean(document.title, 200)) + ' at ' + location.href);
  if (document.body) walk(document.body, 0);
  return lines.join('\n');
})()
