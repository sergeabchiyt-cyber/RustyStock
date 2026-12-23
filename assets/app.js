// RustyStock in the browser. The server writes every page whole and every form works without this file; it adds live
// prices, search, tabs, dialogs and TradingView's boxes. Ported from OpenStock's React components.
"use strict";

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/** One listener for everything a selector matches, now or later. */
const on = (type, selector, handler) =>
  document.addEventListener(type, (event) => {
    const target = event.target instanceof Element ? event.target.closest(selector) : null;
    if (target) handler(event, target);
  });

const store = {
  read(key, fallback) {
    try {
      return JSON.parse(localStorage.getItem(key)) ?? fallback;
    } catch {
      return fallback;
    }
  },
  write(key, value) {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      // A browser that keeps nothing still works for this visit.
    }
  },
};

const messages = JSON.parse($("#messages")?.textContent ?? "{}");
const say = (key, values = {}) =>
  (messages[key] ?? "").replace(/<\/?\w+>/g, "").replace(/\{(\w+)\}/g, (_, name) => values[name] ?? "");

// ---- messages about what just happened ----

const toasts = $("#toasts");
const settle = (toast) => {
  const leave = () => toast.remove();
  setTimeout(leave, toast.dataset.bad === undefined ? 4000 : 7000);
  toast.addEventListener("click", leave);
};
const showToast = (toast) => {
  // Above an open dialog too: only the top layer is.
  if (toasts.popover !== null && toasts.matches(":popover-open")) toasts.hidePopover();
  toasts.append(toast);
  if ($("dialog[open]") && toasts.showPopover) {
    toasts.popover = "manual";
    toasts.showPopover();
  }
  settle(toast);
};
const tell = (text, bad = false) => {
  const toast = document.createElement("p");
  toast.className = "toast";
  toast.textContent = text;
  if (bad) toast.dataset.bad = "";
  showToast(toast);
};
if (toasts) $$(".toast", toasts).forEach(settle);

// ---- dialogs and menus ----

on("click", "[data-dialog]", (_, button) => {
  $$("[popover]:popover-open").forEach((menu) => menu.hidePopover());
  document.getElementById(button.dataset.dialog)?.showModal();
});
on("click", "[data-close-dialog]", (_, button) => button.closest("dialog").close());
document.addEventListener("click", (event) => {
  if (!(event.target instanceof HTMLDialogElement)) return;
  // A click on the dialog itself but outside its box is one on the backdrop.
  const box = event.target.getBoundingClientRect();
  const inside = event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
  if (!inside) event.target.close();
});

/** Beside the button that opened it, and inside the window. */
const place = (menu, button) => {
  const from = button.getBoundingClientRect();
  const { offsetWidth: width, offsetHeight: height } = menu;
  const below = from.bottom + 4;
  const up = menu.dataset.side === "top" || below + height > innerHeight - 8;
  const left = document.dir === "rtl" ? from.left : from.right - width;
  menu.style.left = `${Math.max(8, Math.min(left, innerWidth - width - 8))}px`;
  menu.style.top = `${up ? Math.max(8, from.top - height - 4) : below}px`;
};
let opener = null;
on("click", "[popovertarget]", (_, button) => {
  opener = button;
});
document.addEventListener(
  "toggle",
  (event) => {
    if (event.newState !== "open" || !event.target.matches(".menu") || !opener) return;
    if (event.target.id === "list-menu") aboutStock(opener);
    place(event.target, opener);
  },
  true,
);
addEventListener("scroll", () => $$(".menu:popover-open").forEach((menu) => menu.hidePopover()), true);

/** The list menu, and the dialog behind its last item, are about the row they were opened on. */
function aboutStock({ dataset: { symbol, company } }) {
  for (const form of $$("#list-menu form, #new-list form")) {
    form.elements.symbol.value = symbol;
    form.elements.company.value = company;
  }
  const heading = $("#list-menu [data-symbol-name]");
  if (heading) heading.textContent = symbol;
}

