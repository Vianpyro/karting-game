import { type Circle, pressed, Slider } from "./fingers";
import type { Ask } from "./generated/Ask";
import type { Menu } from "./generated/Menu";
import type { Seat } from "./generated/Seat";
import type { Standings } from "./generated/Standings";
import { Link, type LinkState } from "./link";
import { encode, type Packet } from "./packet";
import { type Mount, mountOf, pageTurn, sky, tiltSteer, toControls, type Vector } from "./posture";
import { loadSettings, parseSettings, phoneKey, type Settings, saveSettings } from "./settings";
import { clock, shownOf } from "./standings";
import { label, languageOf, textsIn } from "./texts";

const PACKETS_PER_SECOND = 60;
/** Before an arrow that stays down moves again, then between two moves, in milliseconds. */
const FIRST_MOVE = 350;
const NEXT_MOVE = 120;

type ButtonName = "drift" | "brake" | "accelerate" | "standings";

function element<T extends HTMLElement = HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`#${id} is missing`);
  return found as T;
}

const start = element("start");
const status = element("status");
const form = element<HTMLFormElement>("settings");
const play = element<HTMLButtonElement>("play");
const retry = element("retry");
const drive = element("drive");
const wheel = element("wheel");
const knob = element("knob");
const number = element("number");
const notice = element("notice");
const rank = element("rank");
const table = element("standings");
const remote = element("remote");
const ready = remote.querySelector<HTMLElement>("[data-ask=ready]");
const asking = [...remote.querySelectorAll<HTMLElement>("[data-ask]")];
const buttons = [...drive.querySelectorAll<HTMLElement>("[data-button]")];

const language = languageOf(navigator.languages);
const texts = textsIn(language);
document.documentElement.lang = language;
for (const shown of document.querySelectorAll<HTMLElement>("[data-text]")) {
  shown.textContent = label(texts, shown.dataset.text ?? "");
}

for (const shown of document.querySelectorAll<HTMLElement>("[data-label]")) {
  shown.ariaLabel = label(texts, shown.dataset.label ?? "");
}

let settings = loadSettings();
let mount: Mount = 90;
let up: Vector | undefined;
let slider: { finger: number; at: Slider; from: Vector } | undefined;
const fingers = new Map<number, Vector>();
let held = new Set<ButtonName>();
let steer = 0;
let sequence = 0;
let seat: Seat = { type: "waiting" };
let standings: Standings = { lines: [] };
let moving: ReturnType<typeof setTimeout> | undefined;

const token = location.hash.slice(1);
const link = new Link(token, phoneKey(), showLink, (told) => {
  standings = told;
  showStandings();
});

function showLink(state: LinkState): void {
  const open = state.type === "open";
  play.disabled = !open;
  showRemote(open ? state.menu : "closed");
  retry.hidden = state.type !== "failed";
  form.hidden = state.type === "failed";
  if (state.type === "failed") {
    status.textContent = texts.troubles[state.trouble];
    stopDriving();
    return;
  }
  if (!open) {
    status.textContent = texts.connecting;
    notice.textContent = texts.interrupted;
    return;
  }
  seat = state.seat;
  showStandings();
  showReadiness(state.seat);
  if (state.seat.type === "waiting") {
    status.textContent = texts.waitingConnected;
    notice.textContent = texts.waiting;
    number.textContent = "";
    document.body.style.removeProperty("--kart");
    return;
  }
  status.textContent = texts.playing(state.seat.number);
  notice.textContent = "";
  number.textContent = String(state.seat.number);
  document.body.style.setProperty("--kart", `rgb(${state.seat.color.join(" ")})`);
}

/** It takes the place of what drives, since nothing moves behind a menu. */
function showRemote(menu: Menu): void {
  const isShown = menu !== "closed";
  if (isShown === remote.hidden) {
    remote.hidden = !isShown;
    letGo();
    release();
  }
  for (const button of asking) {
    if (button.dataset.ask === "start") button.hidden = menu === "guest";
  }
}

