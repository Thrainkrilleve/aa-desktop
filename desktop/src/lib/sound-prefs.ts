export type SoundPrefs = {
  muted: boolean;
  muteUntil: number | null;
  volume: number;
  hostile: string;
  capital: string;
  custom: boolean;
};

export const TONES = ["ping", "deep", "soft", "custom"] as const;

export function silenced(prefs: SoundPrefs, now: number): boolean {
  if (prefs.muted) {
    return true;
  }
  return prefs.muteUntil !== null && now < prefs.muteUntil;
}

export function toneFor(kind: string, prefs: SoundPrefs): string {
  const chosen = kind === "capital" || kind === "cyno" ? prefs.capital : prefs.hostile;
  if (chosen === "custom" && !prefs.custom) {
    return kind === "capital" || kind === "cyno" ? "deep" : "ping";
  }
  return TONES.includes(chosen as (typeof TONES)[number]) ? chosen : "ping";
}

export async function playClip(url: string, volume: number): Promise<void> {
  const audio = new Audio(url);
  audio.volume = Math.min(1, Math.max(0, volume));
  await audio.play();
}

export function muteLabel(prefs: SoundPrefs, now: number): string {
  if (prefs.muted) {
    return "Muted";
  }
  if (prefs.muteUntil !== null && now < prefs.muteUntil) {
    const minutes = Math.max(1, Math.ceil((prefs.muteUntil - now) / 60));
    return `Muted ${minutes}m`;
  }
  return "Mute";
}
