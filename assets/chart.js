// The price chart: candles or a line, indicators computed by the server, and drawings.
"use strict";

(() => {
  const root = document.querySelector("[data-chart]");
  if (!root) return;
  const { text, store, formatNumber, element } = window.RustyStock;
  const $ = (selector) => root.querySelector(selector);
  const $$ = (selector) => [...root.querySelectorAll(selector)];

  const symbol = root.dataset.chart;
  const canvas = $("canvas");
  const pen = canvas.getContext("2d");
  const legend = $("[data-legend]");
  const note = $("[data-chart-note]");
  const removeButton = $("[data-remove]");

  const PANE = 96;
  const TIME_AXIS = 24;
  const FIB = [0, 0.236, 0.382, 0.5, 0.618, 0.786, 1];
  const OVERLAYS = {
    sma20: ["SMA 20", "--s1"], sma50: ["SMA 50", "--s2"], sma100: ["SMA 100", "--s3"], sma200: ["SMA 200", "--s4"],
    ema20: ["EMA 20", "--s1", true], ema50: ["EMA 50", "--s2", true], vwap: ["VWAP", "--soft", true],
  };
  const PANES = ["rsi", "macd", "stoch", "atr"];
  const RANGES = $$("[data-range]").map((button) => button.dataset.range);

  let data = null;
  let from = 0; // index of the first visible bar; may be fractional
  let count = 0; // how many bars fit
  let hover = null;
  let tool = null;
  let draft = null;
  let selected = -1;
  let drawings = store.get("draw." + symbol, []);
  let style = store.get("style", "candles");
  let range = store.get("range", "1y");
  if (!RANGES.includes(range)) range = "1y";
  const chosen = new Set(store.get("indicators", ["sma50", "sma200"]));

  // ---- colours ----

  // Asking for the colour of a real element resolves variables and light-dark().
  const probe = element("span", { hidden: true });
  root.append(probe);
  let palette = {};
  function readPalette() {
    palette = {};
    for (const name of ["--ink", "--soft", "--rule", "--edge", "--ground", "--up", "--down", "--s1", "--s2", "--s3", "--s4"]) {
      probe.style.color = `var(${name})`;
      palette[name] = getComputedStyle(probe).color;
    }
  }
  const color = (name) => palette[name];

  // ---- data ----

  let loading = 0;
  async function load({ keepView = false } = {}) {
    const ticket = ++loading;
    if (!keepView) { note.hidden = false; note.textContent = text.loading; }
    const known = [...chosen].filter((id) => $(`[data-indicators] input[value="${id}"]`));
    const url = `/api/candles/${encodeURIComponent(symbol)}?range=${range}&indicators=${known.join(",")}`;
    try {
      const response = await fetch(url);
      if (ticket !== loading) return;
      if (response.status === 404) return fail(text.noData);
      if (!response.ok) throw new Error();
      const fresh = await response.json();
      if (ticket !== loading) return;
      if (!fresh.t.length) return fail(text.noData);
      const atEnd = !data || from + count >= data.t.length - 0.5;
      fresh.when = clock(fresh);
      data = fresh;
      if (!keepView || atEnd) {
        const width = keepView ? count : Math.max(fresh.visible, 5) * 1.03;
        count = Math.min(width, fresh.t.length + 2);
        from = fresh.t.length - count + (keepView ? 0 : count * 0.03);
      }
      note.hidden = true;
      draw();
    } catch {
      if (ticket === loading && !keepView) fail(text.chartFailed);
    }
  }

  function fail(message) {
    data = null;
    note.hidden = false;
    note.textContent = message;
    legend.replaceChildren();
    draw();
  }

  /** The exchange's local date and time for every bar. */
  function clock({ t, timezone }) {
    const parts = new Intl.DateTimeFormat("en-GB", {
      timeZone: timezone, hourCycle: "h23",
      year: "numeric", month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit",
    });
    return t.map((seconds) => {
      const out = {};
      for (const { type, value } of parts.formatToParts(seconds * 1000)) out[type] = Number(value);
      return out;
    });
  }

  const months = text.months.split(" ");
  // The canvas and the legend read left to right; other scripts keep their own order inside.
  const phrase = (words) => (document.dir === "rtl" ? `\u2067${words}\u2069` : words);
  function longDate({ day, month, year, hour, minute }) {
    const date = `${day} ${months[month - 1]} ${year}`;
    return phrase(data.intraday ? `${date} ${two(hour)}:${two(minute)}` : date);
  }
  const two = (n) => String(n).padStart(2, "0");

  // ---- layout ----

  let box = null;
  function layout() {
    const shown = PANES.filter((id) => data?.indicators[id]);
    const base = innerWidth <= 760 ? 360 : 440;
    const full = document.fullscreenElement === root;
    const height = full
      ? Math.max(360, innerHeight - canvas.parentElement.getBoundingClientRect().top - 20)
      : base + shown.length * PANE;
    canvas.style.height = height + "px";
    const width = canvas.clientWidth;
    const ratio = devicePixelRatio || 1;
    if (canvas.width !== Math.round(width * ratio) || canvas.height !== Math.round(height * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    pen.font = '12px Archivo, "Readex Pro", sans-serif';
    pen.direction = "ltr";
    let axis = 52;
    if (data) axis = Math.max(axis, pen.measureText(price(Math.max(...data.h.slice(-250)))).width + 16);
    const plot = width - axis;
    const main = height - TIME_AXIS - shown.length * PANE;
    box = { width, height, plot, axis, main, panes: shown.map((id, i) => ({ id, top: main + i * PANE, height: PANE })) };
  }

  const price = (value) => formatNumber(value, data?.decimals ?? 2);
  const x = (index) => (index - from + 0.5) * (box.plot / count);
  const indexAt = (px) => px / (box.plot / count) + from - 0.5;

  function visible() {
    const first = Math.max(0, Math.floor(from));
    const last = Math.min(data.t.length - 1, Math.ceil(from + count));
    return [first, last];
  }

  /** Maps values to pixels within a pane. */
  function scale(low, high, top, height, pad = 0.08) {
    if (!(high > low)) { const nudge = Math.abs(high) * 0.01 || 1; low -= nudge; high += nudge; }
    const room = (high - low) * pad;
    const [min, max] = [low - room, high + room];
    return { min, max, top, height, y: (v) => top + ((max - v) / (max - min)) * height, at: (y) => max - ((y - top) / height) * (max - min) };
  }

  function extent(lines, [first, last]) {
    let [low, high] = [Infinity, -Infinity];
    for (const line of lines) {
      for (let i = first; i <= last; i++) {
        const v = line[i];
        if (v === null || v === undefined) continue;
        if (v < low) low = v;
        if (v > high) high = v;
      }
    }
    return [low, high];
  }

  function ticks({ min, max }, room) {
    const rough = (max - min) / Math.max(2, Math.floor(room / 48));
    const power = 10 ** Math.floor(Math.log10(rough));
    const step = [1, 2, 2.5, 5, 10].map((m) => m * power).find((s) => s >= rough);
    const out = [];
    for (let v = Math.ceil(min / step) * step; v <= max; v += step) out.push(v);
    return out;
  }

  // ---- drawing ----

  let mainScale = null;
  let queued = false;
  function draw() {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => { queued = false; paint(); });
  }

  function paint() {
    layout();
    pen.clearRect(0, 0, box.width, box.height);
    if (!data) return;
    const span = visible();
    const overlays = Object.keys(OVERLAYS).filter((id) => data.indicators[id]).map((id) => data.indicators[id]);
    const band = data.indicators.bb;
    const lines = style === "candles" ? [data.h, data.l] : [data.c];
    mainScale = scale(...extent([...lines, ...overlays, ...(band ? [band.upper, band.lower] : [])], span), 0, box.main * 0.86, 0.06);

    paintGrid(span);
    pen.save();
    pen.beginPath();
    pen.rect(0, 0, box.plot, box.main);
    pen.clip();
    paintVolume(span);
    if (band) paintBand(band, span);
    if (style === "candles") paintCandles(span); else paintLine(data.c, mainScale, span, "--ink", 1.8);
    for (const [id, [, tone, dashed]] of Object.entries(OVERLAYS)) {
      if (data.indicators[id]) paintLine(data.indicators[id], mainScale, span, tone, 1.4, dashed);
    }
    drawings.forEach((shape, i) => paintShape(shape, i === selected));
    if (draft) paintShape(draft, true);
    pen.restore();
    for (const pane of box.panes) paintPane(pane, span);
    paintLast();
    if (hover) paintCrosshair();
    paintLegend();
    placeRemove();
  }

  function rule(x1, y1, x2, y2, tone, dash = []) {
    pen.strokeStyle = color(tone);
    pen.lineWidth = 1;
    pen.setLineDash(dash);
    pen.beginPath();
    pen.moveTo(x1, y1);
    pen.lineTo(x2, y2);
    pen.stroke();
    pen.setLineDash([]);
  }

  function label(words, px, py, tone = "--soft", align = "left") {
    pen.fillStyle = color(tone);
    pen.textAlign = align;
    pen.textBaseline = "middle";
    pen.fillText(words, px, py);
  }

  function paintGrid([first, last]) {
    for (const v of ticks(mainScale, box.main * 0.86)) {
      const y = Math.round(mainScale.y(v)) + 0.5;
      if (y < 8 || y > box.main - 8) continue;
      rule(0, y, box.plot, y, "--rule");
      label(price(v), box.plot + 8, y);
    }
    // Label the most significant boundaries first, then fill in where there is room.
    const candidates = [];
    for (let i = Math.max(1, first); i <= last; i++) {
      const [a, b] = [data.when[i - 1], data.when[i]];
      if (a.year !== b.year) candidates.push([4, i, String(b.year)]);
      else if (a.month !== b.month) candidates.push([3, i, months[b.month - 1]]);
      else if (a.day !== b.day) candidates.push([2, i, phrase(`${b.day} ${months[b.month - 1]}`)]);
      else if (a.hour !== b.hour) candidates.push([1, i, `${two(b.hour)}:${two(b.minute)}`]);
    }
    candidates.sort((a, b) => b[0] - a[0] || a[1] - b[1]);
    const used = [];
    for (const [, i, words] of candidates) {
      const px = x(i);
      if (px < 20 || px > box.plot - 20 || used.some((other) => Math.abs(other - px) < 62)) continue;
      used.push(px);
      rule(Math.round(px) + 0.5, 0, Math.round(px) + 0.5, box.height - TIME_AXIS, "--rule");
      label(words, px, box.height - TIME_AXIS / 2, "--soft", "center");
    }
    for (const pane of box.panes) rule(0, pane.top + 0.5, box.width, pane.top + 0.5, "--edge");
    rule(0, box.height - TIME_AXIS + 0.5, box.width, box.height - TIME_AXIS + 0.5, "--rule");
  }

  const barWidth = () => Math.max(1, Math.min(18, (box.plot / count) * 0.68));

  function paintVolume([first, last]) {
    const [, most] = extent([data.v], [first, last]);
    if (!(most > 0)) return;
    const width = barWidth();
    pen.globalAlpha = 0.28;
    for (let i = first; i <= last; i++) {
      const height = (data.v[i] / most) * box.main * 0.14;
      pen.fillStyle = color(data.c[i] >= data.o[i] ? "--up" : "--down");
      pen.fillRect(x(i) - width / 2, box.main - height, width, height);
    }
    pen.globalAlpha = 1;
  }

  function paintCandles([first, last]) {
    const width = barWidth();
    for (let i = first; i <= last; i++) {
      const px = x(i);
      const [open, close] = [mainScale.y(data.o[i]), mainScale.y(data.c[i])];
      pen.fillStyle = color(data.c[i] >= data.o[i] ? "--up" : "--down");
      const wick = Math.min(1, width);
      pen.fillRect(px - wick / 2, mainScale.y(data.h[i]), wick, Math.max(1, mainScale.y(data.l[i]) - mainScale.y(data.h[i])));
      pen.fillRect(px - width / 2, Math.min(open, close), width, Math.max(1, Math.abs(close - open)));
    }
  }

  function trace(line, s, [first, last]) {
    let started = false;
    for (let i = first; i <= last; i++) {
      if (line[i] === null || line[i] === undefined) continue;
      if (started) pen.lineTo(x(i), s.y(line[i])); else pen.moveTo(x(i), s.y(line[i]));
      started = true;
    }
  }

  function paintLine(line, s, span, tone, width = 1.4, dashed = false) {
    pen.strokeStyle = color(tone);
    pen.lineWidth = width;
    pen.lineJoin = "round";
    pen.setLineDash(dashed ? [5, 4] : []);
    pen.beginPath();
    trace(line, s, span);
    pen.stroke();
    pen.setLineDash([]);
  }

  function paintBand(band, span) {
    const start = band.upper.findIndex((v) => v !== null);
    if (start < 0) return;
    const from = Math.max(start, span[0]);
    pen.beginPath();
    for (let i = from; i <= span[1]; i++) pen.lineTo(x(i), mainScale.y(band.upper[i]));
    for (let i = span[1]; i >= from; i--) pen.lineTo(x(i), mainScale.y(band.lower[i]));
    pen.fillStyle = color("--soft");
    pen.globalAlpha = 0.1;
    pen.fill();
    pen.globalAlpha = 1;
    paintLine(band.upper, mainScale, span, "--soft", 1);
    paintLine(band.lower, mainScale, span, "--soft", 1);
  }

  function paintPane({ id, top, height }, span) {
    const values = data.indicators[id];
    const lines = { rsi: [values], atr: [values], stoch: [values.k, values.d], macd: [values.line, values.signal, values.histogram] }[id];
    const percent = id === "rsi" || id === "stoch";
    const bounds = percent ? [0, 100] : extent(lines, span);
    if (id === "macd") { bounds[0] = Math.min(0, bounds[0]); bounds[1] = Math.max(0, bounds[1]); }
    const s = scale(...bounds, top + 6, height - 12, percent ? 0 : 0.05);
    const guides = { rsi: [30, 70], stoch: [20, 80], macd: [0] }[id] ?? [(s.min + s.max) / 2];
    for (const v of guides) {
      const y = Math.round(s.y(v)) + 0.5;
      rule(0, y, box.plot, y, "--rule", [3, 3]);
      label(percent ? String(v) : price(v), box.plot + 8, y);
    }
    pen.save();
    pen.beginPath();
    pen.rect(0, top, box.plot, height);
    pen.clip();
    if (id === "macd") {
      const width = barWidth();
      pen.globalAlpha = 0.45;
      for (let i = span[0]; i <= span[1]; i++) {
        const v = values.histogram[i];
        if (v === null) continue;
        pen.fillStyle = color(v >= 0 ? "--up" : "--down");
        pen.fillRect(x(i) - width / 2, Math.min(s.y(0), s.y(v)), width, Math.abs(s.y(v) - s.y(0)));
      }
      pen.globalAlpha = 1;
      paintLine(values.line, s, span, "--s1");
      paintLine(values.signal, s, span, "--s2");
    } else {
      paintLine(lines[0], s, span, "--s1");
      if (lines[1]) paintLine(lines[1], s, span, "--s2");
    }
    pen.restore();
    const at = pointed();
    const read = (line) => (line[at] === null || line[at] === undefined ? "–" : formatNumber(line[at], percent ? 1 : data.decimals));
    const title = { rsi: "RSI 14", atr: "ATR 14", stoch: "Stochastic", macd: "MACD" }[id];
    label(`${title}  ${lines.map(read).join("  ")}`, 8, top + 13, "--ink");
  }

  function tag(words, y, fill) {
    pen.fillStyle = color(fill);
    pen.fillRect(box.plot, y - 10, box.axis, 20);
    label(words, box.plot + 8, y + 0.5, "--ground");
  }

  function paintLast() {
    const last = data.c.length - 1;
    const y = mainScale.y(data.c[last]);
    if (y < 0 || y > box.main) return;
    const tone = data.c[last] >= data.c[Math.max(0, last - 1)] ? "--up" : "--down";
    rule(0, Math.round(y) + 0.5, box.plot, Math.round(y) + 0.5, tone, [2, 3]);
    tag(price(data.c[last]), Math.min(Math.max(y, 10), box.main - 10), tone);
  }

  /** The bar under the pointer, or the last one. */
  function pointed() {
    if (!hover) return data.t.length - 1;
    return Math.max(0, Math.min(data.t.length - 1, Math.round(indexAt(hover.x))));
  }

  function paintCrosshair() {
    if (hover.x > box.plot) return;
    const px = Math.round(x(pointed())) + 0.5;
    rule(px, 0, px, box.height - TIME_AXIS, "--edge", [3, 3]);
    if (hover.y < box.main) {
      rule(0, Math.round(hover.y) + 0.5, box.plot, Math.round(hover.y) + 0.5, "--edge", [3, 3]);
      tag(price(mainScale.at(hover.y)), hover.y, "--ink");
    }
    const words = longDate(data.when[pointed()]);
    const width = pen.measureText(words).width + 14;
    const left = Math.max(0, Math.min(box.plot - width, px - width / 2));
    pen.fillStyle = color("--ink");
    pen.fillRect(left, box.height - TIME_AXIS + 2, width, 20);
    label(words, left + 7, box.height - TIME_AXIS + 12.5, "--ground");
  }

  function paintLegend() {
    const i = pointed();
    const tone = data.c[i] >= data.o[i] ? "--up" : "--down";
    const entry = (words, shade) => {
      const node = element("span", {}, words);
      node.style.color = color(shade);
      return node;
    };
    const parts = [entry(`O ${price(data.o[i])}  H ${price(data.h[i])}  L ${price(data.l[i])}  C ${price(data.c[i])}`, tone)];
    if (data.v[i] > 0) {
      const volume = new Intl.NumberFormat(text.locale, { notation: "compact", maximumFractionDigits: 1 }).format(data.v[i]);
      parts.push(entry(`${phrase(text.volume)} ${volume}`, "--soft"));
    }
    for (const [id, [name, shade]] of Object.entries(OVERLAYS)) {
      const v = data.indicators[id]?.[i];
      if (v !== undefined && v !== null) parts.push(entry(`${name} ${price(v)}`, shade));
    }
    legend.replaceChildren(...parts);
  }

  // ---- drawings ----

  // Points are kept as time and price, so a drawing stays put when the range changes.
  function timeAt(index) {
    const last = data.t.length - 1;
    const step = (data.t[last] - data.t[0]) / Math.max(1, last);
    if (index <= 0) return data.t[0] + index * step;
    if (index >= last) return data.t[last] + (index - last) * step;
    const i = Math.floor(index);
    return data.t[i] + (index - i) * (data.t[i + 1] - data.t[i]);
  }
  function indexOf(time) {
    const last = data.t.length - 1;
    const step = (data.t[last] - data.t[0]) / Math.max(1, last) || 1;
    if (time <= data.t[0]) return (time - data.t[0]) / step;
    if (time >= data.t[last]) return last + (time - data.t[last]) / step;
    let [low, high] = [0, last];
    while (high - low > 1) { const mid = (low + high) >> 1; if (data.t[mid] <= time) low = mid; else high = mid; }
    return low + (time - data.t[low]) / (data.t[high] - data.t[low]);
  }
  const place = ({ t, p }) => ({ x: x(indexOf(t)), y: mainScale.y(p) });
  const pin = ({ x: px, y }) => ({ t: timeAt(indexAt(px)), p: mainScale.at(Math.min(y, box.main)) });

  function paintShape(shape, active) {
    const [a, b] = [place(shape.a), place(shape.b ?? shape.a)];
    pen.strokeStyle = color("--s1");
    pen.fillStyle = color("--s1");
    pen.lineWidth = active ? 2.5 : 1.5;
    pen.beginPath();
    if (shape.kind === "level") {
      pen.moveTo(0, a.y);
      pen.lineTo(box.plot, a.y);
    } else if (shape.kind === "trend") {
      pen.moveTo(a.x, a.y);
      pen.lineTo(b.x, b.y);
    } else if (shape.kind === "box") {
      pen.globalAlpha = 0.1;
      pen.fillRect(a.x, a.y, b.x - a.x, b.y - a.y);
      pen.globalAlpha = 1;
      pen.rect(a.x, a.y, b.x - a.x, b.y - a.y);
    } else {
      for (const level of FIB) {
        const y = b.y + (a.y - b.y) * level;
        const start = Math.min(a.x, b.x);
        pen.moveTo(start, y);
        pen.lineTo(box.plot, y);
        label(`${formatNumber(level * 100, 1)}%  ${price(mainScale.at(y))}`, start + 4, y - 8, "--s1");
      }
    }
    pen.stroke();
    if (active) for (const p of shape.b ? [a, b] : []) { pen.beginPath(); pen.arc(p.x, p.y, 4, 0, 7); pen.fill(); }
  }

  function distance(p, a, b) {
    const [dx, dy] = [b.x - a.x, b.y - a.y];
    const along = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
    return Math.hypot(p.x - a.x - along * dx, p.y - a.y - along * dy);
  }

  function shapeAt(p) {
    if (!mainScale) return -1;
    return drawings.findLastIndex((shape) => {
      const [a, b] = [place(shape.a), place(shape.b ?? shape.a)];
      if (shape.kind === "level") return Math.abs(p.y - a.y) < 7;
      if (shape.kind === "trend") return distance(p, a, b) < 7;
      if (shape.kind === "box") {
        const corners = [a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }];
        return corners.some((corner, i) => distance(p, corner, corners[(i + 1) % 4]) < 7);
      }
      return p.x > Math.min(a.x, b.x) && FIB.some((level) => Math.abs(p.y - (b.y + (a.y - b.y) * level)) < 6);
    });
  }

  function saveDrawings() { store.set("draw." + symbol, drawings); }
  function placeRemove() { removeButton.hidden = selected < 0; }
  function removeSelected() {
    if (selected < 0) return;
    drawings.splice(selected, 1);
    selected = -1;
    saveDrawings();
    draw();
  }
  function pickTool(next) {
    tool = tool === next ? null : next;
    selected = -1;
    for (const button of $$("[data-tool]")) button.setAttribute("aria-pressed", button.dataset.tool === tool);
    $("[data-drawing]").classList.toggle("active", tool !== null);
    canvas.classList.toggle("drawing", tool !== null);
    draw();
  }

  // ---- moving around ----

  function clampView() {
    const total = data.t.length;
    count = Math.max(8, Math.min(count, total * 1.1 + 2));
    // Always keep a few bars in sight.
    from = Math.max(-count + 5, Math.min(from, total - 5));
  }
  function zoom(factor, px = box.plot) {
    if (!data) return;
    const anchor = indexAt(px);
    const before = count;
    count *= factor;
    clampView();
    from = anchor + 0.5 - (anchor + 0.5 - from) * (count / before);
    clampView();
    draw();
  }
  function pan(bars) {
    if (!data) return;
    from += bars;
    clampView();
    draw();
  }

  const pointers = new Map();
  let grab = null;
  const spot = (event) => {
    const rect = canvas.getBoundingClientRect();
    return { x: event.clientX - rect.left, y: event.clientY - rect.top };
  };

  canvas.addEventListener("pointerdown", (event) => {
    if (!data || event.button) return;
    const p = spot(event);
    pointers.set(event.pointerId, p);
    canvas.setPointerCapture(event.pointerId);
    if (pointers.size === 2) { draft = null; grab = null; return; }
    if (tool && p.x < box.plot && p.y < box.main) {
      draft = { kind: tool, a: pin(p), ...(tool === "level" ? {} : { b: pin(p) }) };
    } else {
      selected = shapeAt(p);
      grab = { x: p.x, from };
    }
    draw();
  });
  canvas.addEventListener("pointermove", (event) => {
    if (!data) return;
    const p = spot(event);
    const before = pointers.get(event.pointerId);
    if (before && pointers.size === 2) {
      const [other] = [...pointers].filter(([id]) => id !== event.pointerId).map(([, value]) => value);
      const [was, now] = [Math.abs(before.x - other.x), Math.abs(p.x - other.x)];
      pointers.set(event.pointerId, p);
      if (was > 10 && now > 10) zoom(was / now, (p.x + other.x) / 2);
      return;
    }
    if (before) pointers.set(event.pointerId, p);
    hover = p;
    if (draft) {
      if (draft.b) draft.b = pin(p); else draft.a = pin(p);
    } else if (grab) {
      from = grab.from - (p.x - grab.x) / (box.plot / count);
      clampView();
    }
    draw();
  });
  function release(event) {
    pointers.delete(event.pointerId);
    grab = null;
    if (draft && event.type === "pointerup") {
      const [a, b] = [place(draft.a), place(draft.b ?? draft.a)];
      // Ignore a stray click when a drag was needed.
      if (draft.kind === "level" || Math.hypot(a.x - b.x, a.y - b.y) > 6) {
        drawings.push(draft);
        saveDrawings();
        pickTool(null);
        selected = drawings.length - 1;
      }
    }
    draft = null;
    draw();
  }
  canvas.addEventListener("pointerup", release);
  canvas.addEventListener("pointercancel", release);
  canvas.addEventListener("pointerleave", () => { hover = null; draw(); });
  canvas.addEventListener("wheel", (event) => {
    if (!data) return;
    if (Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
      event.preventDefault();
      pan((event.deltaX / box.plot) * count);
    } else if (event.ctrlKey || event.metaKey || document.activeElement === canvas || document.fullscreenElement) {
      // Otherwise the wheel scrolls the page, as people expect while reading.
      event.preventDefault();
      zoom(Math.exp(event.deltaY * 0.0015), spot(event).x);
    }
  }, { passive: false });
  canvas.addEventListener("keydown", (event) => {
    const step = Math.max(1, count * 0.1);
    const actions = {
      ArrowLeft: () => pan(-step), ArrowRight: () => pan(step),
      "+": () => zoom(0.8), "=": () => zoom(0.8), "-": () => zoom(1.25),
      Delete: removeSelected, Backspace: removeSelected,
      Escape: () => { selected = -1; if (tool) pickTool(null); draw(); },
    };
    if (actions[event.key]) { event.preventDefault(); actions[event.key](); }
  });

  // ---- controls ----

  function mark(selector, key, value) {
    for (const button of $$(selector)) button.setAttribute("aria-pressed", button.dataset[key] === value);
  }
  for (const button of $$("[data-range]")) {
    button.addEventListener("click", () => {
      range = button.dataset.range;
      store.set("range", range);
      mark("[data-range]", "range", range);
      load();
    });
  }
  for (const button of $$("[data-style]")) {
    button.addEventListener("click", () => {
      style = button.dataset.style;
      store.set("style", style);
      mark("[data-style]", "style", style);
      draw();
    });
  }
  const indicatorMenu = $("[data-indicators]");
  for (const box of $$("[data-indicators] input")) {
    box.checked = chosen.has(box.value);
    box.addEventListener("change", () => {
      if (box.checked) chosen.add(box.value); else chosen.delete(box.value);
      store.set("indicators", [...chosen]);
      indicatorMenu.classList.toggle("active", chosen.size > 0);
      load({ keepView: true });
    });
  }
  indicatorMenu.classList.toggle("active", chosen.size > 0);
  for (const button of $$("[data-tool]")) {
    button.addEventListener("click", () => {
      pickTool(button.dataset.tool);
      $("[data-drawing]").open = false;
    });
  }
  $("[data-clear]").addEventListener("click", () => {
    drawings = [];
    selected = -1;
    saveDrawings();
    $("[data-drawing]").open = false;
    draw();
  });
  removeButton.addEventListener("click", removeSelected);
  const full = $("[data-full]");
  if (root.requestFullscreen) {
    full.addEventListener("click", () => (document.fullscreenElement ? document.exitFullscreen() : root.requestFullscreen()));
    document.addEventListener("fullscreenchange", draw);
  } else {
    full.hidden = true;
  }

  // ---- keeping up ----

  document.addEventListener("quotes", ({ detail }) => {
    const quote = detail.find((q) => q.symbol === symbol);
    if (!quote || !data || !quote.open) return;
    const last = data.t.length - 1;
    if (quote.time < data.t[last]) return;
    data.c[last] = quote.price;
    data.h[last] = Math.max(data.h[last], quote.price);
    data.l[last] = Math.min(data.l[last], quote.price);
    draw();
  });
  setInterval(() => { if (data?.intraday && !document.hidden && !grab && !draft) load({ keepView: true }); }, 120_000);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => { readPalette(); draw(); });
  new ResizeObserver(draw).observe(canvas.parentElement);

  readPalette();
  mark("[data-range]", "range", range);
  mark("[data-style]", "style", style);
  load();
  document.fonts?.ready.then(draw);
})();
