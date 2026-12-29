/** The driving packet, decoded by `crates/protocol/src/phone.rs`. */

export const PACKET_LENGTH = 8;
const VERSION = 2;
const STEER_STEPS = 32767;
const DRIFT_BIT = 4;
const STANDINGS_BIT = 8;
const MANUAL_BIT = 16;

const PEDALS = { coast: 0, accelerate: 1, brake: 2 } as const;
const THROWS = { forward: 0, backward: 1 } as const;

export type Packet = {
  sequence: number;
  /** From -1, full left, to 1, full right. */
  steer: number;
  pedal: keyof typeof PEDALS;
  /** Whether the kart accelerates and drifts alone. By hand, a drift may tip it. */
  acceleration: "automatic" | "manual";
  drift: "up" | "down";
  itemUses: number;
  throw: keyof typeof THROWS;
  /** Asks the screen for the standings. */
  standings: "up" | "down";
};

export function encode(packet: Packet): Uint8Array<ArrayBuffer> {
  const bytes = new DataView(new ArrayBuffer(PACKET_LENGTH));
  // Halves are rounded away from zero, as in Rust.
  const steps = packet.steer * STEER_STEPS;
  bytes.setUint8(0, VERSION);
  bytes.setUint16(1, packet.sequence, true);
  bytes.setInt16(3, Math.sign(steps) * Math.round(Math.abs(steps)), true);
  const drift = packet.drift === "down" ? DRIFT_BIT : 0;
  const standings = packet.standings === "down" ? STANDINGS_BIT : 0;
  const manual = packet.acceleration === "manual" ? MANUAL_BIT : 0;
  bytes.setUint8(5, PEDALS[packet.pedal] + manual + drift + standings);
  bytes.setUint8(6, packet.itemUses);
  bytes.setUint8(7, THROWS[packet.throw]);
  return new Uint8Array(bytes.buffer);
}
