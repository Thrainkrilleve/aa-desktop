/** The route a nav button selects. Intel & Map is a real view, not a no-op. */
export function followNav<T extends string>(next: T): T {
  return next;
}

/** The Command Deck center pane for a route. */
export function showsIntelDeck(route: string): boolean {
  return route === "intel";
}
