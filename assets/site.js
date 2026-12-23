// The public pages in the browser: entrances, the visitor's own list, the company search and the home page's views.
// Loaded after app.js, whose helpers it uses. Ported from OpenStock's `components/site/` and `components/landing/`.
"use strict";

// ---- what only works with a script shows once there is one ----

$$("[data-star], [data-copy], [data-menu], [data-step-key], [data-again]").forEach((control) => (control.hidden = false));

/** Calls back once, when the element first comes into view. */
const seen = (element, margin, then) => {
  const watch = new IntersectionObserver(
    (entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      watch.disconnect();
      then();
    },
    { rootMargin: margin },
  );
  watch.observe(element);
};
for (const each of $$(".os-reveal")) {
  // "wipe-up" starts as a strip along its own bottom edge, which can stay off screen, so its parent stands in for it.
  const watched = each.dataset.kind === "wipe-up" ? each.parentElement : each;
  seen(watched, "0px 0px -12% 0px", () => each.toggleAttribute("data-in", true));
}

// A button fills from the side the pointer came in.
document.addEventListener(
  "pointerenter",
  (event) => {
    if (!(event.target instanceof Element) || !event.target.matches(".os-btn")) return;
    const box = event.target.getBoundingClientRect();
    event.target.style.setProperty("--from", event.clientX < box.left + box.width / 2 ? "left" : "right");
  },
  true,
);

const menuButton = $("[data-menu]");
const setMenu = (open) => {
  $("#site-menu").hidden = !open;
  menuButton.ariaExpanded = String(open);
  menuButton.ariaLabel = open ? menuButton.dataset.close : "Open the menu";
};
menuButton.addEventListener("click", () => setMenu(menuButton.ariaExpanded !== "true"));
on("click", "#site-menu a", () => setMenu(false));
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || menuButton.ariaExpanded !== "true") return;
  setMenu(false);
  menuButton.focus();
});

on("click", "[data-copy]", async (_, button) => {
  try {
    await navigator.clipboard.writeText(button.dataset.copy);
  } catch {
    return;
  }
  button.dataset.copied = "";
  button.ariaLabel = `Copied ${button.dataset.what}`;
  clearTimeout(button.timer);
  button.timer = setTimeout(() => {
    delete button.dataset.copied;
    button.ariaLabel = `Copy ${button.dataset.what}`;
  }, 2000);
});

// ---- the visitor's own list: names only, never prices, kept in this browser ----

const LIST = "rustystock:list";
const MOST = 50;
const readList = () => {
  const saved = store.read(LIST, []);
  const fits = (each) => typeof each?.symbol === "string" && typeof each?.name === "string";
  return (Array.isArray(saved) ? saved : []).filter(fits).slice(0, MOST);
};
let list = readList();
const bar = $("#your-list");
const has = (symbol) => list.some((each) => each.symbol === symbol);
const save = (next) => {
  list = next;
  store.write(LIST, list);
  drawList();
};
const add = (symbol, name) => {
  if (list.length < MOST && !has(symbol)) save([...list, { symbol, name }]);
};
const drop = (symbol) => save(list.filter((each) => each.symbol !== symbol));

const starred = (button) => {
  const { star, name } = button.dataset;
  const picked = has(star);
  button.ariaPressed = String(picked);
  button.ariaLabel = picked ? `Remove ${name} from your list` : `Add ${name} to your list`;
};

let covered = false;
function drawList() {
  const shown = list.length > 0 && !covered;
  bar.toggleAttribute("data-shown", shown);
  bar.inert = !shown;
  const chip = $("template", bar).content.firstElementChild;
  $("ul", bar).replaceChildren(
    ...list.map(({ symbol, name }) => {
      const item = chip.cloneNode(true);
      const button = $("button", item);
      $("span", button).textContent = symbol;
      button.ariaLabel = `Remove ${name} from your list`;
      button.addEventListener("click", () => drop(symbol));
      return item;
    }),
  );
  $$("[data-star]").forEach(starred);
  for (const note of $$("[data-star-note]")) {
    note.dataset.off ??= note.textContent;
    note.textContent = has(note.dataset.starNote) ? note.dataset.on : note.dataset.off;
  }
  drawStart();
}