// ---- forms that don't leave the page ----

/** Puts the new copy of every part that a form can change in place of the old one. */
const refresh = (page) => {
  for (const name of new Set($$("[data-region]").map((part) => part.dataset.region))) {
    const fresh = $$(`[data-region="${name}"]`, page);
    $$(`[data-region="${name}"]`).forEach((part, at) => {
      if (fresh[at]) part.replaceWith(document.adoptNode(fresh[at]));
    });
  }
  ready(document);
};

const send = async (form, submitter) => {
  const answer = await fetch(form.action, {
    method: "POST",
    body: new URLSearchParams(new FormData(form, submitter)),
  });
  // Signed out in the meantime: the sign-in page explains itself.
  if (new URL(answer.url).pathname === "/sign-in") return location.assign(answer.url);
  if (!answer.ok) throw new Error(String(answer.status));
  const page = new DOMParser().parseFromString(await answer.text(), "text/html");
  const said = $("#toasts .toast", page);
  const failed = said?.dataset.bad !== undefined;
  if (!failed) form.closest("dialog")?.close();
  refresh(page);
  if (said) showToast(document.adoptNode(said));
  return !failed;
};

document.addEventListener("submit", async (event) => {
  const form = event.target;
  if (form.dataset.confirm && !confirm(form.dataset.confirm)) return event.preventDefault();
  if (form.dataset.quiet === undefined || event.defaultPrevented) return;
  event.preventDefault();
  if (form.dataset.busy !== undefined) return;
  form.dataset.busy = "";
  form.closest("[popover]")?.hidePopover();
  try {
    await send(form, event.submitter);
  } catch {
    tell(say("Errors.tryAgain"), true);
  } finally {
    delete form.dataset.busy;
  }
});

// ---- form fields ----

on("click", "[data-password] button", (_, button) => {
  const field = $("input", button.parentElement);
  const shown = field.type === "password";
  field.type = shown ? "text" : "password";
  button.toggleAttribute("data-shown", shown);
  button.ariaLabel = shown ? button.dataset.hide : button.dataset.show;
});

const RULES = {
  min8: (text) => text.length >= 8,
  upper: (text) => /[A-Z]/.test(text),
  lower: (text) => /[a-z]/.test(text),
  number: (text) => /[0-9]/.test(text),
};
const tick = (list) => {
  const text = document.getElementById(list.dataset.rules).value;
  $$("[data-rule]", list).forEach((rule) => rule.toggleAttribute("data-met", RULES[rule.dataset.rule](text)));
};

/** What is wrong with a field, in the server's words: the server checks everything again. */
const complaint = (box) => {
  const field = $("input", box);
  const { missing, invalid, same } = box.dataset;
  if (field.value.trim() === "") return missing;
  if (same && field.value !== document.getElementById(same).value) return invalid;
  const weak = field.autocomplete === "new-password" && !same && !Object.values(RULES).every((met) => met(field.value));
  const short = field.minLength > 0 && field.value.trim().length < field.minLength;
  return weak || short || field.validity.typeMismatch ? invalid : "";
};
const check = (box) => {
  const field = $("input", box);
  const note = document.getElementById(`${field.id}-error`);
  const text = complaint(box);
  note.hidden = !text;
  note.lastElementChild.textContent = text;
  if (text) {
    field.setAttribute("aria-invalid", "true");
    field.setAttribute("aria-describedby", note.id);
  } else field.removeAttribute("aria-invalid");
  return !text;
};
document.addEventListener("input", ({ target }) => {
  if (!(target instanceof Element)) return;
  $$("[data-rules]").forEach((list) => list.dataset.rules === target.id && tick(list));
  const box = target.closest("[data-check]");
  if (box && target.ariaInvalid === "true") check(box);
  const form = target.closest("form[data-dirty]");
  if (form) dirty(form);
});
document.addEventListener("focusout", ({ target }) => {
  const box = target instanceof Element && target.matches("[data-check] input") ? target.closest("[data-check]") : null;
  // Leaving a field empty isn't a mistake yet.
  if (box && target.value) check(box);
});
document.addEventListener(
  "submit",
  (event) => {
    const wrong = $$("[data-check]", event.target).filter((box) => !check(box));
    if (wrong.length === 0) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    $("input", wrong[0]).focus();
  },
  true,
);

