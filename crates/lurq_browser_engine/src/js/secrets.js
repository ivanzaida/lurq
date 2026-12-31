// Runs in a world of its own in every document, from its start: which fields are for a password, a code or a card, or
// were once, what they hold, and whether an agent wrote it.
(() => {
  if (globalThis.lurqHeld) return;
  const CODES = ['current-password', 'new-password', 'one-time-code', 'cc-number', 'cc-csc'];
  // As `SHORT` of `secrets.rs`. The boxes of a code hold less each, and all of them are one secret.
  const SHORT = 4;
  const id = `${performance.timeOrigin} ${Math.random()}`;
  const states = new WeakMap();
  let known = [];
  let last = 0;

  const isField = at => at instanceof HTMLInputElement || at instanceof HTMLTextAreaElement;
  const names = (attribute, value) => {
    const words = (value ?? '').toLowerCase().trim().split(/\s+/);
    return attribute === 'type' ? words[0] === 'password' : CODES.some(code => words.includes(code));
  };
  const says = at => names('type', at.type) || names('autocomplete', at.getAttribute('autocomplete'));
  // Some pages draw the dots themselves, for no password to be offered.
  const isMasked = at => at.isConnected && getComputedStyle(at).webkitTextSecurity !== 'none';
  const remember = field => {
    if (states.has(field)) return;
    states.set(field, { number: ++last, value: '', by: 'page' });
    known.push(new WeakRef(field));
  };
  const note = at => {
    if (isField(at) && !states.has(at) && (says(at) || isMasked(at))) remember(at);
    return states.has(at);
  };
  const held = () => {
    known = known.filter(field => field.deref());
    return known.map(field => field.deref()).filter(Boolean);
  };

  const untold = [];
  // The app may begin to hear a moment after the document is there.
  globalThis.lurqSecretsLate = () => {
    const say = globalThis.lurqSecret
      ? said => lurqSecret(JSON.stringify(said))
      : globalThis.lurqSay && (secret => lurqSay({ secret }));
    while (say && untold.length) say(untold.shift());
  };
  const groupOf = field => field.form ?? field.getRootNode();
  const isAfter = (one, other) => one.compareDocumentPosition(other) & Node.DOCUMENT_POSITION_FOLLOWING;
  // What a field that holds something is a part of, and who wrote it.
  const saidOf = field => {
    let parts = [field];
    if (field.value.length < SHORT) {
      const group = groupOf(field);
      const isPart = ({ value }) => value && value.length < SHORT;
      parts = held().filter(other => isPart(other) && groupOf(other) === group);
      parts.sort((one, other) => (isAfter(one, other) ? -1 : 1));
    }
    const by = ['person', 'page', 'agent'].find(by => parts.some(part => states.get(part).by === by));
    return { field: `${id} ${states.get(parts[0]).number}`, value: parts.map(({ value }) => value).join(''), by };
  };
  const bare = text => text.replace(/[^\p{L}\p{N}]/gu, '').toLowerCase();
  const hold = (field, by) => {
    const state = states.get(field);
    const { value } = field;
    if (by === 'page') {
      if (value === state.value) return;
      // A page writes in its own way what was typed: "493-027".
      const now = bare(value);
      if (state.by === 'agent' && now && bare(state.value).startsWith(now)) by = 'agent';
    }
    Object.assign(state, { value, by });
    if (value) {
      untold.push(saidOf(field));
      lurqSecretsLate();
    }
  };

  // What the agent is about to write, as far as it did not come yet.
  let expected = null;
  const isAgents = ({ data, inputType }, { value }, before) => {
    if (inputType.startsWith('delete')) return before.by === 'agent';
    const isText = /^insert(Composition)?Text$/.test(inputType);
    if (!isText || !data || !expected?.startsWith(data)) return false;
    expected = expected.slice(data.length);
    // Added to what is not the agent's, the whole is not either.
    return before.by === 'agent' || before.value === '' || data.startsWith(value);
  };

  // A field is seen as it is gone to, before the page hears of it: no event tells of a shadow tree that is made.
  const comes = event => {
    const path = event.composedPath();
    for (const at of path) if (at instanceof ShadowRoot) watch(at);
    note(path[0]);
  };
  const written = event => {
    const field = event.composedPath()[0];
    if (!note(field)) return;
    const typed = isAgents(event, field, states.get(field)) ? 'agent' : 'person';
    hold(field, event.isTrusted ? typed : 'page');
  };
  // Again each time: `document.open()` takes all that hear from a window, and one that hears already does so once.
  const listen = () => {
    for (const kind of ['focusin', 'pointerdown', 'keydown', 'beforeinput']) {
      addEventListener(kind, comes, { capture: true, passive: true });
    }
    addEventListener('input', written, true);
    addEventListener('submit', look, true);
    // As it leaves. Chromium has a page that hears `pagehide`, and is closed as it goes elsewhere, keep the browser from
    // ending: about one time in six on a busy machine. An older WebKit has nothing else.
    if (globalThis.navigation) navigation.addEventListener('navigate', look);
    else addEventListener('pagehide', look, true);
  };
  const observer = new MutationObserver(all => {
    listen();
    for (const { target, attributeName, oldValue, addedNodes } of all) {
      if (attributeName && isField(target) && (says(target) || names(attributeName, oldValue))) remember(target);
      for (const node of addedNodes) {
        if (!(node instanceof Element)) continue;
        for (const at of [node, ...node.querySelectorAll('input, textarea')]) if (isField(at) && says(at)) remember(at);
      }
    }
  });
  const watched = new WeakSet();
  const watch = root => {
    if (watched.has(root)) return;
    watched.add(root);
    const attributeFilter = ['type', 'autocomplete'];
    observer.observe(root, { subtree: true, childList: true, attributeFilter, attributeOldValue: true });
  };
  const rootsIn = root => [
    root,
    ...[...root.querySelectorAll('*')].flatMap(({ shadowRoot }) => (shadowRoot ? rootsIn(shadowRoot) : [])),
  ];
  // What no event told of, the page wrote.
  const look = () => {
    for (const root of rootsIn(document)) {
      watch(root);
      root.querySelectorAll('input, textarea').forEach(note);
    }
    for (const field of held()) hold(field, 'page');
  };
  listen();
  look();

  const isSeen = (at, boxes, whole) =>
    at.checkVisibility({ visibilityProperty: true, checkVisibilityCSS: true }) &&
    [...boxes].some(({ left, top, right, bottom, width, height }) =>
      width > 0 && height > 0 && (whole || (right > 0 && bottom > 0 && left < innerWidth && top < innerHeight)));
  const shownBy = at => {
    if (at instanceof HTMLSelectElement) return at.selectedOptions[0]?.label;
    return isField(at) && at.type !== 'password' ? at.value || at.placeholder : null;
  };
  // Letters may each be in an element of their own, so they are told in their order.
  const textsIn = (root, whole) => {
    const [texts, range] = [[], document.createRange()];
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const at = walk.currentNode;
      const isText = at instanceof Text;
      const text = isText ? at.data.trim() : shownBy(at);
      if (!text) continue;
      if (isText) range.selectNodeContents(at);
      const box = isText ? (at.parentElement ?? root.host) : at;
      if (box && isSeen(box, (isText ? range : at).getClientRects(), whole)) texts.push(text);
    }
    return texts;
  };

  Object.assign(globalThis, {
    // `whole` is asked for a picture: of all, or of what is in view. Without one it is null.
    lurqHeld: whole => {
      look();
      const isPicture = whole !== null;
      const fields = held().filter(field => field.isConnected && field.value).map(field => ({
        ...saidOf(field),
        number: states.get(field).number,
        node: globalThis.lurqNumber?.(field) ?? null,
        seen: isPicture && isSeen(field, field.getClientRects(), whole),
      }));
      return { fields, texts: isPicture ? rootsIn(document).flatMap(root => textsIn(root, whole)) : [] };
    },
    lurqField: number => held().find(field => states.get(field).number === number),
    lurqAgentWrites: text => {
      look();
      expected = text;
    },
  });
})()
