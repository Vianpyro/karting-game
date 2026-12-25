import { type Circle, pressed, Slider } from "./fingers";
import { Link, type LinkState, type Trouble } from "./link";
import { encode, type Packet } from "./packet";
import { type Mount, mountOf, pageTurn, sky, tiltSteer, toControls, type Vector } from "./posture";
import { loadSettings, parseSettings, phoneKey, type Settings, saveSettings } from "./settings";

const PACKETS_PER_SECOND = 60;

type ButtonName = "drift" | "brake" | "accelerate";

const TROUBLES: Record<Trouble, string> = {
  unknownStation: "Ce code n’est plus valable. Scannez celui qui est à l’écran.",
  stationFull: "Dix téléphones sont déjà connectés à cet écran.",
  unreachable:
    "L’ordinateur du jeu n’est relié à aucun réseau local. Branchez-le ou connectez-le au Wi-Fi.",
  silent: "Le jeu ne répond pas. Vérifiez qu’il est ouvert.",
  malformed: "Cette page ne correspond pas à la version du jeu. Mettez le jeu à jour.",
  server: "Le serveur est injoignable. Vérifiez votre connexion.",
  network:
    "Le téléphone ne trouve pas l’ordinateur. Mettez-les sur le même Wi-Fi, qui ne doit pas être un réseau invité, et vérifiez le pare-feu de l’ordinateur.",
};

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
const buttons = [...drive.querySelectorAll<HTMLElement>("[data-button]")];

let settings = loadSettings();
let mount: Mount = 90;
let up: Vector | undefined;
let slider: { finger: number; at: Slider; from: Vector } | undefined;
const fingers = new Map<number, Vector>();
let held = new Set<ButtonName>();
let steer = 0;
let sequence = 0;

const token = location.hash.slice(1);
const link = new Link(token, phoneKey(), showLink);

function showLink(state: LinkState): void {
  const open = state.type === "open";
  play.disabled = !open;
  retry.hidden = state.type !== "failed";
  form.hidden = state.type === "failed";
  if (state.type === "failed") {
    status.textContent = TROUBLES[state.trouble];
    stopDriving();
    return;
  }
  if (!open) {
    status.textContent = "Connexion à l’écran…";
    notice.textContent = "Connexion perdue, un instant…";
    return;
  }
  if (state.seat.type === "waiting") {
    status.textContent = "Connecté. Vous jouerez à la prochaine course.";
    notice.textContent = "Vous jouerez à la prochaine course.";
    number.textContent = "";
    document.body.style.removeProperty("--kart");
    return;
  }
  status.textContent = `Connecté. Vous êtes le joueur ${state.seat.number}.`;
  notice.textContent = "";
  number.textContent = String(state.seat.number);
  document.body.style.setProperty("--kart", `rgb(${state.seat.color.join(" ")})`);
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
    status.textContent =
      "Safari a refusé l’accès aux capteurs. Fermez puis rouvrez l’onglet pour l’accorder, ou dirigez au doigt.";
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
  const accelerates = settings.acceleration === "automatic" || held.has("accelerate");
  const pedal: Packet["pedal"] = held.has("brake") ? "brake" : accelerates ? "accelerate" : "coast";
  sequence = (sequence + 1) % 65536;
  const drift = held.has("drift") ? "down" : "up";
  link.send(encode({ sequence, steer, pedal, drift, itemUses: 0, throw: "forward" }));
}

drive.addEventListener("pointerdown", (event) => {
  if ((event.target as Element).closest("#leave")) return;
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
      if (!(event.target as Element).closest("#leave")) event.preventDefault();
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
  status.textContent = "Scannez le code affiché sur l’écran du jeu.";
}