const filled = (form) => new URLSearchParams(new FormData(form)).toString();
const dirty = (form) => {
  const clean = filled(form) === form.dataset.saved;
  $("button[type=submit]", form).disabled = clean;
  $("[data-clean]", form).hidden = !clean;
};

// ---- TradingView ----

const embed = (box, config) => {
  const holder = document.createElement("div");
  holder.className = "tradingview-widget-container__widget";
  holder.style.cssText = "width:100%;height:100%";
  // Moved out, not removed: a script that is still loading runs later, and throws without a parent to look in.
  document.createElement("div").append(...box.childNodes);
  box.append(holder);
  const script = document.createElement("script");
  script.src = `https://s3.tradingview.com/external-embedding/embed-widget-${box.dataset.widget}.js`;
  script.async = true;
  script.textContent = JSON.stringify(config);
  // A tick later: the script throws if its container is gone by the time it runs.
  setTimeout(() => box.append(script));
};

const STUDIES = "rustystock:chart-indicators";
const chartConfig = (box) => {
  const config = JSON.parse(box.dataset.config);
  // Clicks on a symbol go to our own page for it.
  for (const key of ["symbolUrl", "largeChartUrl"]) if (key in config) config[key] = `${location.origin}/open`;
  if (box.dataset.widget === "financials" && innerWidth < 640) config.displayMode = "compact";
  if (box.dataset.widget !== "advanced-chart") return config;
  const studies = store.read(STUDIES, []);
  return {
    ...config,
    studies: Array.isArray(studies) ? studies : [],
    hide_side_toolbar: innerWidth < 640,
    details: box.clientWidth >= 1100,
  };
};

const near = new IntersectionObserver(
  (entries) =>
    entries.forEach(({ isIntersecting, target }) => {
      if (!isIntersecting) return;
      near.unobserve(target);
      embed(target, chartConfig(target));
    }),
  { rootMargin: "300px 0px" },
);
const mount = (box) => {
  if (box.dataset.mounted !== undefined) return;
  box.dataset.mounted = "";
  if (box.dataset.lazy !== undefined) near.observe(box);
  else embed(box, chartConfig(box));
};
/** Again with other settings: indicators added inside the box are lost, as TradingView's embed can't save them. */
const remount = (box, change) => {
  box.dataset.config = JSON.stringify({ ...JSON.parse(box.dataset.config), ...change });
  embed(box, chartConfig(box));
};

on("click", "[data-expand]", (_, button) => {
  const frame = button.parentElement;
  const open = frame.toggleAttribute("data-expanded");
  button.ariaLabel = button.title = open ? button.dataset.close : button.dataset.open;
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") $("[data-expanded] [data-expand]")?.click();
});

on("click", ".seg button[data-interval]", (_, button) => {
  $$("button", button.parentElement).forEach((each) => (each.ariaPressed = String(each === button)));
  remount($('[data-widget="advanced-chart"]'), { interval: button.dataset.interval, range: button.dataset.range });
});

const countStudies = () => {
  const count = $("#indicators-button [data-count]");
  if (count) count.textContent = $$("#indicators input:checked").length || "";
};
on("change", "#indicators input", () => {
  store.write(STUDIES, $$("#indicators input:checked").map((box) => box.value));
  countStudies();
  remount($('[data-widget="advanced-chart"]'), {});
});

// ---- prices kept up to date ----

