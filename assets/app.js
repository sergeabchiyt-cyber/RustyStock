// Everything here is an upgrade: the pages work as plain links and forms without it.
"use strict";

const text = JSON.parse(document.getElementById("strings").textContent);
const signedIn = document.body.dataset.signedIn === "1";
const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

const store = {
  get(key, fallback) {
    try { return JSON.parse(localStorage.getItem("rs." + key)) ?? fallback; } catch { return fallback; }
  },
  set(key, value) {
    try { localStorage.setItem("rs." + key, JSON.stringify(value)); } catch { /* private mode */ }
  },
};

const formats = new Map();
function formatNumber(value, decimals, sign = "auto") {
  const key = decimals + sign;
  if (!formats.has(key)) {
    formats.set(key, new Intl.NumberFormat(text.locale, {
      minimumFractionDigits: decimals, maximumFractionDigits: decimals,
      useGrouping: "always", signDisplay: sign,
    }));
  }
  return formats.get(key).format(value).replace("-", "\u2212");
}

function element(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name in node) node[name] = value; else node.setAttribute(name, value);
  }
  node.append(...children);
  return node;
}

const stockUrl = (symbol) => "/stocks/" + encodeURIComponent(symbol);

window.RustyStock = { text, store, formatNumber, element };

// The "m" parameter shows a message once; a reload shouldn't show it again.
if ($("[data-flash]")) {
  const url = new URL(location.href);
  url.searchParams.delete("m");
  history.replaceState(null, "", url);
}

// ---- menus ----

document.addEventListener("click", (event) => {
  for (const menu of $$("details.menu[open]")) if (!menu.contains(event.target)) menu.open = false;
});
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  for (const menu of $$("details.menu[open]")) {
    menu.open = false;
    $("summary", menu).focus();
  }
});

// ---- forms ----

async function post(url, fields) {
  const response = await fetch(url, {
    method: "POST",
    headers: { Accept: "application/json" },
    body: new URLSearchParams(fields),
  });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(answer.message || text.failed);
  return answer;
}

function starButton(symbol, starred) {
  const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  icon.setAttribute("class", "icon star");
  icon.setAttribute("viewBox", "0 0 20 20");
  icon.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", "m10 2.3 2.4 4.9 5.4.8-3.9 3.8.9 5.4-4.8-2.6-4.8 2.6.9-5.4L2.2 8l5.4-.8z");
  icon.append(path);
  const button = element("button", { type: "button", className: "icon-button" }, icon);
  showStar(button, symbol, starred);
  button.addEventListener("click", () => toggleStar(button, symbol));
  return button;
}

function showStar(button, symbol, starred) {
  const label = starred ? text.unstar : text.star;
  button.setAttribute("aria-pressed", starred);
  button.setAttribute("aria-label", `${label}: ${symbol}`);
  button.title = label;
}

async function toggleStar(button, symbol) {
  const starred = button.getAttribute("aria-pressed") === "true";
  showStar(button, symbol, !starred);
  try {
    await post(starred ? "/items/remove" : "/items/add", { symbol });
  } catch (error) {
    showStar(button, symbol, starred);
    alert(error.message);
  }
}

for (const form of $$("[data-star]")) {
  if (!signedIn) continue;
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    toggleStar($("button", form), form.dataset.star);
  });
}
for (const form of $$("[data-autosubmit]")) {
  $("select", form).addEventListener("change", (event) => event.target.value && form.requestSubmit());
}
for (const form of $$("[data-confirm]")) {
  form.addEventListener("submit", (event) => { if (!confirm(text.deleteSure)) event.preventDefault(); });
}
for (const form of $$("[data-alert-form]")) {
  const kind = form.elements.kind;
  const target = $("[data-target]", form);
  const update = () => {
    target.hidden = kind.value.startsWith("sma");
    form.elements.target.required = !target.hidden;
  };
  kind.addEventListener("change", update);
  update();
}

// ---- sortable tables ----

for (const table of $$("table[data-sortable]")) {
  const body = table.tBodies[0];
  $$("thead th", table).forEach((heading, column) => {
    if ("fixed" in heading.dataset) return;
    const button = element("button", { type: "button" }, ...heading.childNodes);
    heading.append(button);
    button.addEventListener("click", () => {
      const descending = heading.getAttribute("aria-sort") !== "descending";
      for (const other of $$("th[aria-sort]", table)) other.removeAttribute("aria-sort");
      heading.setAttribute("aria-sort", descending ? "descending" : "ascending");
      const value = (row) => row.cells[column]?.dataset.v ?? "";
      const compare = (a, b) => {
        const [x, y] = [value(a), value(b)];
        const both = x !== "" && y !== "" && !isNaN(x) && !isNaN(y);
        return both ? x - y : x.localeCompare(y, document.documentElement.lang);
      };
      body.append(...[...body.rows].sort((a, b) => (descending ? -1 : 1) * compare(a, b)));
    });
  });
}

// ---- open stocks ----

const tabs = $("[data-tabs]");
const viewing = $("[data-chart]")?.dataset.chart;