/** Lifts a copy of a row, which travels in an arc into the bar. */
const fly = (row) => {
  if (still()) return;
  const from = row.getBoundingClientRect();
  const dx = (bar.firstElementChild.getBoundingClientRect().left || 16) + 104 - from.left;
  const dy = innerHeight - 44 - from.top;
  const shell = document.createElement("div");
  const copy = document.createElement("div");
  copy.append(...[...row.cloneNode(true).childNodes]);
  copy.className = row.className;
  shell.setAttribute("aria-hidden", "true");
  shell.inert = true;
  Object.assign(shell.style, { position: "fixed", zIndex: "60", left: `${from.left}px`, top: `${from.top}px`, width: `${from.width}px`, height: `${from.height}px`, pointerEvents: "none" });
  Object.assign(copy.style, { width: "100%", height: "100%", background: "var(--surface)", outline: "1px solid var(--accent)", transformOrigin: "left center" });
  shell.append(copy);
  $(".os-site").append(shell);
  // Across at one pace, up then down at another: the two together draw the arc.
  shell.animate([{ transform: "translateX(0)" }, { transform: `translateX(${dx}px)` }], { duration: 600, easing: "cubic-bezier(0.4, 0, 0.6, 1)", fill: "forwards" });
  copy
    .animate(
      [
        { transform: "translateY(0) scale(1)", opacity: 1, easing: "cubic-bezier(0.2, 0.7, 0.4, 1)" },
        { transform: "translateY(-40px) scale(0.92)", opacity: 1, offset: 0.3, easing: "cubic-bezier(0.5, 0, 0.8, 0.6)" },
        { transform: `translateY(${dy}px) scale(0.3)`, opacity: 0.2 },
      ],
      { duration: 600, fill: "forwards" },
    )
    .finished.catch(() => undefined)
    .finally(() => shell.remove());
};
on("click", "[data-star]", (_, button) => {
  const { star, name } = button.dataset;
  if (has(star)) return drop(star);
  // In a table the company's own cell travels: a whole row can't leave its table.
  const row = button.closest("tr")?.querySelector("th > div") ?? button.closest("li");
  if (row) fly(row);
  add(star, name);
});
addEventListener("storage", (event) => {
  if (event.key !== LIST) return;
  list = readList();
  drawList();
});

// ---- the company search on /s ----

const plain = (text) =>
  text
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[\u0300-\u036f'’]/g, "")
    .replace(/[^a-z0-9&]+/g, " ")
    .trim();

/** How well a row answers the query, 0 best, -1 not at all. One or two letters only match where a word starts. */
const rank = (text, wanted) => {
  if (wanted === "" || text.startsWith(` ${wanted} |`)) return 0;
  if (text.startsWith(` ${wanted}`)) return 1;
  // Of two names that start the same, the shorter: "coca cola" is KO before its bottler
  if (text.includes(`| ${wanted}`)) return 2 + (text.indexOf(" /") - text.indexOf("|")) / 1000;
  return text.includes(wanted.length < 3 ? ` ${wanted}` : wanted) ? 3 : -1;
};

const finder = $("[data-finder]");
if (finder) {
  const form = $("form", finder);
  const total = Number(finder.dataset.total);
  const hint = $("#stocks-search-hint");
  let first = null;
  const narrow = () => {
    const wanted = plain(form.elements.q.value);
    const sector = form.elements.sector.value;
    let count = 0;
    let best = Infinity;
    first = null;
    for (const table of $$("table[data-sector]", finder)) {
      const inSector = sector === "" || table.dataset.sector === sector;
      let inTable = 0;
      for (const row of table.tBodies[0].rows) {
        const score = inSector ? rank(row.dataset.find, wanted) : -1;
        row.hidden = score < 0;
        if (score < 0) continue;
        inTable += 1;
        if (score < best) [best, first] = [score, row];
      }
      table.hidden = inTable === 0;
      count += inTable;
    }
    if (wanted === "") first = null;
    $("[data-count]", form).textContent = count;
    const tables = $("[data-tables]", finder);
    tables.hidden = count === 0;
    tables.toggleAttribute("data-filtered", count < total);
    $("[data-nothing]", finder).hidden = count > 0;
    const link = first && $("a", first);
    hint.classList.toggle("max-[639px]:hidden", !link);
    hint.textContent = link ? `Press Enter to open ${link.textContent} (${first.cells[1].textContent}).` : count === 0 ? "Nothing to open yet." : "Press Enter to open the best match.";
  };
  form.addEventListener("input", narrow);
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (first) location.assign($("a", first).href);
  });
  narrow();
}