const paint = (part, text, way) => {
  if (!part || part.textContent.trim() === text) return;
  part.textContent = text;
  if (!way) return;
  part.classList.remove("flash-up", "flash-down");
  void part.offsetWidth; // starts the tint again
  part.classList.add(`flash-${way}`);
};
const poll = async () => {
  if (document.visibilityState !== "visible") return;
  const symbols = [...new Set($$("[data-quote]").map((each) => each.dataset.quote))].sort();
  if (symbols.length === 0) return;
  const answer = await fetch(`/api/quotes?symbols=${encodeURIComponent(symbols.join(","))}`, {
    headers: { accept: "application/json" },
  }).catch(() => null);
  if (!answer?.ok) return; // the last good prices stay
  const quotes = await answer.json();
  for (const row of $$("[data-quote]")) {
    const quote = quotes[row.dataset.quote];
    if (!quote) continue;
    const price = $('[data-part="price"]', row);
    const before = Number(row.dataset.value ?? NaN);
    const way = quote.value > before ? "up" : quote.value < before ? "down" : "";
    paint(price, price?.dataset.plain === undefined ? quote.price : quote.plain, way);
    row.dataset.value = quote.value;
    if (quote.change) $$('[data-part="change"]', row).forEach((part) => paint(part, quote.change));
    if (!quote.percent) continue;
    for (const pill of $$('[data-part="percent"]', row)) {
      paint(pill, quote.percent);
      pill.classList.toggle("is-up", quote.way === "up");
      pill.classList.toggle("is-down", quote.way === "down");
    }
    $$("[data-alert]", row).forEach((button) => (button.dataset.price = quote.value));
  }
};
if (document.body.dataset.live !== undefined) {
  setInterval(poll, 15_000);
  document.addEventListener("visibilitychange", poll);
}

// ---- price alerts ----

const dollars = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
const alertHint = () => {
  const form = $("#alert form");
  if (!form) return;
  const hint = $("[data-hint]", form);
  const now = Number(form.dataset.now);
  const target = parseFloat(form.elements.price.value);
  const { none, now: only, away, metAbove, metBelow } = hint.dataset;
  const distance = now && Number.isFinite(target) ? ((target - now) / now) * 100 : null;
  const above = form.elements.side.value === "ABOVE";
  const met = distance !== null && (above ? distance <= 0 : distance >= 0);
  hint.toggleAttribute("data-met", met);
  const price = dollars.format(now);
  const far = distance === null ? "" : `${distance > 0 ? "+" : ""}${distance.toFixed(2)}`;
  hint.textContent = !now
    ? none
    : met
      ? above
        ? metAbove
        : metBelow
      : (distance === null ? only : away).replace("{price}", price).replace("{distance}", far);
};
on("click", "[data-alert]", (_, button) => {
  const dialog = $("#alert");
  if (!dialog) return;
  const form = $("form", dialog);
  if (form) {
    const now = Number(button.dataset.price) || 0;
    form.reset();
    form.dataset.now = now;
    form.elements.symbol.value = button.dataset.alert;
    form.elements.price.value = now ? now.toFixed(2) : "";
    $("[data-alert-symbol]", dialog).textContent = button.dataset.alert.replace("BINANCE:", "");
    alertHint();
  }
  dialog.showModal();
});
on("input", "#alert form", alertHint);

// ---- tabs ----