function drawTabs() {
  let open = store.get("tabs", []).filter((symbol) => typeof symbol === "string");
  if (viewing && !open.includes(viewing)) {
    open = [...open, viewing].slice(-12);
    store.set("tabs", open);
  }
  tabs.hidden = open.length === 0;
  tabs.replaceChildren(...open.map((symbol) => {
    const link = element("a", { href: stockUrl(symbol) },
      element("b", { dir: "ltr" }, symbol),
      element("span", { className: "n flat", "data-q": symbol, "data-f": "pct" }));
    if (symbol === viewing) link.setAttribute("aria-current", "page");
    const close = element("button", { type: "button", "aria-label": `${text.close}: ${symbol}` }, "\u00d7");
    close.addEventListener("click", () => {
      const left = store.get("tabs", []).filter((other) => other !== symbol);
      store.set("tabs", left);
      if (symbol === viewing) location.href = left.length ? stockUrl(left.at(-1)) : "/markets";
      else close.parentElement.remove();
      tabs.hidden = left.length === 0;
    });
    return element("div", {}, link, close);
  }));
  $("[aria-current]", tabs)?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
drawTabs();

// ---- live prices ----

const latest = new Map();

function show(quote) {
  for (const node of $$(`[data-q="${CSS.escape(quote.symbol)}"]`)) {
    const { f, dp } = node.dataset;
    if (f === "price") {
      const next = formatNumber(quote.price, Number(dp));
      if (next !== node.textContent.trim()) {
        const before = latest.get(quote.symbol)?.price;
        node.textContent = next;
        if (before !== undefined && before !== quote.price) {
          node.classList.remove("tick-up", "tick-down");
          void node.offsetWidth; // restart the animation
          node.classList.add(quote.price > before ? "tick-up" : "tick-down");
        }
      }
    } else {
      const value = f === "pct" ? quote.change_pct : quote.change;
      node.textContent = f === "pct" ? formatNumber(value, 2, "exceptZero") + "%" : formatNumber(value, Number(dp), "exceptZero");
      node.classList.remove("up", "down", "flat");
      node.classList.add(quote.change_pct >= 0.005 ? "up" : quote.change_pct <= -0.005 ? "down" : "flat");
    }
  }
  latest.set(quote.symbol, quote);
}

async function refresh() {
  if (document.hidden) return;
  const symbols = [...new Set($$("[data-q]").map((node) => node.dataset.q))];
  for (let i = 0; i < symbols.length; i += 100) {
    const list = symbols.slice(i, i + 100).map(encodeURIComponent).join(",");
    try {
      const response = await fetch("/api/quotes?symbols=" + list);
      if (!response.ok) return;
      const { quotes } = await response.json();
      quotes.forEach(show);
      document.dispatchEvent(new CustomEvent("quotes", { detail: quotes }));
    } catch { return; } // offline; the next round tries again
  }
}
refresh();
setInterval(refresh, text.poll);
document.addEventListener("visibilitychange", refresh);

// ---- search ----

const dialog = $("[data-search]");
const input = $("input", dialog);
const results = $("#results");
const note = $("[data-search-note]", dialog);
const hint = note.textContent;
let request;
let timer;

function openSearch() {
  if (dialog.open) return;
  dialog.showModal();
  input.select();
}

async function runSearch() {
  const q = input.value.trim();
  request?.abort();
  if (!q) {
    results.replaceChildren();
    note.textContent = hint;
    note.hidden = false;
    return;
  }
  request = new AbortController();
  try {
    const response = await fetch("/api/search?q=" + encodeURIComponent(q), { signal: request.signal });
    if (!response.ok) throw new Error();
    const { results: found } = await response.json();
    results.replaceChildren(...found.map((hit) => {
      const link = element("a", { href: stockUrl(hit.symbol) },
        element("b", { dir: "ltr" }, hit.symbol), element("span", { dir: "auto" }, hit.name),
        element("small", { className: "dim" }, hit.exchange));
      return element("li", {}, link, ...(signedIn ? [starButton(hit.symbol, hit.starred)] : []));
    }));
    note.textContent = text.noResults;
    note.hidden = found.length > 0;
  } catch (error) {
    if (error.name === "AbortError") return;
    results.replaceChildren();
    note.textContent = text.searchFailed;
    note.hidden = false;
  }
}

input.addEventListener("input", () => {
  clearTimeout(timer);
  timer = setTimeout(runSearch, 180);
});
$("form", dialog).addEventListener("submit", (event) => {
  if (event.submitter && document.activeElement !== input) return; // the Close button
  const first = $("a", results);
  if (first) { event.preventDefault(); location.href = first.href; }
});
dialog.addEventListener("keydown", (event) => {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  const links = [input, ...$$("a", results)];
  const at = links.indexOf(document.activeElement);
  const next = links[at + (event.key === "ArrowDown" ? 1 : -1)];
  if (next) { event.preventDefault(); next.focus(); }
});
dialog.addEventListener("click", (event) => { if (event.target === dialog) dialog.close(); });
for (const link of $$("[data-open-search]")) {
  link.addEventListener("click", (event) => {
    if (event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    openSearch();
  });
}
document.addEventListener("keydown", (event) => {
  const typing = event.target.closest?.("input, select, textarea");
  const slash = event.key === "/" && !typing && !event.ctrlKey && !event.metaKey && !event.altKey;
  const command = event.key.toLowerCase() === "k" && (event.ctrlKey || event.metaKey);
  if (slash || command) { event.preventDefault(); openSearch(); }
});
