export type Settings = {
  steering: "touch" | "tilt";
  driving: "automatic" | "manual";
};

const DEFAULTS: Settings = { steering: "touch", driving: "automatic" };
const SETTINGS = "settings";
const PHONE = "phone";

// Private browsing may refuse storage. The phone then only forgets when the page closes.
function read(name: string): string | null {
  try {
    return localStorage.getItem(name);
  } catch {
    return null;
  }
}

function write(name: string, value: string): void {
  try {
    localStorage.setItem(name, value);
  } catch {}
}

export function parseSettings(text: string | null): Settings {
  const [steering, driving] = (text ?? "").split(" ");
  return {
    steering: steering === "tilt" ? "tilt" : DEFAULTS.steering,
    driving: driving === "manual" ? "manual" : DEFAULTS.driving,
  };
}

export const loadSettings = (): Settings => parseSettings(read(SETTINGS));

export function saveSettings({ steering, driving }: Settings): void {
  write(SETTINGS, `${steering} ${driving}`);
}

/** Tells this phone from the others when it returns after a cut. */
export function phoneKey(): string {
  const known = read(PHONE);
  if (known && /^[0-9a-f]{32}$/.test(known)) return known;
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  const key = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  write(PHONE, key);
  return key;
}