const TABS = "rustystock:tabs";
const MAX_TABS = 12;
const tabs = $("#tabs");
const glide = () => {
  const active = $(".tab.is-active", tabs);
  const glider = $(".tab-glider", tabs);
  glider.classList.toggle("is-ready", active !== null);
  if (!active) return;
  glider.style.transform = `translateX(${active.offsetLeft - 11}px)`;
  glider.style.width = `${active.offsetWidth + 22}px`;
};
const openTabs = () => $$(".tab:not(.is-pinned)", tabs).map((tab) => tab.dataset.tab);
if (tabs) {
  const template = $("template#tab");
  const known = (path) => /^\/stocks\/[^/]+$/.test(path) || path === "/profile";
  const current = $(".tab:not(.is-pinned)", tabs); // the page itself, when it isn't one of the first two
  const saved = store.read(TABS, []);
  const list = (Array.isArray(saved) ? saved : []).filter((path) => typeof path === "string" && known(path));
  if (current && !list.includes(current.dataset.tab)) list.push(current.dataset.tab);
  for (const path of [...new Set(list)].slice(2 - MAX_TABS)) {
    if (path === current?.dataset.tab) {
      tabs.append(current); // in its old place among the others
      continue;
    }
    const tab = template.content.firstElementChild.cloneNode(true);
    let label = template.dataset.profile;
    if (path !== "/profile") {
      try {
        label = decodeURIComponent(path.slice(8)).toUpperCase().replace(/^BINANCE:/, "");
      } catch {
        continue;
      }
    }
    tab.dataset.tab = path;
    $("a", tab).href = path;
    $(".tab-label", tab).textContent = label;
    $("[data-close-tab]", tab).ariaLabel = say("TabBar.closeTab", { label });
    tabs.append(tab);
  }
  store.write(TABS, openTabs());
  glide();
  $(".tab.is-active", tabs)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  addEventListener("resize", glide);
  document.fonts?.ready.then(glide);
}
on("click", "[data-close-tab]", (_, button) => {
  const tab = button.closest(".tab");
  const before = tab.previousElementSibling;
  const wasOpen = tab.classList.contains("is-active");
  tab.remove();
  store.write(TABS, openTabs());
  if (wasOpen) location.assign(before?.dataset.tab ?? "/dashboard");
  else glide();
});

// ---- the drawer, on a phone ----

const drawer = $("#drawer");
const setDrawer = (open) => {
  drawer.toggleAttribute("data-open", open);
  $("#drawer-cover").hidden = !open;
};
on("click", "[data-drawer]", () => setDrawer(true));
on("click", "#drawer-cover, #drawer [data-search]", () => setDrawer(false));
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && drawer?.dataset.open !== undefined) setDrawer(false);
});

// ---- search ----

