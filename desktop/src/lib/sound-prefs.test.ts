import assert from "node:assert/strict";
import test from "node:test";
import { muteLabel, silenced, toneFor, type SoundPrefs } from "./sound-prefs.ts";

const base: SoundPrefs = {
  muted: false,
  muteUntil: null,
  volume: 0.6,
  hostile: "ping",
  capital: "deep",
  custom: false,
};

test("mute persists as a flag and a deadline, and tones stay on the two kinds", () => {
  assert.equal(silenced(base, 1_000), false);
  assert.equal(silenced({ ...base, muted: true }, 1_000), true);
  assert.equal(silenced({ ...base, muteUntil: 1_900 }, 1_000), true);
  assert.equal(silenced({ ...base, muteUntil: 1_000 }, 1_000), false);
  assert.equal(muteLabel({ ...base, muted: true }, 1_000), "Muted");
  assert.equal(muteLabel({ ...base, muteUntil: 1_000 + 15 * 60 }, 1_000), "Muted 15m");
  assert.equal(toneFor("hostile", { ...base, hostile: "soft" }), "soft");
  assert.equal(toneFor("cyno", { ...base, capital: "ping" }), "ping");
  assert.equal(toneFor("hostile", { ...base, hostile: "custom", custom: false }), "ping");
  const saved = JSON.stringify({ ...base, muted: true, volume: 0.4 });
  const loaded = JSON.parse(saved) as SoundPrefs;
  assert.equal(loaded.muted, true);
  assert.equal(loaded.volume, 0.4);
  assert.equal(loaded.hostile, "ping");
});
