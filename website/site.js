// The page reads fine without this file. It adds the drawings and lets you try them.
"use strict";
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const still = matchMedia("(prefers-reduced-motion: reduce)");

/* Drawings: brightness per pixel, turned into dots with an ordered pattern. */
const BAYER = [0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21];
const WHITE = [232, 228, 220], RED = [229, 64, 79];
function plot(image, x, y, light, color) {
  x |= 0; y |= 0;
  if (x < 0 || y < 0 || x >= image.width || y >= image.height) return;
  const i = (y * image.width + x) * 4, on = light > (BAYER[(y & 7) * 8 + (x & 7)] + .5) / 64;
  image.data[i] = color[0]; image.data[i + 1] = color[1]; image.data[i + 2] = color[2]; image.data[i + 3] = on ? 255 : 0;
}
// One slice of twisted thread at x, around y.
function strand(image, x, y, radius, turn, light, color) {
  for (let d = -radius; d <= radius; d++) {
    const round = Math.sqrt(1 - (d / (radius + .5)) ** 2);
    plot(image, x, Math.round(y) + d, light * round * (.55 + .5 * Math.sin((x + d * 1.5 - turn) * .75)), color);
  }
}
// Runs draw(seconds) about 24 times a second while the canvas is on screen, or once if motion is off.
function animate(canvas, draw) {
  let seen = false, last = 0, frame = 0;
  const tick = now => {
    frame = 0;
    if (now - last > 40) { last = now; draw(now / 1000); }
    if (seen && !still.matches) frame = requestAnimationFrame(tick);
  };
  const wake = () => { if (!frame) frame = requestAnimationFrame(tick); };
  new IntersectionObserver(([entry]) => { seen = entry.isIntersecting; if (seen) wake(); }).observe(canvas);
  still.addEventListener("change", wake);
  return () => { last = 0; wake(); };
}

/* Tabs, with arrow keys. */
function tabs(list, pick) {
  const all = $$("[role=tab]", list);
  const choose = tab => {
    for (const t of all) { t.setAttribute("aria-selected", t === tab); t.tabIndex = t === tab ? 0 : -1; }
    pick(tab, all.indexOf(tab));
  };
  list.addEventListener("click", e => { const t = e.target.closest("[role=tab]"); if (t) choose(t); });
  list.addEventListener("keydown", e => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const next = all[(all.indexOf(document.activeElement) + step + all.length) % all.length];
    next.focus(); choose(next);
  });
}

/* Install box */
for (const box of $$("[data-tabs]")) tabs($("[role=tablist]", box), tab => {
  for (const panel of $$("[role=tabpanel]", box)) panel.hidden = panel.id !== tab.getAttribute("aria-controls");
});
for (const button of $$(".copy")) button.addEventListener("click", async () => {
  const code = $("code", button.parentElement);
  try { await navigator.clipboard.writeText(code.textContent); button.textContent = "copied"; }
  catch { getSelection().selectAllChildren(code); button.textContent = "selected"; }
  setTimeout(() => { button.textContent = "copy"; }, 1600);
});

