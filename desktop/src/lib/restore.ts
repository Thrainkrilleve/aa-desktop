export type RestoreSession = { signedIn: boolean };
export type RestoreServer = { active: boolean };

/**
 * Load servers, then the saved session. If a server is saved but the first
 * read is still signed out, try again: startup refresh can still be in
 * flight, and the keychain token is only useful if the UI asks again.
 */
export async function restoreOnLaunch<T extends RestoreSession, S extends RestoreServer>(input: {
  servers: () => Promise<S[]>;
  session: () => Promise<T>;
  attempts?: number;
  wait?: (ms: number) => Promise<void>;
}): Promise<{ servers: S[]; session: T }> {
  const servers = await input.servers();
  const attempts = input.attempts ?? 4;
  const wait = input.wait ?? ((ms: number) => new Promise((resolve) => setTimeout(resolve, ms)));
  let session = await input.session();
  const hasServer = servers.length > 0;
  for (let attempt = 1; hasServer && !session.signedIn && attempt < attempts; attempt += 1) {
    await wait(400 * attempt);
    session = await input.session();
  }
  return { servers, session };
}

/**
 * A background restore can finish after the first session read. A signed-in
 * push wins over that earlier signed-out read, and it still needs the server
 * info fetch the first paint skipped.
 */
export function keepSession<T extends RestoreSession>(
  painted: T | null,
  launched: T,
  pushedSinceLaunch: boolean,
): T {
  if (launched.signedIn) {
    return launched;
  }
  if (pushedSinceLaunch && painted?.signedIn) {
    return painted;
  }
  return launched;
}

export function shouldLoadServerInfo(session: RestoreSession): boolean {
  return session.signedIn;
}
