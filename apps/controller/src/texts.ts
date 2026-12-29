import type { Trouble } from "./link";

const ORDINALS = new Intl.PluralRules("en", { type: "ordinal" });

const ENGLISH = {
  acceleration: "Gas and drift",
  accelerationAutomatic: "Automatically",
  accelerationManual: "By hand",
  back: "Back",
  brake: "Brake",
  connecting: "Connecting to the screen…",
  down: "Down",
  drift: "Drift",
  gas: "Gas",
  interrupted: "Connection lost, one moment…",
  left: "Left",
  motionRefused:
    "Safari refused access to the motion sensors. Close and open this tab again to allow it, or steer with a finger.",
  page: "Next page",
  play: "Play",
  playing: (number: number) => `Connected. You are player ${number}.`,
  preparing: "Ready?",
  rank: (rank: number) => {
    const endings: Partial<Record<Intl.LDMLPluralRule, string>> = {
      one: "st",
      two: "nd",
      few: "rd",
    };
    return `${rank}${endings[ORDINALS.select(rank)] ?? "th"}`;
  },
  ready: "Ready!",
  retry: "Try again",
  right: "Right",
  scan: "Scan the code on the screen of the game.",
  settings: "Settings",
  standings: "Ranks",
  startRace: "Start",
  steering: "Steer",
  steeringTilt: "By tilting",
  steeringTouch: "With a finger",
  troubles: {
    unknownStation: "This code is no longer valid. Scan the one on the screen.",
    stationFull: "Ten phones are already connected to this screen.",
    unreachable:
      "The computer running the game has no network. Plug it in or connect it to the Wi-Fi.",
    silent: "The game does not answer. Check that it is open.",
    malformed: "This page does not match the version of the game. Update the game.",
    server: "The server cannot be reached. Check your connection.",
    network:
      "The phone cannot reach the computer, even through the server. Put both on the same Wi-Fi, or try another network.",
  } satisfies Record<Trouble, string>,
  up: "Up",
  waiting: "You will play in the next race.",
  waitingConnected: "Connected. You will play in the next race.",
};

export type Texts = typeof ENGLISH;

const FRENCH: Texts = {
  acceleration: "Gaz et dérapage",
  accelerationAutomatic: "Automatique",
  accelerationManual: "À la main",
  back: "Retour",
  brake: "Frein",
  connecting: "Connexion à l’écran…",
  down: "Bas",
  drift: "Dérapage",
  gas: "Gaz",
  interrupted: "Connexion perdue, un instant…",
  left: "Gauche",
  motionRefused:
    "Safari a refusé l’accès aux capteurs. Fermez puis rouvrez l’onglet pour l’accorder, ou dirigez au doigt.",
  page: "Page suivante",
  play: "Jouer",
  playing: (number) => `Connecté. Vous êtes le joueur ${number}.`,
  preparing: "Prêt ?",
  rank: (rank) => (rank === 1 ? "1er" : `${rank}e`),
  ready: "Prêt !",
  retry: "Réessayer",
  right: "Droite",
  scan: "Scannez le code affiché sur l’écran du jeu.",
  settings: "Réglages",
  standings: "Places",
  startRace: "Démarrer",
  steering: "Diriger",
  steeringTilt: "En inclinant",
  steeringTouch: "Au doigt",
  troubles: {
    unknownStation: "Ce code n’est plus valable. Scannez celui qui est à l’écran.",
    stationFull: "Dix téléphones sont déjà connectés à cet écran.",
    unreachable: "L’ordinateur du jeu n’a pas de réseau. Branchez-le ou connectez-le au Wi-Fi.",
    silent: "Le jeu ne répond pas. Vérifiez qu’il est ouvert.",
    malformed: "Cette page ne correspond pas à la version du jeu. Mettez le jeu à jour.",
    server: "Le serveur est injoignable. Vérifiez votre connexion.",
    network:
      "Le téléphone ne peut pas joindre l’ordinateur, même par le serveur. Mettez-les sur le même Wi-Fi, ou essayez un autre réseau.",
  },
  up: "Haut",
  waiting: "Vous jouerez à la prochaine course.",
  waitingConnected: "Connecté. Vous jouerez à la prochaine course.",
};

const CATALOGUE = { en: ENGLISH, fr: FRENCH };

export type Language = keyof typeof CATALOGUE;

const isKnown = (language: string): language is Language => Object.hasOwn(CATALOGUE, language);

/** The first language of the phone that the game speaks. */
export function languageOf(preferred: readonly string[]): Language {
  const languages = preferred.map((tag) => tag.toLowerCase().split("-", 1)[0] ?? "");
  return languages.find(isKnown) ?? "en";
}

export const textsIn = (language: Language): Texts => CATALOGUE[language];

/** The text an element of the page names in `data-text`. */
export function label(texts: Texts, name: string): string {
  const text = Object.hasOwn(texts, name) ? texts[name as keyof Texts] : undefined;
  if (typeof text !== "string") throw new Error(`"${name}" is no label`);
  return text;
}