/** An older game never tells it, and would not hear the answer. */
function showReadiness(seat: Seat): void {
  const readiness = seat.type === "playing" ? seat.readiness : undefined;
  // After the finish, the button of the drift says it.
  drive.toggleAttribute("data-asked", readiness !== undefined);
  for (const button of buttons) {
    if (button.dataset.button !== "drift") continue;
    button.textContent = readiness === undefined ? texts.drift : texts[readiness];
    button.toggleAttribute("data-ready", readiness === "ready");
  }
  if (!ready) return;
  ready.hidden = readiness === undefined;
  if (readiness === undefined) return;
  ready.textContent = texts[readiness];
  ready.toggleAttribute("data-held", readiness === "ready");
}

function ask(button: HTMLElement): void {
  link.ask(button.dataset.ask as Ask);
}

function letGo(): void {
  clearTimeout(moving);
  moving = undefined;
}

function moveAgain(button: HTMLElement, after: number): void {
  moving = setTimeout(() => {
    ask(button);
    moveAgain(button, NEXT_MOVE);
  }, after);
}

function showStandings(): void {
  const shown = shownOf(standings, seat);
  rank.textContent = shown.type === "rank" ? texts.rank(shown.rank) : "";
  const watches = shown.type === "table";
  if (watches !== drive.hasAttribute("data-watching")) {
    drive.toggleAttribute("data-watching", watches);
    release();
  }
  table.replaceChildren(
    ...(shown.type === "table" ? shown.lines : []).map(({ number, color, time }, place) => {
      const row = document.createElement("li");
      const cell = (name: string, text: string) => {
        const cell = row.appendChild(document.createElement("span"));
        cell.className = name;
        cell.textContent = text;
        return cell;
      };
      cell("place", texts.rank(place + 1));
      cell("kart", String(number)).style.background = `rgb(${color.join(" ")})`;
      cell("time", time === null ? "" : clock(time));
      row.toggleAttribute("data-own", shown.type === "table" && shown.own === number);
      return row;
    }),
  );
}

const screenAngle = () => screen.orientation?.angle ?? 0;

/** Safari asks the player, and only during a tap. */
async function allowMotion(): Promise<boolean> {
  const event = DeviceOrientationEvent as typeof DeviceOrientationEvent & {
    requestPermission?: () => Promise<PermissionState>;
  };
  if (!event.requestPermission) return true;
  return (await event.requestPermission().catch(() => "denied")) === "granted";
}

async function startDriving(): Promise<void> {
  if (settings.steering === "tilt" && !(await allowMotion())) {
    status.textContent = texts.motionRefused;
    return;
  }
  mount = mountOf(up, screenAngle());
  drive.dataset.steering = settings.steering;
  drive.dataset.acceleration = settings.acceleration;
  start.hidden = true;
  drive.hidden = false;
  turnControls();
  void keepAwake();
}

function stopDriving(): void {
  release();
  start.hidden = false;
  drive.hidden = true;
}

function release(): void {
  slider = undefined;
  steer = 0;
  fingers.clear();
  readFingers();
}

/** Keeps the controls in landscape whatever Safari does with the page. */
function turnControls(): void {
  const turn = pageTurn(mount, screenAngle());
  const sideways = turn % 180 !== 0;
  drive.style.width = sideways ? "100vh" : "100vw";
  drive.style.height = sideways ? "100vw" : "100vh";
  drive.style.width = sideways ? "100dvh" : "100dvw";
  drive.style.height = sideways ? "100dvw" : "100dvh";
  drive.style.transform = `translate(-50%, -50%) rotate(${turn}deg)`;
}

async function keepAwake(): Promise<void> {
  await navigator.wakeLock?.request("screen").catch(() => undefined);
}

function readFingers(): void {
  const circles = buttons
    .filter((button) => button.offsetParent !== null)
    .map((button): [ButtonName, Circle] => {
      const box = button.getBoundingClientRect();
      return [
        button.dataset.button as ButtonName,
        { x: box.x + box.width / 2, y: box.y + box.height / 2, radius: box.width / 2 },
      ];
    });
  const now = pressed(fingers.values(), circles);
  const changed = now.size !== held.size || [...now].some((name) => !held.has(name));
  held = now;
  for (const button of buttons) {
    button.toggleAttribute("data-held", held.has(button.dataset.button as ButtonName));
  }
  if (changed) send();
}

function showSteer(): void {
  knob.style.setProperty("--steer", steer.toFixed(3));
}

