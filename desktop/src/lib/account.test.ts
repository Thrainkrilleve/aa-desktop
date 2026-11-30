import assert from "node:assert/strict";
import test from "node:test";
import { needsMasterPrompt, signedInLabel } from "./account.ts";
import type { SessionView } from "./api.ts";

function session(partial: Partial<SessionView>): SessionView {
  return {
    signedIn: true,
    persistence: "keychain",
    username: "pilot",
    mainCharacter: "Pilot One",
    stateName: "Member",
    warning: null,
    scopes: [],
    characters: [],
    isStaff: false,
    isSuperuser: false,
    groups: [],
    authGroups: [],
    smartGroups: [],
    ...partial,
  };
}

test("a member with a main character is not prompted", () => {
  assert.equal(needsMasterPrompt(session({ characters: [{ characterId: 1, characterName: "Pilot One", corporationId: null, corporationName: null, corporationTicker: null, allianceId: null, allianceName: null, allianceTicker: null, isMain: true }] })), false);
});

test("no main character asks for the master account", () => {
  assert.equal(needsMasterPrompt(session({ mainCharacter: null })), true);
  assert.equal(signedInLabel(session({ mainCharacter: null, stateName: "Guest" })), "pilot (Guest)");
});

test("a lone guest alt is prompted and staff are not", () => {
  const guest = session({
    stateName: "Guest",
    characters: [{ characterId: 2, characterName: "Alt", corporationId: null, corporationName: null, corporationTicker: null, allianceId: null, allianceName: null, allianceTicker: null, isMain: true }],
  });
  assert.equal(needsMasterPrompt(guest), true);
  assert.equal(needsMasterPrompt(session({ ...guest, isSuperuser: true })), false);
  assert.equal(needsMasterPrompt(null), false);
});