/* A spool of red thread */
{
  const canvas = $("#spool"), g = canvas.getContext("2d");
  animate(canvas, time => {
    const { width: W, height: H } = canvas, image = g.createImageData(W, H), turn = time * 5;
    const cx = 132, top = 44, bottom = 176, R = 56;
    const flange = (y, r) => {
      for (let h = 9; h >= 0; h--) for (let x = -r; x <= r; x++) {
        const nx = x / r, edge = Math.sqrt(1 - nx * nx) * r * .2;
        if (h) plot(image, cx + x, y + edge + h, .1 + .75 * Math.max(0, Math.sqrt(1 - nx * nx) * .7 - nx * .6), WHITE);
        else for (let d = -edge; d <= edge; d++) {
          const hole = Math.hypot(x / 15, d / 3.4);
          plot(image, cx + x, y + d, hole < 1 ? .02 : .42 - nx * .3 + (hole < 1.25 ? .3 : 0), WHITE);
        }
      }
    };
    flange(bottom, 74);
    for (let x = -R; x <= R; x++) {
      const nx = x / R, face = Math.sqrt(1 - nx * nx), curve = face * R * .2;
      const light = Math.max(.04, face * .8 - nx * .55);
      for (let y = top; y < bottom; y++) {
        const wind = .5 + .5 * Math.sin((y + x * .06) * 1.05), fiber = .85 + .15 * Math.sin(Math.asin(nx) * 34 + y * .9 + turn);
        plot(image, cx + x, y + curve + 2, light * (.25 + .85 * wind) * fiber, RED);
      }
    }
    flange(top - 2, 74);
    // The loose end runs off to the right.
    for (let x = cx + 40; x < W; x++) {
      const t = (x - cx - 40) / (W - cx - 40);
      strand(image, x, 128 + 66 * t * t * (3 - 2 * t) + Math.sin(t * 5 + time * .7) * 3 * t, 2, turn * 2, 1.1, RED);
    }
    g.putImageData(image, 0, 0);
  });
}

/* Approval gates */
{
  const MODES = [
    ["every task waits in Inbox before it starts.", "ask"],
    ["tasks you ask for start at once. Claude still asks before it uses a tool.", "start"],
    ["Claude may use its tools too. it still asks before it connects to a new site.", "trust"],
    ["the lead may start its own plans, up to 12 tasks each. new projects start here.", "auto"],
  ];
  let mode = 1;
  const status = $("#gate-status");
  const rows = $$("#lanes li").map((li, n) => {
    const canvas = $("canvas", li), g = canvas.getContext("2d"), state = $(".state", li);
    const row = { li, state, opens: +li.dataset.opens, approved: false, gap: 0, reach: .5 };
    const fit = () => { canvas.width = Math.max(1, canvas.clientWidth >> 1); canvas.height = 38; };
    fit();
    let then = 0;
    row.draw = animate(canvas, time => {
      const W = canvas.width, H = canvas.height, image = g.createImageData(W, H), mid = 19, gate = Math.round(W * .56);
      const dt = still.matches ? 9 : Math.min(.1, time - then); then = time;
      const open = row.open();
      row.gap += ((open ? 1 : 0) - row.gap) * Math.min(1, dt * 7);
      const goal = open ? 1.1 : (gate - 9) / W;
      row.reach = open ? Math.min(goal, row.reach + dt * .55) : (row.reach > goal ? goal : Math.min(goal, row.reach + dt * .55));
      const head = row.reach * W, turn = open ? time * 26 + n * 9 : n * 9;
      for (let x = 0; x < Math.min(W, head); x++) {
        const near = open ? 0 : Math.max(0, 1 - (gate - x) / (W * .3));
        const y = mid + Math.sin(x * .035 + n * 2) * 2 * (1 - near) + Math.sin(x * .16 + time * 1.6) * 4.5 * near * Math.min(1, (gate - 9 - x) / 14);
        const light = Math.min(1, x / 40 + .15) * Math.min(1, (W - x) / 30 + .1);
        strand(image, x, y, 3, turn, light * 1.15, open ? WHITE : RED);
      }
      if (open && head < W) for (let i = 0; i < 26; i++) plot(image, head + (i * 7 % 15), mid + (i * 5 % 13) - 6, .8 - i / 34, WHITE);
      const away = Math.round(row.gap * 7);
      for (let x = -8; x <= 8; x++) for (let d = 0; d < 11; d++) {
        const wide = d < 4 ? 4 + d : 8;
        if (Math.abs(x) > wide) continue;
        const light = d < 2 ? .95 : .5 - x * .035 - d * .014 + (d % 4 === 3 ? -.35 : 0);
        plot(image, gate + x, mid - 1 - d - away, light, WHITE);
        plot(image, gate + x, mid + 1 + d + away, light * .75, WHITE);
      }
      g.putImageData(image, 0, 0);
    });
    new ResizeObserver(() => { fit(); row.draw(); }).observe(canvas);
    row.open = () => row.approved || mode >= row.opens;
    return row;
  });
  const show = () => {
    let waiting = 0;
    for (const row of rows) {
      if (row.open()) row.state.textContent = row.approved ? "approved" : "goes ahead";
      else {
        waiting++;
        const button = document.createElement("button");
        button.type = "button"; button.textContent = "approve once";
        button.setAttribute("aria-label", "approve once: " + row.li.firstElementChild.textContent);
        button.addEventListener("click", () => { row.approved = true; show(); });
        row.state.replaceChildren(button);
      }
      row.draw();
    }
    $("#mode-text").textContent = MODES[mode][0];
    const label = document.createElement("mark");
    label.textContent = waiting ? waiting + " waiting" : "all clear";
    status.replaceChildren(label, waiting ? ` in ${MODES[mode][1]}. your Inbox has ${waiting === 1 ? "one question" : waiting + " questions"}.` : " you let every one of them through.");
  };
  tabs($("#gates [role=tablist]"), (_, n) => { mode = n; for (const row of rows) { row.approved = false; row.reach = Math.min(row.reach, .5); } show(); });
  show();
}

