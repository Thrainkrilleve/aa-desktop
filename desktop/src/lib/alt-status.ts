export type AltStatus = {
  active?: boolean;
  located?: boolean;
  fromYou?: number | null;
  hostileJumps?: number | null;
};

/** Badges for one alt. Unknown location is never called safe. */
export function altBadges(alt: AltStatus): string[] {
  if (alt.located === false) {
    return ["Unknown"];
  }
  const badges: string[] = [];
  if (alt.active) {
    badges.push("You");
  } else if (alt.fromYou != null) {
    badges.push(alt.fromYou === 0 ? "With you" : `${alt.fromYou}j from you`);
  }
  if (alt.hostileJumps != null) {
    badges.push(alt.hostileJumps === 0 ? "Hostile in system" : `${alt.hostileJumps}j to hostile`);
  }
  return badges;
}
