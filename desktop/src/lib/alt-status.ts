export type AltStatus = {
  active?: boolean;
  located?: boolean;
  fromYou?: number | null;
  hostileJumps?: number | null;
  online?: boolean;
  updatedAt?: number | null;
};

/** A local or location line within this window counts as online. */
export const FRESH_SECONDS = 20 * 60;

export function isOnline(alt: AltStatus, nowSec: number): boolean {
  if (alt.online === false) {
    return false;
  }
  if (alt.updatedAt == null) {
    return alt.online === true;
  }
  return nowSec - alt.updatedAt < FRESH_SECONDS;
}

export function splitAlts<T extends AltStatus>(alts: T[], nowSec: number): { online: T[]; offline: T[] } {
  const online: T[] = [];
  const offline: T[] = [];
  for (const alt of alts) {
    (isOnline(alt, nowSec) ? online : offline).push(alt);
  }
  return { online, offline };
}

/** One pill. Offline and stale characters get none, so distance is not shown. */
export function altPill(alt: AltStatus): string | null {
  if (alt.online === false) {
    return null;
  }
  if (alt.located === false) {
    return "Unknown";
  }
  if (alt.hostileJumps != null) {
    return alt.hostileJumps === 0 ? "Hostile" : `${alt.hostileJumps}j hostile`;
  }
  if (alt.active) {
    return "Active";
  }
  if (alt.fromYou != null) {
    return alt.fromYou === 0 ? "Here" : `${alt.fromYou}j`;
  }
  return null;
}

/** Badges for one alt. Unknown location is never called safe. */
export function altBadges(alt: AltStatus): string[] {
  if (alt.online === false) {
    return [];
  }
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
