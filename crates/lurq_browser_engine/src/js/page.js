// On macOS, in the page's own world before any script of it: what no event tells, and what WebKit would open by itself.
// The page's functions stay the browser's: each is wrapped in a `Proxy`. `TOKEN` and `WANTS` are given to it.
(() => {
  const { dispatchEvent, addEventListener, MessageEvent, JSON, Reflect, performance, Promise } = window;
  const [write, read] = [JSON.stringify.bind(JSON), JSON.parse.bind(JSON)];
  const tell = said => Reflect.apply(dispatchEvent, window, [new MessageEvent(TOKEN, { data: write(said) })]);
  const hear = (what, does) =>
    Reflect.apply(addEventListener, window, [TOKEN + what, event => {
      event.stopImmediatePropagation();
      does(read(event.data), event.target);
    }, true]);
  const wrap = (owner, name, apply) => {
    if (typeof owner?.[name] === 'function') owner[name] = new Proxy(owner[name], { apply });
  };

  // What the page asks of the network by itself: an act is over once it is.
  let last = 0;
  const now = () => (performance.timeOrigin + performance.now()) / 1000;
  // `performance` goes its own way from the document's start, and the app knows the system's clock alone.
  const { now: today } = Date;
  const begin = (type, method, url) => {
    const requestId = `${++last}`;
    const at = { timestamp: now(), wallTime: today() / 1000 };
    tell({ cdp: [['Network.requestWillBeSent', { requestId, request: { method, url }, type, ...at }]] });
    return requestId;
  };
  const end = (requestId, status, bytes) =>
    tell({
      cdp: [
        ['Network.responseReceived', { requestId, response: { status } }],
        ['Network.loadingFinished', { requestId, encodedDataLength: bytes, timestamp: now() }],
      ],
    });
  const fail = (requestId, errorText) =>
    tell({ cdp: [['Network.loadingFailed', { requestId, errorText, timestamp: now() }]] });
  const whole = address => {
    try {
      return new URL(address, document.baseURI).href;
    } catch {
      return `${address}`;
    }
  };
  const long = text => (text === null || text === '' ? null : Number(text));
  wrap(window, 'fetch', (target, self, args) => {
    const [what, how] = args;
    const isRequest = what instanceof Request;
    const method = `${how?.method ?? (isRequest ? what.method : 'GET')}`.toUpperCase();
    const answer = Reflect.apply(target, self, args);
    const number = begin('Fetch', method, whole(isRequest ? what.url : what));
    answer.then(
      said => end(number, said.status, long(said.headers.get('content-length'))),
      error => fail(number, `${error}`),
    );
    return answer;
  });
  const asked = new WeakMap();
  wrap(XMLHttpRequest.prototype, 'open', (target, self, args) => {
    asked.set(self, { method: `${args[0]}`.toUpperCase(), address: whole(args[1]) });
    return Reflect.apply(target, self, args);
  });
  wrap(XMLHttpRequest.prototype, 'send', (target, self, args) => {
    const { method, address } = asked.get(self) ?? {};
    const number = method && begin('XHR', method, address);
    if (number) {
      const over = () => (self.status ? end(number, self.status, null) : fail(number, 'it did not come'));
      Reflect.apply(addEventListener, self, ['loadend', over, { once: true }]);
    }
    return Reflect.apply(target, self, args);
  });

  // The console, as the DevTools protocol would tell it.
  const nameOf = value => value?.constructor?.name || 'Object';
  const short = value => {
    if (value === null || typeof value !== 'object') return typeof value === 'function' ? 'function' : `${String(value)}`;
    return Array.isArray(value) ? `Array(${value.length})` : nameOf(value);
  };
  const preview = (value, most) => {
    const names = Object.keys(value);
    const properties = names.slice(0, most).map(name => ({ name, value: short(value[name]) }));
    return { properties, overflow: names.length > most, subtype: Array.isArray(value) ? 'array' : undefined };
  };
  const remote = value => {
    const type = typeof value;
    if (value === null) return { type: 'object', subtype: 'null', value: null };
    if (type === 'string' || type === 'boolean' || (type === 'number' && isFinite(value))) return { type, value };
    if (type === 'undefined') return { type };
    if (type !== 'object') return { type, description: String(value) };
    if (value instanceof Error) {
      return { type, subtype: 'error', description: `${value}\n${value.stack ?? ''}`.trimEnd() };
    }
    if (value instanceof Node) return { type, subtype: 'node', description: value.nodeName.toLowerCase() };
    return { type, description: short(value), preview: preview(value, Array.isArray(value) ? 100 : 5) };
  };
  const safely = value => {
    try {
      return remote(value);
    } catch {
      return { type: 'object', description: 'Object' };
    }
  };
  const callFrames = stack => {
    for (const line of `${stack}`.split('\n')) {
      const [, url, at, column] = line.match(/([a-z][\w+.-]*:\S*?):(\d+):(\d+)$/i) ?? [];
      if (url && !url.startsWith('user-script')) return [{ url, lineNumber: at - 1, columnNumber: column - 1 }];
    }
    return [];
  };
  if (WANTS.console) {
    const kinds = { log: 'log', info: 'info', debug: 'debug', warn: 'warning', error: 'error', trace: 'trace', dir: 'dir' };
    const said = (type, args) =>
      tell({ cdp: [['Runtime.consoleAPICalled',
        { type, args: args.map(safely), stackTrace: { callFrames: callFrames(new Error().stack) } }]] });
    for (const [name, type] of Object.entries(kinds)) {
      wrap(console, name, (target, self, args) => {
        said(type, args);
        return Reflect.apply(target, self, args);
      });
    }
    wrap(console, 'assert', (target, self, args) => {
      if (!args[0]) said('assert', args.length > 1 ? args.slice(1) : ['console.assert']);
      return Reflect.apply(target, self, args);
    });
  }
  if (WANTS.errors) {
    const thrown = (what, at) => {
      const exception = what instanceof Error ? safely(what) : { description: `${at?.message ?? String(what)}` };
      const [from] = what instanceof Error ? callFrames(what.stack) : [];
      const place = at?.filename
        ? { url: at.filename, lineNumber: at.lineno - 1, columnNumber: at.colno - 1 }
        : (from ?? {});
      tell({ cdp: [['Runtime.exceptionThrown', { exceptionDetails: { exception, ...place } }]] });
    };
    Reflect.apply(addEventListener, window, ['error', event => {
      if (event instanceof ErrorEvent) return thrown(event.error, event);
      const address = event.target?.src ?? event.target?.href;
      if (address) tell({ cdp: [['Log.entryAdded', { entry: { level: 'error', text: 'Failed to load', url: address } }]] });
    }, true]);
    Reflect.apply(addEventListener, window, ['unhandledrejection', event => thrown(event.reason)]);
  }

  // An input of files that is in no document is pressed by a script alone, and no event of that reaches the window.
  for (const opens of ['click', 'showPicker']) {
    wrap(HTMLInputElement.prototype, opens, (target, self, args) => {
      if (self instanceof HTMLInputElement && self.type === 'file' && (opens !== 'click' || !self.isConnected)) {
        tell({ file: self.accept });
      }
      return Reflect.apply(target, self, args);
    });
  }
  if (WANTS.muted) {
    wrap(HTMLMediaElement.prototype, 'play', (target, self, args) => {
      self.muted = true;
      return Reflect.apply(target, self, args);
    });
  }

  // WebKit would show a menu of the system's where a page wants to read the clipboard. The app is asked.
  const clips = new Map();
  const clip = () =>
    new Promise((give, refuse) => {
      clips.set(++last, { give, refuse });
      tell({ clip: last });
    });
  hear('clip', ({ number, text }) => {
    const { give, refuse } = clips.get(number) ?? {};
    clips.delete(number);
    if (text === null) refuse?.(new DOMException('Read permission denied.', 'NotAllowedError'));
    else give?.(text);
  });
  if (window.Clipboard) {
    wrap(Clipboard.prototype, 'readText', clip);
    wrap(Clipboard.prototype, 'read', () =>
      clip().then(text => [new ClipboardItem({ 'text/plain': new Blob([text], { type: 'text/plain' }) })]));
  }

  // The whole screen is the app's to give: what wants it takes all of the page, over all else.
  let full = null;
  const changed = (element, name) => {
    for (const kind of [name, `webkit${name}`]) {
      const at = element.isConnected ? element : document;
      at.dispatchEvent(new Event(kind, { bubbles: true, composed: true }));
    }
  };
  const FILLS = {
    position: 'fixed', inset: '0', width: '100%', height: '100%', 'max-width': 'none', 'max-height': 'none',
    margin: '0', border: '0', padding: '0', 'object-fit': 'contain', 'box-sizing': 'border-box',
  };
  const leave = () => {
    if (!full) return Promise.resolve();
    const { element, style, popover } = full;
    full = null;
    if (element !== document.documentElement) {
      try {
        element.hidePopover();
      } catch {}
      for (const [name, was] of [['popover', popover], ['style', style]]) {
        if (was === null) element.removeAttribute(name);
        else element.setAttribute(name, was);
      }
    }
    tell({ full: false });
    changed(element, 'fullscreenchange');
    return Promise.resolve();
  };
  const enter = element => {
    if (full) leave();
    full = { element, style: element.getAttribute('style'), popover: element.getAttribute('popover') };
    if (element !== document.documentElement) {
      for (const [name, value] of Object.entries(FILLS)) element.style.setProperty(name, value, 'important');
      const { backgroundColor } = getComputedStyle(element);
      if (/^rgba\(.*, 0\)$/.test(backgroundColor)) element.style.setProperty('background-color', '#000', 'important');
      element.setAttribute('popover', 'manual');
      element.showPopover();
    }
    tell({ full: true });
    changed(element, 'fullscreenchange');
  };
  const wants = {
    requestFullscreen() {
      if (!this.isConnected || !navigator.userActivation.isActive) {
        changed(this, 'fullscreenerror');
        return Promise.reject(new TypeError('Fullscreen request denied'));
      }
      enter(this);
      return Promise.resolve();
    },
  }.requestFullscreen;
  const define = (owner, name, how) => Object.defineProperty(owner, name, { configurable: true, enumerable: true, ...how });
  for (const name of ['requestFullscreen', 'webkitRequestFullscreen', 'webkitRequestFullScreen']) {
    define(Element.prototype, name, { writable: true, value: wants });
  }
  for (const name of ['webkitEnterFullscreen', 'webkitEnterFullScreen']) {
    define(HTMLVideoElement.prototype, name, { writable: true, value: wants });
  }
  for (const name of ['exitFullscreen', 'webkitExitFullscreen', 'webkitCancelFullScreen']) {
    define(Document.prototype, name, { writable: true, value: () => leave() });
  }
  for (const name of ['fullscreenElement', 'webkitFullscreenElement', 'webkitCurrentFullScreenElement']) {
    define(Document.prototype, name, { get: () => full?.element ?? null });
  }
  for (const name of ['fullscreenEnabled', 'webkitFullscreenEnabled']) define(Document.prototype, name, { get: () => true });
  define(Document.prototype, 'webkitIsFullScreen', { get: () => full !== null });
  Reflect.apply(addEventListener, window, ['keydown', event => {
    if (full && event.isTrusted && event.key === 'Escape') leave();
  }, true]);
  hear('full', (on, frame) => {
    if (!(frame instanceof Element)) leave();
    else if (on) enter(frame);
    else if (full?.element === frame) leave();
  });
})();