/* One request, four tasks */
{
  const TASKS = {
    1: ["writes the CSV. Codex starts at once.", "Write reports as CSV", "", "codex"],
    2: ["explains it on the help page. Claude Code works beside T-1, in a folder of its own.", "Explain CSV export", "", "claude"],
    3: ["adds the button. OpenCode starts from the branch of T-1, once that is done.", "Add the export button", " --after T-1", "opencode"],
    4: ["tests the export. Codex waits until T-2 and T-3 are done.", "Test the export", " --after T-2,T-3", "codex"],
  };
  // What each task is doing at each step.
  const STEPS = ["waiting waiting waiting waiting", "running running waiting waiting", "done running running waiting", "done done running waiting", "done done done running", "done done done done"];
  const nodes = $$("#plan button.node"), paths = $$("#plan path");
  const el = (tag, text) => Object.assign(document.createElement(tag), { textContent: text });
  const pick = id => {
    const [text, title, after, agent] = TASKS[id];
    for (const node of nodes) node.setAttribute("aria-pressed", node.dataset.task === String(id));
    $("#task-text").replaceChildren(el("mark", "T-" + id), " " + text);
    $("#task-code").replaceChildren(el("b", "threadlane"), " add ", el("q", `"${title}"`), after + "\n", el("b", "threadlane"), ` run T-${id} ${agent}`);
  };
  const step = n => {
    const now = STEPS[n].split(" ");
    for (const node of nodes) node.dataset.state = now[node.dataset.task - 1];
    for (const path of paths) path.setAttribute("class", { running: "live", done: "done" }[now[path.dataset.to - 1]] || "");
  };
  let timer = 0;
  const play = () => {
    clearInterval(timer);
    if (still.matches) return step(5);
    let n = 0; step(0);
    timer = setInterval(() => { step(++n); if (n === 5) clearInterval(timer); }, 1300);
  };
  for (const node of nodes) node.addEventListener("click", () => pick(node.dataset.task));
  $("#replay").addEventListener("click", play);
  pick(3); step(2);
  new IntersectionObserver(([entry], watch) => { if (entry.isIntersecting) { watch.disconnect(); play(); } }, { threshold: .6 }).observe($("#plan .graph"));
}

/* Quote a line of a diff */
{
  const lines = $$("#diff .diff button");
  for (const line of lines) line.addEventListener("click", () => {
    for (const other of lines) other.setAttribute("aria-pressed", other === line);
    $("#quoted").textContent = "> " + line.textContent;
    $("#said").textContent = line.dataset.say || "why does this need to change?";
  });
}

