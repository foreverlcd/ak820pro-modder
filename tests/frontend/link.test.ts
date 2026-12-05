// Run with `pnpm test` (Node's built-in runner; Node strips the types).
import { test } from "node:test";
import assert from "node:assert/strict";
import { CABLE_ONLY, SLEEPY_HINT, linkLabel, withSleepyHint } from "../../src/link.ts";

test("link labels", () => {
  assert.equal(linkLabel("cable"), "Cable USB");
  assert.equal(linkLabel("receiver"), "2.4G (receptor)");
  assert.equal(linkLabel(null), "Sin conexión");
  assert.equal(CABLE_ONLY, "Disponible solo con cable USB");
});

test("receiver no-ack errors carry the wake-up hint once", () => {
  const backend = `El receptor 2.4G no confirmó la orden. ${SLEEPY_HINT}`;
  assert.equal(withSleepyHint(backend), backend);
  assert.ok(withSleepyHint("The 2.4 GHz receiver did not acknowledge").endsWith(SLEEPY_HINT));
  assert.equal(withSleepyHint("HID error: device busy"), "HID error: device busy");
});