function send(): void {
  if (drive.hidden) return;
  const { acceleration } = settings;
  const accelerates = acceleration === "automatic" || held.has("accelerate");
  const pedal: Packet["pedal"] = held.has("brake") ? "brake" : accelerates ? "accelerate" : "coast";
  sequence = (sequence + 1) % 65536;
  const drift = held.has("drift") ? "down" : "up";
  const standings = held.has("standings") ? "down" : "up";
  link.send(
    encode({
      sequence,
      steer,
      pedal,
      acceleration,
      drift,
      itemUses: 0,
      throw: "forward",
      standings,
    }),
  );
}

drive.addEventListener("pointerdown", (event) => {
  if ((event.target as Element).closest("button")) return;
  event.preventDefault();
  const at = { x: event.clientX, y: event.clientY };
  const box = wheel.getBoundingClientRect();
  const steers = at.x >= box.left && at.x < box.right && at.y >= box.top && at.y < box.bottom;
  if (settings.steering === "touch" && !slider && steers) {
    slider = { finger: event.pointerId, at: new Slider(0), from: at };
  } else {
    fingers.set(event.pointerId, at);
    readFingers();
  }
});

drive.addEventListener("pointermove", (event) => {
  if (slider?.finger === event.pointerId) {
    const moved = { x: event.clientX - slider.from.x, y: event.clientY - slider.from.y };
    slider.at.move(toControls(moved, pageTurn(mount, screenAngle())).x);
    steer = slider.at.steer;
    showSteer();
  } else if (fingers.has(event.pointerId)) {
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    readFingers();
  }
});

for (const end of ["pointerup", "pointercancel"] as const) {
  drive.addEventListener(end, (event) => {
    if (slider?.finger === event.pointerId) {
      slider = undefined;
      steer = 0;
      showSteer();
      send();
    } else if (fingers.delete(event.pointerId)) {
      readFingers();
    }
  });
}

// Safari would scroll, zoom or select.
for (const gesture of ["touchstart", "touchmove", "contextmenu", "gesturestart"]) {
  drive.addEventListener(
    gesture,
    (event) => {
      if (!(event.target as Element).closest("button")) event.preventDefault();
    },
    { passive: false },
  );
}

window.addEventListener("deviceorientation", ({ beta, gamma }) => {
  if (beta === null || gamma === null) return;
  up = sky(beta, gamma);
  if (drive.hidden || settings.steering !== "tilt") return;
  steer = tiltSteer(up, mount) ?? steer;
  showSteer();
});

screen.orientation?.addEventListener("change", turnControls);
window.addEventListener("resize", turnControls);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    letGo();
    release();
  } else if (!drive.hidden) {
    void keepAwake();
  }
});

form.addEventListener("change", () => {
  const chosen = new FormData(form);
  settings = parseSettings(`${chosen.get("steering")} ${chosen.get("acceleration")}`);
  saveSettings(settings);
});
form.addEventListener("submit", (event) => {
  event.preventDefault();
  void startDriving();
});
retry.addEventListener("click", () => link.start());
element("leave").addEventListener("click", stopDriving);
for (const button of asking) {
  const isArrow = ["up", "left", "right", "down"].includes(button.dataset.ask ?? "");
  button.addEventListener("pointerdown", () => {
    letGo();
    ask(button);
    if (isArrow) moveAgain(button, FIRST_MOVE);
  });
  for (const end of ["pointerup", "pointercancel", "pointerleave"]) {
    button.addEventListener(end, letGo);
  }
  // Pressed without a finger, by a keyboard or a screen reader.
  button.addEventListener("click", ({ detail }) => {
    if (detail === 0) ask(button);
  });
}

function check(name: keyof Settings): void {
  const choice = form.querySelector<HTMLInputElement>(`[name=${name}][value=${settings[name]}]`);
  if (choice) choice.checked = true;
}
check("steering");
check("acceleration");

// Safari keeps a page that was left, and may show it again.
window.addEventListener("pagehide", () => link.stop());
window.addEventListener("pageshow", ({ persisted }) => {
  if (persisted) location.reload();
});

setInterval(send, 1000 / PACKETS_PER_SECOND);
if (/^[0-9a-f]{32}$/.test(token)) {
  link.start();
} else {
  form.hidden = true;
  status.textContent = texts.scan;
}
