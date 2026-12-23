// What Lightweight Charts needs of a browser, and nothing else: elements that keep their style and
// place, canvases that write down what is drawn on them, events and timers. The app draws what was
// written down, so there is no browser.
"use strict";
{
  const px = (text) => parseFloat(text) || 0;

  // "#rgb", "#rrggbb" and "#rrggbbaa" to "rgb(…)" or "rgba(…)"; anything else stays as it is.
  const rgb = (color) => {
    if (!/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(color)) return color;
    const full = color.length === 4 ? color.replace(/[0-9a-f]/gi, "$&$&") : color;
    const [r, g, b, a] = full.slice(1).match(/../g).map((part) => parseInt(part, 16));
    return a === undefined ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${(a / 255).toFixed(3)})`;
  };

  class Target {
    #listeners = new Map();
    addEventListener(type, listener, options) {
      const all = this.#listeners.get(type) ?? [];
      all.push({ listener, once: options?.once === true });
      this.#listeners.set(type, all);
    }
    removeEventListener(type, listener) {
      const all = this.#listeners.get(type) ?? [];
      this.#listeners.set(type, all.filter((entry) => entry.listener !== listener));
    }
    dispatchEvent(event) {
      for (const entry of [...(this.#listeners.get(event.type) ?? [])]) {
        if (entry.once) this.removeEventListener(event.type, entry.listener);
        if (typeof entry.listener === "function") entry.listener.call(this, event);
        else entry.listener.handleEvent(event);
      }
      return !event.defaultPrevented;
    }
  }

  class Element extends Target {
    constructor(name) {
      super();
      this.tagName = name.toUpperCase();
      this.childNodes = [];
      this.parentElement = null;
      this.style = { setProperty(key, value) { this[key] = value; }, removeProperty(key) { delete this[key]; } };
      this.classList = { add() {}, remove() {}, contains: () => false };
      this.x = 0;
      this.y = 0;
    }
    get ownerDocument() { return document; }
    get children() { return this.childNodes; }
    get firstChild() { return this.childNodes[0] ?? null; }
    get parentNode() { return this.parentElement; }
    get clientWidth() { return this.width_(); }
    get clientHeight() { return this.height_(); }
    get offsetWidth() { return this.width_(); }
    get offsetHeight() { return this.height_(); }
    setAttribute(key, value) { this[key] = value; }
    getAttribute(key) { return this[key] ?? null; }
    appendChild(child) { return this.insertBefore(child, null); }
    insertBefore(child, before) {
      child.parentElement?.removeChild(child);
      const at = before ? this.childNodes.indexOf(before) : -1;
      this.childNodes.splice(at < 0 ? this.childNodes.length : at, 0, child);
      child.parentElement = this;
      return child;
    }
    removeChild(child) {
      this.childNodes = this.childNodes.filter((node) => node !== child);
      child.parentElement = null;
      return child;
    }
    remove() { this.parentElement?.removeChild(this); }
    contains(other) {
      for (let node = other; node; node = node.parentElement) if (node === this) return true;
      return false;
    }
    width_() { return px(this.style.width) || Math.max(0, ...this.childNodes.map((node) => node.width_())); }
    height_() { return px(this.style.height) || Math.max(0, ...this.childNodes.map((node) => node.height_())); }
    getClientRects() { return [this.getBoundingClientRect()]; }
    getBoundingClientRect() {
      place();
      const [width, height] = [this.width_(), this.height_()];
      return { x: this.x, y: this.y, left: this.x, top: this.y, width, height, right: this.x + width, bottom: this.y + height };
    }
  }

  // Everything a canvas is told, as [name, ...numbers and texts], until it is wiped.
  class Context {
    #saved = [];
    constructor(canvas) {
      this.canvas = canvas;
      this.log = [];
      this.changed = true;
      this.reset_();
    }
    reset_() {
      this.now = { fillStyle: "#000", strokeStyle: "#000", lineWidth: 1, font: "10px sans-serif", textAlign: "start", textBaseline: "alphabetic", lineCap: "butt", lineJoin: "miter", globalAlpha: 1, dash: [], at: [1, 1, 0, 0] };
    }
    save() { this.#saved.push({ ...this.now, at: [...this.now.at] }); }
    restore() { this.now = this.#saved.pop() ?? this.now; }
    setTransform(a, _b, _c, d, e, f) { this.now.at = [a, d, e, f]; }
    resetTransform() { this.now.at = [1, 1, 0, 0]; }
    translate(x, y) { const at = this.now.at; at[2] += x * at[0]; at[3] += y * at[1]; }
    scale(x, y) { this.now.at[0] *= x; this.now.at[1] *= y; }
    rotate() {}
    clip() {}
    x_(x) { return x * this.now.at[0] + this.now.at[2]; }
    y_(y) { return y * this.now.at[1] + this.now.at[3]; }
    box_(x, y, width, height) {
      return [this.x_(x), this.y_(y), width * this.now.at[0], height * this.now.at[1]];
    }
    covers_([x, y, width, height]) {
      return x <= 0 && y <= 0 && x + width >= this.canvas.width && y + height >= this.canvas.height;
    }
    write_(...entries) { this.log.push(...entries); this.changed = true; }
    wipe_() { if (this.log.length) { this.log = []; this.changed = true; } }
    clearRect(...box) { if (this.covers_(this.box_(...box))) this.wipe_(); }
    fillRect(...box) {
      const at = this.box_(...box);
      if (this.covers_(at)) this.wipe_();
      this.write_(["rect", this.paint_(this.now.fillStyle), ...at]);
    }
    strokeRect(x, y, width, height) { this.beginPath(); this.rect(x, y, width, height); this.stroke(); }
    paint_(paint) {
      const alpha = this.now.globalAlpha;
      return typeof paint === "string" ? [paint, alpha] : [paint.from.map((v, i) => (i % 2 ? this.y_(v) : this.x_(v))), paint.stops, alpha];
    }
    beginPath() { this.path = []; }
    moveTo(x, y) { this.path.push(["M", this.x_(x), this.y_(y)]); }
    lineTo(x, y) { this.path.push(["L", this.x_(x), this.y_(y)]); }
    bezierCurveTo(a, b, c, d, x, y) { this.path.push(["C", this.x_(a), this.y_(b), this.x_(c), this.y_(d), this.x_(x), this.y_(y)]); }
    arc(x, y, radius, from, to) { this.path.push(["A", this.x_(x), this.y_(y), radius * this.now.at[0], from, to]); }
    arcTo(a, b, c, d, radius) { this.path.push(["T", this.x_(a), this.y_(b), this.x_(c), this.y_(d), radius * this.now.at[0]]); }
    rect(...box) { this.path.push(["R", ...this.box_(...box), 0]); }
    roundRect(x, y, width, height, radii) {
      const radius = Array.isArray(radii) ? Math.max(...radii) : radii ?? 0;
      this.path.push(["R", ...this.box_(x, y, width, height), radius * this.now.at[0]]);
    }
    closePath() { this.path.push(["Z"]); }
    fill() { this.write_(["fill", this.paint_(this.now.fillStyle), this.path.slice()]); }
    stroke() {
      const { lineWidth, lineCap, lineJoin, dash, at } = this.now;
      this.write_(["stroke", this.paint_(this.now.strokeStyle), this.path.slice(), lineWidth * at[0], lineCap, lineJoin, dash.map((part) => part * at[0])]);
    }
    setLineDash(dash) { this.now.dash = [...dash]; }
    getLineDash() { return [...this.now.dash]; }
    // "bold 12px Inter" -> 12
    size_() { return parseFloat(/([\d.]+)px/.exec(this.now.font)?.[1] ?? "10"); }
    fillText(text, x, y) {
      const { textAlign, textBaseline, at, font } = this.now;
      this.write_(["text", this.paint_(this.now.fillStyle), String(text), this.x_(x), this.y_(y), this.size_() * at[1], textAlign, textBaseline, /bold|[6-9]00/.test(font)]);
    }
    measureText(text) {
      const size = this.size_();
      const width = measure_(String(text), size);
      // Inter's capitals are 0.727 high, and centered text has as much of them above as below.
      const up = this.now.textBaseline === "middle" ? 0.3635 : 0.727;
      return { width, actualBoundingBoxLeft: 0, actualBoundingBoxRight: width, actualBoundingBoxAscent: size * up, actualBoundingBoxDescent: size * (0.727 - up) };
    }
    createLinearGradient(...from) {
      const stops = [];
      return { from, stops, addColorStop: (at, color) => stops.push([at, color]) };
    }
    drawImage() {}
    getContextAttributes() { return {}; }
  }
  for (const key of ["fillStyle", "strokeStyle", "lineWidth", "font", "textAlign", "textBaseline", "lineCap", "lineJoin", "globalAlpha"]) {
    Object.defineProperty(Context.prototype, key, {
      get() { return this.now[key]; },
      set(value) { this.now[key] = value; },
    });
  }

  let made = 0;
  class Canvas extends Element {
    #width = 300;
    #height = 150;
    constructor() { super("canvas"); this.context = new Context(this); this.id = ++made; }
    getContext() { return this.context; }
    get width() { return this.#width; }
    set width(value) { this.#width = value; this.context.reset_(); this.context.wipe_(); }
    get height() { return this.#height; }
    set height(value) { this.#height = value; this.context.reset_(); this.context.wipe_(); }
    width_() { return px(this.style.width) || this.#width; }
    height_() { return px(this.style.height) || this.#height; }
  }

  const root = new Element("div");
  const page = new Target();
  const window = new Target();
  const document = Object.assign(page, {
    body: new Element("body"),
    documentElement: new Element("html"),
    defaultView: window,
    createElement: (name) => (name === "canvas" ? new Canvas() : new Element(name)),
    getElementById: () => null,
    getSelection: () => null,
  });
  document.activeElement = document.body;
  document.body.appendChild(root);

  // The chart is one table. Its rows are the panes, the lines between them, and the time scale.
  const place = () => {
    const move = (node, x, y) => {
      node.x = x + px(node.style.left);
      node.y = y + px(node.style.top);
      for (const child of node.childNodes) move(child, node.x, node.y);
    };
    const table = root.firstChild?.firstChild;
    if (!table) return;
    let y = 0;
    for (const row of table.childNodes) {
      Object.assign(row, { x: 0, y });
      let x = 0;
      for (const cell of row.childNodes) {
        move(cell, x, y);
        x += cell.width_();
      }
      y += row.height_();
    }
  };
  const canvases = (node = root) => (node instanceof Canvas ? [node] : node.childNodes.flatMap((child) => canvases(child)));

  // The library asks for the current pixel ratio this way, and to hear when it changes.
  const screen = Object.assign(new Target(), {
    matches: true,
    addListener(listener) { this.addEventListener("change", listener); },
    removeListener(listener) { this.removeEventListener("change", listener); },
  });

  // Not 0: the library ignores the mouse for half a second after a touch, and 0 is its "never".
  let now = 1000;
  let last = 0;
  let frames = new Map();
  const timers = new Map();
  const later = (work, wait = 0) => (timers.set(++last, { work, at: now + wait }), last);
  const forget = (id) => void timers.delete(id);
  Object.assign(window, {
    document,
    devicePixelRatio: 1,
    navigator: { userAgent: "", language: "en-US", userAgentData: { platform: "Windows", brands: [] } },
    requestAnimationFrame: (work) => (frames.set(++last, work), last),
    cancelAnimationFrame: (id) => void frames.delete(id),
    setTimeout: later,
    clearTimeout: forget,
    // The library learns a color's parts from here, and wants them the way browsers put them.
    getComputedStyle: (element) => ({ ...element.style, color: rgb(element.style.color ?? "") }),
    matchMedia: () => screen,
    performance: { now: () => now },
    HTMLElement: Element,
    HTMLCanvasElement: Canvas,
  });
  Object.assign(globalThis, window, { window, self: globalThis, console: { log() {}, warn() {}, error() {} } });

  let over = null;
  let held = null;
  const event = (type, x, y, more) => ({
    type, clientX: x, clientY: y, pageX: x, pageY: y, screenX: x, screenY: y, localX: x, localY: y,
    button: 0, buttons: held ? 1 : 0, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false,
    cancelable: true, defaultPrevented: false, timeStamp: now,
    preventDefault() { this.defaultPrevented = true; }, stopPropagation() {}, ...more,
  });
  const under = (x, y) => {
    place();
    return canvases().filter((canvas) => x >= canvas.x && y >= canvas.y && x < canvas.x + canvas.width_() && y < canvas.y + canvas.height_()).pop() ?? null;
  };
  // Browsers send an event to an element and then to everything around it.
  const send = (element, happened) => {
    for (let node = element; node; node = node.parentElement) node.dispatchEvent(Object.assign(happened, { target: element, currentTarget: node }));
  };
  const enter = (element, x, y) => {
    if (element === over) return;
    const chain = (node) => (node ? [node, ...chain(node.parentElement)] : []);
    const [before, after] = [chain(over), chain(element)];
    for (const node of before) if (!after.includes(node)) node.dispatchEvent(event("mouseleave", x, y, { target: node, relatedTarget: element }));
    over = element;
    for (const node of after.reverse()) if (!before.includes(node)) node.dispatchEvent(event("mouseenter", x, y, { target: node }));
  };

  globalThis.host = {
    root,
    window,
    scale(ratio) {
      window.devicePixelRatio = globalThis.devicePixelRatio = ratio;
      screen.dispatchEvent({ type: "change" });
    },
    pointer(type, x, y, more) {
      const target = type === "leave" ? null : under(x, y);
      if (type === "leave") return held ? undefined : enter(null, x, y);
      if (!held) enter(target, x, y);
      if (type === "down") held = target;
      const happened = event({ down: "mousedown", up: "mouseup", move: "mousemove", wheel: "wheel", double: "dblclick" }[type], x, y, more);
      if (held && type !== "down") {
        document.documentElement.dispatchEvent(Object.assign(happened, { target: held }));
        if (type === "up") { send(held, event("click", x, y)); held = null; enter(target, x, y); }
      } else if (target) send(target, happened);
    },
    /** Runs what is due. Answers how long until there's more to do, or -1. */
    tick(time) {
      now = 1000 + time;
      for (const [id, timer] of [...timers]) if (timer.at <= now) { timers.delete(id); timer.work(); }
      const due = frames;
      frames = new Map();
      for (const work of due.values()) work(now);
      if (frames.size) return 0;
      return timers.size ? Math.max(1, Math.min(...[...timers.values()].map((timer) => timer.at)) - now) : -1;
    },
    /** Every canvas, bottom to top, with what is on it, or null when that is the same as before. */
    drawn() {
      place();
      return JSON.stringify(canvases().map((canvas) => {
        const { id, x, y, context, parentElement } = canvas;
        const log = context.changed ? context.log : null;
        context.changed = false;
        // Each part has a second canvas over the first, for the crosshair and its labels.
        const above = canvas !== parentElement.childNodes.find((node) => node instanceof Canvas);
        return { id, x, y, width: canvas.width_(), height: canvas.height_(), above, log };
      }));
    },
    cursor: () => over?.style.cursor ?? over?.parentElement?.style.cursor ?? "",
  };
}
