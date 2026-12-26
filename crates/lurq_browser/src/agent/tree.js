// A document as an agent reads it, told as Chromium's `Accessibility.getFullAXTree` tells it, for WebKit has none. A
// node keeps its number for as long as it is there.
(() => {
  if (globalThis.lurqRead) return;
  const numbers = new WeakMap();
  const nodes = new Map();
  const numberOf = node => {
    if (!numbers.has(node)) {
      numbers.set(node, nodes.size + 1);
      nodes.set(nodes.size + 1, new WeakRef(node));
    }
    return numbers.get(node);
  };

  const FIELDS = {
    button: 'button', submit: 'button', reset: 'button', image: 'button', file: 'button', checkbox: 'checkbox',
    radio: 'radio', range: 'slider', number: 'spinbutton', search: 'searchbox', date: 'Date', time: 'InputTime',
    'datetime-local': 'DateTime', color: 'ColorWell',
  };
  const ROLES = {
    button: 'button', summary: 'button', textarea: 'textbox', option: 'option', optgroup: 'group', img: 'image',
    svg: 'image', h1: 'heading', h2: 'heading', h3: 'heading', h4: 'heading', h5: 'heading', h6: 'heading',
    ul: 'list', ol: 'list', menu: 'list', li: 'listitem', dt: 'term', dd: 'definition', table: 'table', tr: 'row',
    td: 'cell', th: 'columnheader', caption: 'caption', nav: 'navigation', main: 'main', aside: 'complementary',
    article: 'article', p: 'paragraph', blockquote: 'blockquote', figure: 'figure', dialog: 'dialog',
    details: 'group', fieldset: 'group', address: 'group', hr: 'separator', progress: 'progressbar', meter: 'meter',
    output: 'status', video: 'Video', audio: 'Audio', canvas: 'Canvas', iframe: 'Iframe', frame: 'Iframe',
    object: 'Iframe', embed: 'Iframe', label: 'LabelText', strong: 'strong', em: 'emphasis',
  };
  // Named by what is in them.
  const NAMED = new Set([
    'button', 'link', 'heading', 'option', 'checkbox', 'radio', 'switch', 'tab', 'menuitem', 'menuitemcheckbox',
    'menuitemradio', 'treeitem', 'cell', 'gridcell', 'columnheader', 'rowheader', 'tooltip',
  ]);
  // What a person never sees of a page.
  const NEVER = new Set(['script', 'style', 'template', 'noscript', 'head', 'title', 'meta', 'link', 'datalist']);
  const WRITTEN = new Set(['textbox', 'searchbox', 'combobox', 'spinbutton', 'Date', 'InputTime', 'DateTime', 'ColorWell']);

  const isWritten = at =>
    at.isContentEditable && !at.parentElement?.isContentEditable && at !== document.documentElement;
  const roleOf = at => {
    const said = at.getAttribute('role')?.trim().split(/\s+/)[0].toLowerCase();
    if (said) return { img: 'image', presentation: 'none' }[said] ?? said;
    const kind = at.localName;
    if (kind === 'a' || kind === 'area') return at.href ? 'link' : 'generic';
    if (kind === 'input') return at.list && !FIELDS[at.type] ? 'combobox' : FIELDS[at.type] ?? 'textbox';
    if (kind === 'select') return at.multiple || at.size > 1 ? 'listbox' : 'combobox';
    if (kind === 'img' && at.getAttribute('alt') === '') return 'none';
    if (kind === 'section' || kind === 'form') return ownName(at) ? { section: 'region', form: 'form' }[kind] : 'generic';
    if (kind === 'header' || kind === 'footer') {
      const isOfPage = !at.parentElement?.closest('article, aside, main, nav, section');
      return isOfPage ? { header: 'banner', footer: 'contentinfo' }[kind] : 'generic';
    }
    return ROLES[kind] ?? (isWritten(at) ? 'textbox' : 'generic');
  };

  const flat = text => text.replace(/\s+/g, ' ').trim();
  const childrenOf = at => {
    if (at instanceof HTMLSlotElement) {
      const given = at.assignedNodes({ flatten: true });
      if (given.length) return given;
    }
    return [...(at.shadowRoot ?? at).childNodes];
  };
  const isHidden = at =>
    NEVER.has(at.localName) || at.getAttribute('aria-hidden') === 'true' || at.closest('[inert]') !== null;
  // What is within one that is not drawn is not either. The options of a closed list are told of, as Chromium does.
  const isDrawn = at =>
    ['option', 'optgroup'].includes(at.localName) || getComputedStyle(at).display === 'contents' || at.checkVisibility();
  const isSeen = at => getComputedStyle(at).visibility === 'visible';

  // All that is said in it, as one line, but for one within: a field is not named by its own value.
  const textOf = (at, but) => {
    if (at === but) return ' ';
    if (at.nodeType === Node.TEXT_NODE) return at.data;
    if (!(at instanceof Element) || isHidden(at)) return '';
    const own = at.getAttribute('aria-label') || at.getAttribute('alt');
    if (own) return ` ${own} `;
    if (at instanceof HTMLInputElement) return ['hidden', 'password'].includes(at.type) ? '' : ` ${at.value} `;
    if (at instanceof HTMLSelectElement) return ` ${at.selectedOptions[0]?.label ?? ''} `;
    const within = childrenOf(at).filter(child => !(child instanceof Element) || isDrawn(child))
      .map(child => textOf(child, but)).join('');
    return getComputedStyle(at).display.startsWith('inline') ? within : ` ${within} `;
  };
  const byIds = (at, name) => {
    const ids = at.getAttribute(name)?.trim().split(/\s+/) ?? [];
    return flat(ids.map(id => at.getRootNode().getElementById?.(id)).filter(Boolean).map(named => textOf(named)).join(' '));
  };
  const ownName = at => byIds(at, 'aria-labelledby') || flat(at.getAttribute('aria-label') ?? '');
  const nameOf = (at, role) => {
    const own = ownName(at);
    if (own) return own;
    const kind = at.localName;
    const part = name => flat([...at.children].filter(child => child.localName === name).map(child => textOf(child)).join(' '));
    if (kind === 'input' && ['button', 'submit', 'reset'].includes(at.type)) {
      return at.value || { submit: 'Submit', reset: 'Reset' }[at.type] || '';
    }
    if (kind === 'option' || kind === 'optgroup') return flat(at.label);
    const labels = at.labels?.length ? flat([...at.labels].map(label => textOf(label, at)).join(' ')) : '';
    const native = labels || flat(at.getAttribute('alt') ?? '') ||
      { fieldset: () => part('legend'), table: () => part('caption'), figure: () => part('figcaption'),
        svg: () => part('title') }[kind]?.();
    const within = NAMED.has(role) ? flat(textOf(at)) : '';
    return native || within || flat(at.title ?? '') || flat(at.placeholder ?? '');
  };

  const valueOf = (at, role) => {
    const said = at.getAttribute('aria-valuetext') ?? at.getAttribute('aria-valuenow');
    if (said !== null) return said;
    if (at instanceof HTMLSelectElement) return role === 'combobox' ? flat(at.selectedOptions[0]?.label ?? '') : null;
    if (at instanceof HTMLInputElement) {
      if (at.type === 'password') return '•'.repeat(at.value.length);
      return WRITTEN.has(role) || role === 'slider' ? at.value : null;
    }
    if (at instanceof HTMLTextAreaElement) return at.value;
    if (at instanceof HTMLProgressElement || at instanceof HTMLMeterElement) return `${at.value}`;
    return WRITTEN.has(role) && at.isContentEditable ? flat(at.innerText) : null;
  };

  const focused = () => {
    let at = document.activeElement;
    while (at?.shadowRoot?.activeElement) at = at.shadowRoot.activeElement;
    return at === document.body ? null : at;
  };
  const statesOf = (at, role, focus) => {
    const aria = name => at.getAttribute(`aria-${name}`);
    const states = [];
    const is = (name, value) => value !== null && value !== undefined && states.push({ name, value: { value } });
    const only = (name, value) => value && is(name, true);
    only('focused', at === focus);
    only('disabled', at.matches(':disabled') || aria('disabled') === 'true');
    if (at instanceof HTMLInputElement && ['checkbox', 'radio'].includes(at.type)) {
      is('checked', at.indeterminate ? 'mixed' : `${at.checked}`);
    } else {
      is('checked', aria('checked'));
    }
    is('pressed', aria('pressed'));
    only('selected', at instanceof HTMLOptionElement ? at.selected : aria('selected') === 'true');
    is('expanded', at.localName === 'summary' ? `${Boolean(at.parentElement?.open)}` : aria('expanded'));
    only('required', at.required || aria('required') === 'true');
    only('readonly', (WRITTEN.has(role) && at.readOnly) || aria('readonly') === 'true');
    only('invalid', ![null, 'false'].includes(aria('invalid')) || (at.willValidate && !at.validity.valid));
    return states;
  };

  // The text of these is their value.
  const isWhole = at =>
    at instanceof HTMLInputElement || at instanceof HTMLTextAreaElement || at.localName === 'svg' || isWritten(at);

  const read = () => {
    const [told, focus] = [[], focused()];
    let texts = 0;
    const tell = (id, node) => told.push({ nodeId: id, ...node });
    // Those within that are told of, by what they are told by.
    const idsOf = at => childrenOf(at).flatMap(child => {
      if (child.nodeType === Node.TEXT_NODE) {
        const text = flat(child.data);
        if (!text || !isSeen(at)) return [];
        const id = `text ${++texts}`;
        tell(id, { role: { value: 'StaticText' }, name: { value: text } });
        return [id];
      }
      if (!(child instanceof Element) || isHidden(child) || !isDrawn(child)) return [];
      const role = roleOf(child);
      const childIds = isWhole(child) ? [] : idsOf(child);
      const name = nameOf(child, role);
      if (role === 'generic' || role === 'none' || !isSeen(child) || (child.localName === 'svg' && !name)) return childIds;
      const number = numberOf(child);
      tell(`${number}`, {
        backendDOMNodeId: number, role: { value: role }, name: { value: name },
        value: { value: valueOf(child, role) }, properties: statesOf(child, role, focus), childIds,
      });
      return [`${number}`];
    });
    const childIds = document.documentElement ? idsOf(document) : [];
    return { nodes: [{ nodeId: 'root', role: { value: 'RootWebArea' }, childIds }, ...told] };
  };

  const nodeOf = number => {
    const node = nodes.get(number)?.deref();
    if (!node?.isConnected) throw new Error('the node is there no more: read the page again');
    return node;
  };

  Object.assign(globalThis, {
    lurqNumber: numberOf,
    lurqRead: read,
    // Calls a function on a node.
    lurqRun: (number, does, given) => {
      try {
        return { said: does.apply(nodeOf(number), given) ?? null };
      } catch (thrown) {
        return { thrown: `${thrown?.message ?? thrown}` };
      }
    },
    // The middle of a node, brought into view, in CSS pixels of the page.
    lurqMiddle: async number => {
      try {
        const node = nodeOf(number);
        node.scrollIntoViewIfNeeded(true);
        const boxes = [...node.getClientRects()].filter(box => box.width > 0 && box.height > 0);
        if (!boxes.length) throw new Error('the node has no box');
        const [left, top] = (await lurqAround()) ?? [0, 0];
        return { said: [left + boxes[0].left + boxes[0].width / 2, top + boxes[0].top + boxes[0].height / 2] };
      } catch (thrown) {
        return { thrown: thrown.message };
      }
    },
  });
})()
