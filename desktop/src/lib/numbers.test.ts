import assert from "node:assert/strict";
import test from "node:test";
import {
  formatCompareValue,
  formatCount,
  formatIsk,
  formatLeaderboardValue,
  formatPercent,
  formatRate,
} from "./numbers.ts";

test("compact ISK matches the website filter", () => {
  assert.equal(formatIsk(0), "0 ISK");
  assert.equal(formatIsk("999"), "999 ISK");
  assert.equal(formatIsk(1000), "1.00K ISK");
  assert.equal(formatIsk(1500), "1.50K ISK");
  assert.equal(formatIsk("21251070.20028322880841594174"), "21.25M ISK");
  assert.equal(formatIsk(1234567890), "1.23B ISK");
  assert.equal(formatIsk(1e12), "1.00T ISK");
  assert.equal(formatIsk(-2_500_000), "-2.50M ISK");
  assert.equal(formatIsk("21251070.20028322880841594174", "ISK/h"), "21.25M ISK/h");
});

test("missing money stays blank so the view can show a dash", () => {
  assert.equal(formatIsk(null), "");
  assert.equal(formatIsk(undefined), "");
  assert.equal(formatIsk(""), "");
  assert.equal(formatIsk("not-a-number"), "");
});

test("DPS and percents drop the long fraction", () => {
  assert.equal(formatRate(1234.56), "1,234.6");
  assert.equal(formatRate("0.04"), "0.0");
  assert.equal(formatPercent(33.6), "34");
  assert.equal(formatPercent("12.2"), "12");
  assert.equal(formatCount("534541.4"), "534,541");
});

test("compare and leaderboard kinds pick the right formatter", () => {
  assert.equal(formatCompareValue("isk", "21251070.2"), "21.25M ISK");
  assert.equal(formatCompareValue("rate", 88.24), "88.2");
  assert.equal(formatCompareValue("percent", 66.4), "66%");
  assert.equal(formatCompareValue("number", 1200.2), "1,200");
  assert.equal(formatCompareValue("text", "Example Pilot"), "Example Pilot");
  assert.equal(formatCompareValue("isk", null), "—");
  assert.equal(formatLeaderboardValue("isk_per_hour", 2_125_1070.2), "21.25M ISK/h");
  assert.equal(formatLeaderboardValue("payout_isk", 5_000_000), "5.00M ISK");
  assert.equal(formatLeaderboardValue("damage_out", 534541), "534,541");
});