/* Two computers */
{
  const canvas = $("#computers"), g = canvas.getContext("2d");
  const PLACES = [
    ["the board and the agents are on this computer.", [["b", "threadlane"], ["", " add "], ["q", "\"Fix the login test\""], ["", "\n"], ["b", "threadlane"], ["", " run T-1 codex"]]],
    ["the board is on your laptop. the agent works on the other computer.", [["u", "# build-1 is a machine you set up in ~/.ssh/config\n"], ["b", "threadlane"], ["", " run T-1 codex "], ["mark", "--on build-1"]]],
    ["the board and the agents are on the other computer. you open it from here.", [["b", "threadlane"], ["", " space link desk my-mac\n"], ["b", "threadlane"], ["", " "], ["mark", "-s desk"], ["", " tasks"]]],
  ];
  let place = 1;
  const draw = animate(canvas, time => {
    const { width: W, height: H } = canvas, image = g.createImageData(W, H);
    const block = (x0, y0, w, h, light, color = WHITE) => { for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) plot(image, x0 + x, y0 + y, typeof light === "function" ? light(x / w, y / h, x, y) : light, color); };
    for (let i = 0; i < 46; i++) plot(image, (i * 97 + 31) % W, (i * 53 + 11) % 92, (i % 5) / 5, WHITE);
    const text = (seed, live) => (u, v, x, y) => {
      const row = y / 6 | 0, long = 10 + (row * 37 + seed) % 40, shown = live ? (time * 14 + 20) % 90 - row * 6 : 90;
      return y % 6 < 2 && x > 5 && x < Math.min(5 + long, 5 + shown) ? .95 : .05;
    };
    const lap = 30, tower = W - 92, awake = place === 0 ? .8 : .55;
    // laptop
    block(lap, 26, 96, 62, (u, v) => awake - u * .3 - v * .1);
    block(lap + 4, 30, 88, 54, text(3, place === 0), place === 0 ? RED : WHITE);
    for (let y = 0; y < 12; y++) block(lap - y, 89 + y, 96 + y * 2, 1, (u, v, x) => y > 9 ? .85 : y % 3 === 1 && x % 7 < 5 ? .2 : .6 - u * .25);
    // tower, dark while nothing runs there
    const lit = place ? 1 : .3;
    block(tower, 14, 50, 88, u => (.72 - u * .5) * lit);
    block(tower + 50, 18, 12, 82, u => (.16 - u * .1) * lit);
    for (let i = 0; i < 4; i++) block(tower + 6, 21 + i * 11, 38, 6, (u, v, x) => x % 4 < 2 ? .02 : .3 * lit);
    block(tower + 6, 68, 38, 26, text(11, place > 0), place ? RED : WHITE);
    block(0, 103, W, 20, (u, v, x) => .22 * (1 - v) * Math.sin(Math.PI * u) * (Math.abs(x - 78) < 60 || Math.abs(x - tower - 28) < 44 ? .3 : 1));
    if (place) {
      const from = lap + 98, to = tower - 2;
      for (let x = from; x < to; x++) {
        const t = (x - from) / (to - from);
        strand(image, x, 58 + Math.sin(t * Math.PI) * 26 + Math.sin(t * 9 - time) * Math.sin(t * Math.PI) * 2, 2, (place === 1 ? 1 : -1) * time * 22, 1.15, RED);
      }
    }
    g.putImageData(image, 0, 0);
  });
  tabs($("#where [role=tablist]"), (_, n) => {
    place = n;
    $("#where-text").textContent = PLACES[n][0];
    $("#where-code").replaceChildren(...PLACES[n][1].flatMap(([tag, text]) => tag ? [Object.assign(document.createElement(tag), { textContent: text })] : [text]));
    canvas.setAttribute("aria-label", n ? "A laptop and a desktop computer, joined by a red thread" : "A laptop at work, with a dark desktop computer beside it");
    draw();
  });
}