// ---- the home page ----

/** Which of a group's buttons is down, and the panels that go with it. */
on("click", "[data-segment] button", (_, button) => {
  const group = button.parentElement;
  $$("button", group).forEach((each) => (each.ariaPressed = String(each === button)));
  const kind = group.dataset.segment;
  $$(`[data-panel="${kind}"]`).forEach((panel) => (panel.hidden = panel.dataset.for !== button.value));
  if (kind === "market") toMarket(button.value);
  if (kind === "range") {
    const chart = $("[data-live-chart]", group.closest(".os-view"));
    delete chart.dataset.shown;
    remount($("[data-widget]", chart), { dateRange: button.value });
  }
});

// A frame's load event doesn't bubble: catch it on the way down. The chart paints a moment after its page loads.
document.addEventListener(
  "load",
  (event) => {
    const chart = event.target instanceof HTMLIFrameElement && event.target.closest("[data-live-chart]");
    if (chart) setTimeout(() => (chart.dataset.shown = ""), 500);
  },
  true,
);

const clocks = async () => {
  if (document.visibilityState !== "visible") return;
  const answer = await fetch("/api/markets").catch(() => null);
  if (!answer?.ok) return;
  const now = await answer.json();
  for (const cell of $$("[data-clock]")) {
    const clock = now[cell.dataset.clock];
    if (!clock) continue;
    cell.toggleAttribute("data-open", clock.open);
    $("[data-line]", cell).textContent = clock.line;
    if (!clock.time) continue;
    $("[data-time]", cell).textContent = clock.time;
    $("[data-at]", cell).style.left = `${clock.at * 100}%`;
  }
};
if ($("[data-clock]")) {
  setInterval(clocks, 30_000);
  document.addEventListener("visibilitychange", clocks);
}

/** Brings a market back to the left rail. */
function toMarket(id) {
  $$("[data-market]").forEach((cell) => cell.toggleAttribute("data-chosen", cell.dataset.market === id));
  const cell = $(`[data-market="${id}"]`);
  const scroller = $(".ld-scroller");
  const row = $(".ld-track");
  const left = cell.offsetLeft - $("[data-market-controls]").getBoundingClientRect().left;
  if (getComputedStyle(scroller).overflowX === "auto") {
    scroller.scrollTo({ left, behavior: still() ? "auto" : "smooth" });
    return;
  }
  // Take the row over from the scroll exactly where it stands, then let it travel to the market.
  const end = Math.max(0, row.offsetWidth - scroller.clientWidth);
  row.style.transform = getComputedStyle(row).transform;
  row.dataset.held = "";
  row.getBoundingClientRect();
  row.style.transform = `translateX(${-Math.min(left, end)}px)`;
}

