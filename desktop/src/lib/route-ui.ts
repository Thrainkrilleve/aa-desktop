export type RouteHopView = {
  systemId: number;
  name: string;
  region: string;
  security: number;
  bridge: boolean;
  hostile: boolean;
};

export function defaultOrigin(alts: { systemName: string }[]): string {
  return alts.find((alt) => alt.systemName.trim().length > 0)?.systemName ?? "";
}

export function stepText(hop: RouteHopView): string {
  const bits = [hop.name];
  if (hop.bridge) {
    bits.push("bridge");
  }
  if (hop.hostile) {
    bits.push("intel");
  }
  return bits.join(" · ");
}

export function jumpLabel(jumps: number): string {
  if (jumps === 1) {
    return "1 jump";
  }
  return `${jumps} jumps`;
}
