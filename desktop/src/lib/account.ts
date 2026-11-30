import type { SessionView } from "./api";

/** Ask the pilot to confirm this is their main Alliance Auth account. */
export function needsMasterPrompt(session: SessionView | null): boolean {
  if (!session?.signedIn) {
    return false;
  }
  if (!session.mainCharacter) {
    return true;
  }
  const guest = (session.stateName ?? "").toLowerCase() === "guest";
  return guest && session.characters.length <= 1 && !session.isStaff && !session.isSuperuser;
}

export function signedInLabel(session: SessionView): string {
  const who = session.mainCharacter ?? session.username ?? "this account";
  const state = session.stateName ?? "no state";
  return `${who} (${state})`;
}