const stage = $("[data-features]");
if (stage) {
  const steps = $$("[data-step]", stage);
  const features = $$("[data-feature]", stage);
  const panel = $("[data-stage-panel]", stage);
  const pinned = () => getComputedStyle(panel).position === "sticky";
  const show = (index) => {
    const before = features.findIndex((feature) => feature.dataset.on !== undefined);
    if (before === index) return;
    features.forEach((feature, at) => feature.toggleAttribute("data-on", at === index));
    if (index === 2) play(400);
    if (still()) return;
    // The old view stays under the new one until it is wiped over.
    const old = $("[data-view]", features[before]);
    const view = $("[data-view]", features[index]);
    old.dataset.leaving = "";
    view.classList.add("os-wipe-left");
    const settled = () => {
      delete old.dataset.leaving;
      view.classList.remove("os-wipe-left");
    };
    view.addEventListener("animationend", (event) => event.target === view && settled());
    setTimeout(settled, 700);
  };
  // While the panel is pinned, the step lying across the middle of the window is the one on show.
  const watch = new IntersectionObserver(
    (entries) => {
      const entered = entries.find((entry) => entry.isIntersecting);
      if (entered) show(steps.indexOf(entered.target));
    },
    { rootMargin: "-50% 0px -49% 0px" },
  );
  steps.forEach((step) => watch.observe(step));

  /** Scrolls to the middle of a step, or as near to it as the panel stays pinned. */
  const go = (index, behavior = "smooth") => {
    if (!pinned()) return show(index);
    const box = steps[index].getBoundingClientRect();
    const around = stage.getBoundingClientRect();
    const pin = parseFloat(getComputedStyle(panel).top);
    const last = around.bottom - pin - panel.offsetHeight;
    scrollBy({ top: Math.min(last, Math.max(around.top - pin, box.top + box.height / 2 - innerHeight / 2)), behavior });
  };
  features.forEach((feature, index) => {
    $("button", feature).addEventListener("click", () => go(index));
    // Tabbing through a view scrolls to each control, which would move on to the next step and hide the one in focus.
    // With the panel pinned first, every control is already on screen.
    $("[data-view]", feature).addEventListener("focusin", (event) => {
      if (event.target instanceof HTMLInputElement || !event.target.matches(":focus-visible") || !pinned()) return;
      const off = panel.getBoundingClientRect().top - parseFloat(getComputedStyle(panel).top);
      if (Math.abs(off) > 1) go(index, "instant");
    });
  });
}

// Type, and the twelve companies on this page narrow down.
const narrowing = $("[data-narrow]");
if (narrowing) {
  const SHOWN = 7;
  $("input", narrowing).addEventListener("input", (event) => {
    const wanted = event.target.value.trim().toLowerCase();
    let count = 0;
    for (const row of $$("li[data-find]", narrowing)) {
      const found = row.dataset.find.includes(wanted);
      count += found;
      row.hidden = !found || count > SHOWN;
    }
    $("[data-count]", narrowing).textContent = count;
    $("[data-nothing]", narrowing).hidden = count > 0;
  });
}

/** The price line is drawn until it crosses its average; then the email drops from the crossing. */
const alertView = $("[data-alert-view]");
let crossing = 0;
function play(wait) {
  const line = $("[data-drawn]", alertView);
  const again = $("[data-again]", alertView);
  clearTimeout(crossing);
  if (still()) return;
  const at = "inset(0 var(--cross) 0 0)";
  const DRAW = 1900;
  alertView.dataset.phase = "drawing";
  again.disabled = true;
  line.getAnimations().forEach((each) => each.cancel());
  line.animate([{ clipPath: "inset(0 100% 0 0)" }, { clipPath: at }], { duration: DRAW, delay: wait, easing: "cubic-bezier(0.4, 0, 0.6, 1)", fill: "backwards" });
  crossing = setTimeout(() => {
    alertView.dataset.phase = "crossed";
    again.disabled = false;
    line.animate([{ clipPath: at }, { clipPath: "inset(0 0% 0 0)" }], { duration: 1000, delay: 500, easing: "ease-out", fill: "backwards" });
  }, wait + DRAW);
}
if (alertView) {
  $("[data-again]", alertView).addEventListener("click", () => play(0));
  // On a phone it plays as it scrolls in; on a laptop when its step comes up.
  if (!matchMedia("(min-width: 996px)").matches) seen(alertView, "0px 0px -35% 0px", () => play(400));
}

