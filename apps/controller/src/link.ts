import type { Ask } from "./generated/Ask";
import type { Menu } from "./generated/Menu";
import type { PairReply } from "./generated/PairReply";
import type { PairRequest } from "./generated/PairRequest";
import type { Refusal } from "./generated/Refusal";
import type { Seat } from "./generated/Seat";
import type { Standings } from "./generated/Standings";

const SERVER_PATIENCE = 8_000;
const CHANNEL_PATIENCE = 8_000;
const RETRY = 1_000;
const RETRIES = 5;

/** `server` cannot be reached, or `network` keeps the phone and the station apart. */
export type Trouble = Refusal | "server" | "network";

export type LinkState =
  | { type: "connecting" }
  | { type: "open"; seat: Seat; menu: Menu }
  | { type: "failed"; trouble: Trouble };

class Failure extends Error {
  constructor(readonly trouble: Trouble) {
    super(trouble);
  }
}

/** A new code or another network is needed. Trying again would give the same result. */
const FINAL: ReadonlySet<Trouble> = new Set(["unknownStation", "stationFull", "malformed"]);

/** The connection of this phone to its station, opened again when it is lost. */
export class Link {
  #drive: RTCDataChannel | undefined;
  #menu: RTCDataChannel | undefined;
  #peer: RTCPeerConnection | undefined;
  /** What fails after a new start belongs to the past. */
  #attempt = 0;

  constructor(
    private readonly token: string,
    private readonly phone: string,
    private readonly show: (state: LinkState) => void,
    private readonly tell: (standings: Standings) => void,
  ) {}

  start(): void {
    void this.#connect(++this.#attempt, RETRIES);
  }

  /** Tells the station at once, which would otherwise wait for several seconds. */
  stop(): void {
    this.#attempt++;
    this.#drive = undefined;
    this.#peer?.close();
  }

  /** Dropped when the connection is closed or late, since the next packet replaces this one. */
  send(packet: Uint8Array<ArrayBuffer>): void {
    if (this.#drive?.readyState === "open" && this.#drive.bufferedAmount === 0) {
      this.#drive.send(packet);
    }
  }

  ask(ask: Ask): void {
    if (this.#menu?.readyState === "open") this.#menu.send(JSON.stringify(ask));
  }

  async #connect(attempt: number, retries: number): Promise<void> {
    this.#peer?.close();
    this.show({ type: "connecting" });
    try {
      await this.#open(attempt);
    } catch (error) {
      if (attempt !== this.#attempt) return;
      this.#peer?.close();
      const trouble = error instanceof Failure ? error.trouble : "network";
      if (retries === 0 || FINAL.has(trouble)) {
        this.show({ type: "failed", trouble });
        return;
      }
      await new Promise((done) => setTimeout(done, RETRY));
      if (attempt === this.#attempt) await this.#connect(attempt, retries - 1);
    }
  }

  async #open(attempt: number): Promise<void> {
    const peer = new RTCPeerConnection();
    this.#peer = peer;
    const drive = peer.createDataChannel("drive", { ordered: false, maxRetransmits: 0 });
    // The game may speak on these before this side is done connecting, and nobody would repeat it.
    let seat: Seat = { type: "waiting" };
    let menu: Menu = "closed";
    const show = () => this.show({ type: "open", seat, menu });
    const read = <T>(label: string, use: (message: T) => void) => {
      const channel = peer.createDataChannel(label);
      channel.onmessage = async ({ data }: MessageEvent<string | Blob | ArrayBuffer>) => {
        const text = typeof data === "string" ? data : await new Response(data).text();
        if (attempt === this.#attempt && peer.connectionState !== "closed") {
          use(JSON.parse(text) as T);
        }
      };
      return channel;
    };
    read<Seat>("seat", (given) => {
      seat = given;
      if (this.#drive === drive) show();
    });
    // An older game ignores these channels.
    read<Standings>("standings", this.tell);
    this.#menu = read<Menu>("menu", (given) => {
      menu = given;
      if (this.#drive === drive) show();
    });
    await peer.setLocalDescription();
    // The station learns the address of the phone from its first datagram. The server need not.
    const offer = (peer.localDescription?.sdp ?? "").replace(/^a=(candidate|end-of).*\r\n/gm, "");

    const reply = await askServer({ token: this.token, phone: this.phone, offer });
    if (reply.type === "refused") throw new Failure(reply.reason);
    await peer.setRemoteDescription({ type: "answer", sdp: reply.sdp });
    if (reply.relay) await peer.addIceCandidate(candidateOf(reply.relay));
    await opened(drive);
    if (attempt !== this.#attempt) {
      peer.close();
      return;
    }

    this.#drive = drive;
    show();
    const lost = () => {
      if (attempt === this.#attempt && this.#drive === drive) {
        this.#drive = undefined;
        this.start();
      }
    };
    drive.onclose = lost;
    peer.onconnectionstatechange = () => {
      if (peer.connectionState === "failed") lost();
    };
  }
}

/** The server only gives addresses of IPv4. */
function candidateOf(relay: string): RTCIceCandidateInit {
  const at = relay.replace(":", " ");
  return {
    candidate: `candidate:relay 1 udp 1 ${at} typ relay raddr 0.0.0.0 rport 0`,
    sdpMLineIndex: 0,
  };
}

function opened(channel: RTCDataChannel): Promise<void> {
  if (channel.readyState === "open") return Promise.resolve();
  return new Promise((done, fail) => {
    const timer = setTimeout(() => fail(new Failure("network")), CHANNEL_PATIENCE);
    channel.onopen = () => {
      clearTimeout(timer);
      done();
    };
  });
}

function askServer(request: PairRequest): Promise<PairReply> {
  return new Promise((done, fail) => {
    const socket = new WebSocket(new URL("/phone", location.href.replace(/^http/, "ws")));
    const unreachable = () => {
      socket.close();
      fail(new Failure("server"));
    };
    const timer = setTimeout(unreachable, SERVER_PATIENCE);
    socket.onopen = () => socket.send(JSON.stringify(request));
    socket.onmessage = ({ data }: MessageEvent<string>) => {
      clearTimeout(timer);
      socket.close();
      done(JSON.parse(data) as PairReply);
    };
    socket.onclose = unreachable;
  });
}