const search = $("#search");
if (search) {
  const field = $("input", search);
  const results = $("#search-results");
  const note = $("[data-note]", search);
  const popular = results.innerHTML;
  const cache = new Map();
  let target = null; // the named list that asked for it
  let entered = false; // Enter pressed before the answer came
  let timer = 0;
  const rows = () => $$('[role="option"]', results);
  const mark = (row) => {
    rows().forEach((each) => (each.ariaSelected = String(each === row)));
    if (!row) return field.removeAttribute("aria-activedescendant");
    field.setAttribute("aria-activedescendant", row.id);
    row.scrollIntoView({ block: "nearest" });
  };
  const show = (html, query) => {
    results.innerHTML = html;
    const count = rows().length;
    $("[data-count-label]", search).textContent = say(query ? "SearchCommand.results" : "SearchCommand.popular");
    $("[data-count]", search).textContent = ` · ${count}`;
    $("[data-count]", search).parentElement.hidden = count === 0;
    note.classList.toggle("hidden", count > 0);
    note.textContent = count > 0 ? "" : say("SearchCommand.noMatch", { query });
    for (const row of target ? rows() : []) {
      const { symbol } = row.dataset;
      const add = document.createElement("span");
      add.className = "btn btn-ghost h-[30px] shrink-0 px-2.5 text-[13px]";
      add.textContent = say("SearchCommand.add");
      add.title = say("SearchCommand.addTitle", { symbol, list: target.name });
      row.append(add);
    }
    mark(rows()[0]);
    if (entered && rows()[0]) choose(rows()[0]);
    entered = false;
  };
  const ask = async (query) => {
    const html = cache.get(query) ?? (await fetch(`/api/search?q=${encodeURIComponent(query)}`).then((answer) => (answer.ok ? answer.text() : ""), () => ""));
    if (html) cache.set(query, html);
    if (field.value.trim() !== query) return;
    $(".search-loader", search).classList.add("hidden");
    show(html, query);
  };
  const typed = () => {
    const query = field.value.trim();
    clearTimeout(timer);
    entered = false;
    $(".search-loader", search).classList.toggle("hidden", query === "");
    if (query === "") return show(popular, "");
    // Rows show only for what is typed, so Enter can't open an older search's stock.
    results.replaceChildren();
    $("[data-count]", search).parentElement.hidden = true;
    note.classList.remove("hidden");
    note.textContent = say("SearchCommand.searching");
    timer = setTimeout(ask, 300, query);
  };
  const file = async (row) => {
    const button = row.lastElementChild;
    if (button.dataset.busy !== undefined) return;
    button.dataset.busy = "";
    button.textContent = say("SearchCommand.adding");
    const form = document.createElement("form");
    form.action = "/watchlist/add";
    const back = location.pathname + location.search;
    const fields = { symbol: row.dataset.symbol, company: row.dataset.name, list: target.id, back };
    for (const [name, value] of Object.entries(fields)) {
      const input = document.createElement("input");
      Object.assign(input, { type: "hidden", name, value });
      form.append(input);
    }
    // The palette stays open, so several stocks can be filed in one go.
    await send(form).catch(() => tell(say("SearchCommand.addFailed"), true));
    delete button.dataset.busy;
    button.textContent = say("SearchCommand.add");
  };
  const choose = (row) => (target ? file(row) : location.assign($("a", row).href));
  const open = (list) => {
    target = list;
    field.value = "";
    field.placeholder = list ? say("SearchCommand.listPlaceholder", { list: list.name }) : say("SearchCommand.placeholder");
    show(popular, "");
    if (!search.open) search.showModal();
    field.focus();
  };

  field.addEventListener("input", typed);
  field.addEventListener("keydown", (event) => {
    const all = rows();
    const at = all.findIndex((row) => row.ariaSelected === "true");
    const move = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (move && all.length > 0) {
      event.preventDefault();
      mark(all[(at + move + all.length) % all.length]);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (all[at]) choose(all[at]);
      else entered = field.value.trim() !== "";
    }
  });
  results.addEventListener("pointermove", (event) => {
    const row = event.target.closest('[role="option"]');
    if (row && row.ariaSelected !== "true") mark(row);
  });
  results.addEventListener("click", (event) => {
    const row = event.target.closest('[role="option"]');
    // With a modifier the browser opens the link its own way.
    if (!row || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    choose(row);
  });
  on("click", "[data-search]", (_, { dataset }) => open(dataset.list ? { id: dataset.list, name: dataset.listName } : null));
  document.addEventListener("keydown", (event) => {
    if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== "k") return;
    event.preventDefault();
    if (search.open) search.close();
    else open(null);
  });
}

// ---- what a new part of the page needs ----

function ready(root) {
  $$("[data-widget]", root).forEach(mount);
  $$("[data-expand], [data-password] button", root).forEach((button) => (button.hidden = false));
  $$("[data-rules]", root).forEach(tick);
  // The fields say what is wrong themselves, in the page's language.
  $$("form:has([data-check])", root).forEach((form) => (form.noValidate = true));
  for (const each of $$("[data-as-of]:not([data-written])", root)) {
    // The reader's own time zone, which the server doesn't know.
    const at = new Date(Number(each.dataset.asOf) * 1000);
    const today = at.toDateString() === new Date().toDateString();
    const time = at.toLocaleString(document.documentElement.lang, today ? { timeStyle: "short" } : { dateStyle: "medium", timeStyle: "short" });
    each.textContent = each.dataset.text.replace("{time}", time);
    each.dataset.written = "";
  }
  for (const form of $$("form[data-dirty]", root)) {
    form.dataset.saved = filled(form);
    dirty(form);
  }
}
$$("[data-quote]").forEach((row) => {
  const value = parseFloat($('[data-part="price"]', row)?.textContent.replace(/[^0-9.-]/g, ""));
  if (Number.isFinite(value)) row.dataset.value = value;
});
const studies = store.read(STUDIES, []);
$$("#indicators input").forEach((box) => (box.checked = Array.isArray(studies) && studies.includes(box.value)));
countStudies();
ready(document);