// The same hour in both modes: pointing at any minute says how old the price would be.
const hour = $("[data-hour]");
if (hour) {
  const HOUR = 3600;
  const field = $("input", hour);
  const spell = (seconds) => (seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`);
  const read = (at) => {
    field.value = at;
    for (const strip of $$("[data-every]", hour)) {
      const age = at % Number(strip.dataset.every);
      const left = ((at - age) / HOUR) * 100;
      $("[data-age]", strip).style.cssText = `scale:1;transform:translateX(${left}%) scaleX(${age / HOUR})`;
      $("[data-last]", strip).style.left = `${left}%`;
      const now = $("[data-now]", strip);
      now.style.left = `${(at / HOUR) * 100}%`;
      now.toggleAttribute("data-late", at > HOUR / 2);
      $("[data-old]", strip).textContent = age === 0 ? "Just refreshed" : `Price ${spell(age)} old`;
    }
    field.setAttribute("aria-valuetext", `${spell(at)} into the hour, the price is ${spell(at)} old in cached mode and ${spell(at % 15)} old in realtime mode`);
  };
  const point = (event) => {
    const strip = event.target.closest("[data-every]");
    if (!strip) return;
    const box = strip.getBoundingClientRect();
    read(Math.min(HOUR - 1, Math.max(0, Math.round(((event.clientX - box.left) / box.width) * HOUR))));
  };
  hour.addEventListener("pointermove", point);
  hour.addEventListener("pointerdown", point);
  field.addEventListener("input", () => read(Number(field.value)));
  read(Number(field.value));
}

// Each free Finnhub key lengthens the line you copy and raises the requests a minute it buys.
const keys = $("[data-keys]");
if (keys) {
  const all = keys.dataset.keys.split(",");
  let count = 3;
  const draw = () => {
    const line = all.slice(0, count).join(",");
    $("[data-key-list]", keys).textContent = line;
    $("[data-key-list]", keys).closest("li").querySelector("[data-copy]").dataset.copy = `FINNHUB_API_KEYS=${line}`;
    $("[data-key-count]", keys).textContent = `${count} free ${count === 1 ? "key" : "keys"}`;
    $("[data-key-rate]", keys).textContent = count * 60;
    $$("[data-tick]", keys).forEach((tick, at) => tick.toggleAttribute("data-on", at < count * 6));
    $('[data-step-key="-1"]', keys).disabled = count === 1;
    $('[data-step-key="1"]', keys).disabled = count === all.length;
  };
  on("click", "[data-step-key]", (_, button) => {
    count += Number(button.dataset.stepKey);
    draw();
  });
}

// The list again at the end of the page, as a table whose heading answers it.
const start = $("[data-start]");
const WORDS = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
function drawStart() {
  const count = $("[data-own-count]");
  if (count) {
    count.textContent = list.length;
    const title = $("[data-own-title]");
    title.dataset.none ??= title.textContent;
    title.textContent = list.length === 0 ? title.dataset.none : `${list.length} ${list.length === 1 ? "company" : "companies"} on your list.`;
  }
  if (!start) return;
  const row = $("template[data-row]", start).content.firstElementChild;
  $("[data-rows]", start).replaceChildren(
    ...list.map(({ symbol, name }) => {
      const item = row.cloneNode(true);
      const link = $("a", item);
      link.href = `/s/${encodeURIComponent(symbol)}`;
      link.textContent = name;
      $("p", item).textContent = symbol;
      const star = $("[data-star]", item);
      Object.assign(star.dataset, { star: symbol, name });
      star.hidden = false;
      starred(star);
      // The page has a logo for the twelve; any other company gets its initial.
      const logo = $(`[data-pick="${CSS.escape(symbol)}"] .logo`, start)?.cloneNode(true) ?? initial(name);
      $("[data-logo]", item).append(logo);
      return item;
    }),
  );
  $$("[data-pick]", start).forEach((pick) => (pick.hidden = has(pick.dataset.pick)));
  $("[data-add]", start).hidden = $$("[data-pick]", start).every((pick) => pick.hidden);
  $("[data-start-name]", start).textContent = list.length === 0 ? "one company" : list.length === 1 ? list[0].name : `your ${WORDS[list.length] ?? list.length} companies`;
  const note = $("[data-start-note]", start);
  note.dataset.none ??= note.textContent;
  note.textContent = list.length === 0 ? note.dataset.none : note.dataset.ready;
}
const initial = (name) => {
  const mark = document.createElement("span");
  mark.className = "grid place-items-center rounded-[6px] bg-white/10 text-[14px] text-white/70";
  mark.textContent = name[0]?.toUpperCase() ?? "?";
  return mark;
};
if (start) {
  on("click", "[data-pick]", (_, { dataset }) => {
    $("[data-add]", start).open = false;
    add(dataset.pick, dataset.name);
  });
  // The list itself is on screen here, so its bar steps aside.
  new IntersectionObserver(([entry]) => {
    covered = entry.isIntersecting;
    drawList();
  }, { rootMargin: "0px 0px -20% 0px" }).observe(start);
}
drawList();
