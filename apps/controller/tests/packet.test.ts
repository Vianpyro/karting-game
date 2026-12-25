import { expect, test } from "vitest";
import vectors from "../../../crates/protocol/vectors/drive_packet.json";
import { encode, type Packet } from "../src/packet";

test.each(vectors)("packet $sequence has the bytes the station reads", ({ bytes, ...packet }) => {
  expect([...encode(packet as Packet)]).toEqual(bytes);
});
