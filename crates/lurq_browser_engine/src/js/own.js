// On macOS, in a world of its own in every document: WebKit tells an app little of what goes on in a page, and this
// tells the rest. `TOKEN` and `WANTS` are given to it.
(() => {
  if (globalThis.lurqSay) return;
  const id = `${performance.timeOrigin} ${Math.random()}`;
  const say = said => webkit.messageHandlers.lurq.postMessage(JSON.stringify({ of: id, ...said }));
  Object.assign(globalThis, { lurqSay: say, lurqId: id });
  const isTop = window === top;
  say({ here: true });
  addEventListener('pageshow', event => event.persisted && say({ here: true }));
  addEventListener('pagehide', () => say({ gone: true }));

  // What the worlds of a page's frames tell each other. They hear it before the page does, and it never does.
  const across = (to, said) => to.postMessage({ [TOKEN]: said }, '*');
  const framesIn = root => [
    ...root.querySelectorAll('iframe, frame, object, embed'),
    ...[...root.querySelectorAll('*')].flatMap(({ shadowRoot }) => (shadowRoot ? framesIn(shadowRoot) : [])),
  ];
  const waits = new Map();
  let last = 0;
  // Where this frame is in the page, in CSS pixels, with what else the frame around it says.
  const place = () => {
    if (isTop) return { at: [0, 0] };
    return new Promise(told => {
      waits.set(++last, told);
      setTimeout(told, 500, null);
      across(parent, { place: last });
    });
  };
  const around = async () => (await place())?.at;
  addEventListener('message', async event => {
    const said = event.data?.[TOKEN];
    if (!said) return;
    event.stopImmediatePropagation();
    if ('placed' in said) {
      waits.get(said.placed)?.(said);
      return waits.delete(said.placed);
    }
    const frame = framesIn(document).find(frame => frame.contentWindow === event.source);
    if (!frame) return;
    if ('full' in said) {
      frame.dispatchEvent(new MessageEvent(`${TOKEN}full`, { data: JSON.stringify(said.full), bubbles: true }));
    } else {
      const at = await around();
      const box = frame.getBoundingClientRect();
      const style = getComputedStyle(frame);
      const within = at && [
        at[0] + box.left + parseFloat(style.borderLeftWidth) + parseFloat(style.paddingLeft),
        at[1] + box.top + parseFloat(style.borderTopWidth) + parseFloat(style.paddingTop),
      ];
      across(event.source, { placed: said.place, at: within, by: [id, globalThis.lurqNumber?.(frame) ?? null] });
    }
  }, true);

  // `lurq_browser` asks by these for its agent, and says the numbers of nodes.
  Object.assign(globalThis, { lurqAround: around, lurqWithin: async () => (isTop ? null : (await place())?.by) });

  // `js/fields.js` asks by this. Where a field is takes a while to learn, and what was asked since is what holds.
  let asks = 0;
  const placed = async (said, box) => {
    const number = ++asks;
    const at = box && (await around());
    if (number !== asks || (box && !at)) return;
    say({ ...said, box: box && [at[0] + box.left, at[1] + box.top, box.width, box.height] });
  };
  globalThis.lurqAsk = text => {
    const ask = JSON.parse(text);
    placed({ ask }, ask.options?.length === 0 ? null : lurqPlace(ask.number)?.getBoundingClientRect());
  };

  const isText = field =>
    field instanceof HTMLTextAreaElement ||
    (field instanceof HTMLInputElement &&
      ['text', 'search', 'url', 'tel', 'email', 'password', 'number'].includes(field.type));
  const isEditable = at => isText(at) || at?.isContentEditable === true;
  const overText = (at, x, y) => {
    const range = document.caretRangeFromPoint?.(x, y);
    if (range?.startContainer.nodeType !== Node.TEXT_NODE || !at.contains(range.startContainer)) return false;
    if (getComputedStyle(at).webkitUserSelect === 'none') return false;
    const whole = document.createRange();
    whole.selectNodeContents(range.startContainer);
    return [...whole.getClientRects()].some(
      box => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom,
    );
  };
  const cursorAt = event => {
    const at = event.composedPath()[0];
    if (!(at instanceof Element)) return 'default';
    const said = getComputedStyle(at).cursor.split(',').at(-1).trim();
    if (said !== 'auto') return said;
    return isEditable(at) || overText(at, event.clientX, event.clientY) ? 'text' : 'default';
  };
  let cursor = null;
  addEventListener('mousemove', event => {
    const now = cursorAt(event);
    if (now !== cursor) say({ cursor: (cursor = now) });
  }, { capture: true, passive: true });
  // Over a frame within, or out of this one, another says it.
  addEventListener('mouseout', () => (cursor = null), { capture: true, passive: true });

  // After whatever the page itself does with the event.
  const after = (event, does, otherwise) => {
    const over = new AbortController();
    for (const node of event.composedPath()) {
      node.addEventListener(event.type, () => {
        if (!event.cancelBubble && node !== window) return;
        over.abort();
        if (event.defaultPrevented) return otherwise?.();
        event.preventDefault();
        does();
      }, { signal: over.signal });
    }
  };
  // What is written next waits for the key. The menus of an app do the commands on a Mac, and a page has none.
  addEventListener('keydown', event => {
    if (!event.isTrusted) return;
    const isCommand = event.metaKey && !event.ctrlKey && !event.altKey && /^Key[ABCIUVXZ]$/.test(event.code);
    const came = () => say({ key: true });
    if (isCommand) after(event, () => say({ command: [event.code, event.shiftKey] }), came);
    else came();
  }, true);
  addEventListener('mouseup', event => event.isTrusted && say({ pressed: true }), true);
  addEventListener('contextmenu', event => {
    if (!event.isTrusted) return;
    const path = event.composedPath().filter(node => node instanceof Element);
    after(event, () => {
      const link = path.find(node => (node instanceof HTMLAnchorElement || node instanceof HTMLAreaElement) && node.href);
      const source = path.find(node => node instanceof HTMLImageElement || node instanceof HTMLMediaElement);
      const field = path.find(isEditable);
      const chosen = isText(field) ? field.value.slice(field.selectionStart, field.selectionEnd) : `${getSelection()}`;
      const menu = {
        link: link?.href ?? null,
        source: source ? source.currentSrc || source.src : null,
        image: source instanceof HTMLImageElement,
        selection: chosen,
        editable: Boolean(field) && !field.readOnly && !field.disabled,
      };
      placed({ menu }, new DOMRect(event.clientX, event.clientY, 0, 0));
    });
  }, true);

  addEventListener('click', event => {
    const input = event.composedPath()[0];
    if (input instanceof HTMLInputElement && input.type === 'file') say({ file: input.accept });
  }, true);

  // What `js/page.js` tells, in the page's own world.
  addEventListener(TOKEN, event => {
    event.stopImmediatePropagation();
    const said = JSON.parse(event.data);
    if ('full' in said && !isTop) across(parent, said);
    else say(said);
  }, true);
  globalThis.lurqTell = (what, data) =>
    dispatchEvent(new MessageEvent(`${TOKEN}${what}`, { data: JSON.stringify(data) }));

  if (WANTS.background && isTop) {
    const isClear = at => !at || /^rgba\(.*, 0\)$/.test(getComputedStyle(at).backgroundColor);
    const color = () => {
      const [root, body] = [document.documentElement, document.body];
      const isBare = [root, body].every(at => isClear(at) && (!at || getComputedStyle(at).backgroundImage === 'none'));
      if (isBare && root) root.style.backgroundColor = WANTS.background;
    };
    for (const kind of ['DOMContentLoaded', 'load']) addEventListener(kind, color);
  }
  if (WANTS.muted) {
    const hush = event => {
      if (event.target instanceof HTMLMediaElement && !event.target.muted) event.target.muted = true;
    };
    for (const kind of ['play', 'playing', 'volumechange']) addEventListener(kind, hush, true);
  }
  if (!WANTS.network) return;

  // The page's own requests are told by `js/page.js`, and these by the browser.
  const KINDS = {
    script: 'Script', link: 'Stylesheet', css: 'Stylesheet', img: 'Image', image: 'Image', input: 'Image',
    video: 'Media', audio: 'Media', iframe: 'Document', frame: 'Document', beacon: 'Ping',
  };
  const seen = new Set();
  let number = 0;
  const told = ({ address, kind, from, to, status, bytes, failed }) => {
    const [requestId, second] = [`own ${++number}`, time => (performance.timeOrigin + time) / 1000];
    // By the system's clock, as `js/page.js` has it: what is over is told by how long ago it began.
    const wallTime = (Date.now() - (performance.now() - from)) / 1000;
    const cdp = [['Network.requestWillBeSent',
      { requestId, request: { method: 'GET', url: address }, type: kind, timestamp: second(from), wallTime }]];
    if (failed) {
      cdp.push(['Network.loadingFailed', { requestId, errorText: failed, timestamp: second(to) }]);
    } else {
      cdp.push(['Network.responseReceived', { requestId, response: { status, url: address } }]);
      cdp.push(['Network.loadingFinished', { requestId, encodedDataLength: bytes, timestamp: second(to) }]);
    }
    say({ cdp });
  };
  addEventListener('error', event => {
    const at = event.target;
    const address = at instanceof Element && (at.currentSrc || at.src || at.href);
    if (!address || seen.has(address)) return;
    seen.add(address);
    const now = performance.now();
    told({ address, kind: KINDS[at.localName] ?? 'Other', from: now, to: now, failed: 'it did not load' });
  }, true);
  const entry = (entry, kind) => {
    if (seen.has(entry.name)) return;
    told({
      address: entry.name, kind, from: entry.startTime, to: entry.responseEnd, status: entry.responseStatus ?? 0,
      bytes: entry.transferSize ?? 0,
    });
  };
  const read = all => {
    for (const one of all) {
      if (!['fetch', 'xmlhttprequest'].includes(one.initiatorType)) entry(one, KINDS[one.initiatorType] ?? 'Other');
    }
  };
  new PerformanceObserver(list => read(list.getEntries())).observe({ type: 'resource', buffered: true });
  addEventListener('load', () => {
    const [document] = performance.getEntriesByType('navigation');
    if (document && isTop && /^https?:/.test(document.name)) entry(document, 'Document');
  });
})();
