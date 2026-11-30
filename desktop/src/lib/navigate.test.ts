import assert from "node:assert/strict";
import test from "node:test";
import { followNav, showsIntelDeck } from "./navigate.ts";
import { routeTitle, type Route } from "./routes.ts";

test("clicking Intel & Map opens the Intel & Map Command Deck", () => {
  let route: Route = "dashboard";
  const clickIntel = () => {
    route = followNav("intel");
  };

  clickIntel();

  assert.equal(route, "intel");
  assert.equal(routeTitle(route), "Intel & Map");
  assert.equal(showsIntelDeck(route), true);
  assert.equal(showsIntelDeck("settings"), false);
});

test("Intel & Map still opens when another page was already showing", () => {
  for (const current of ["dashboard", "settings", "uploader", "local"] as const) {
    let route: Route = current;
    route = followNav("intel");
    assert.equal(showsIntelDeck(route), true, current);
    assert.equal(routeTitle(route), "Intel & Map");
  }
});
