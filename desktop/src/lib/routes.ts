export type Route =
  | "dashboard"
  | "leaderboard"
  | "my-stats"
  | "uploader"
  | "events"
  | "fleets"
  | "fleet"
  | "uploads"
  | "privacy"
  | "session"
  | "compare"
  | "settings"
  | "intel"
  | "local"
  | "timers"
  | "debug";

export function routeTitle(route: Route): string {
  switch (route) {
    case "dashboard":
      return "Dashboard";
    case "leaderboard":
      return "Leaderboard";
    case "my-stats":
      return "My Stats";
    case "uploader":
      return "Log Uploader";
    case "events":
      return "Events";
    case "fleets":
    case "fleet":
      return "Fleets";
    case "uploads":
      return "My Uploads";
    case "privacy":
      return "Privacy & ESI";
    case "session":
      return "Session";
    case "compare":
      return "Compare";
    case "settings":
      return "Servers & Settings";
    case "intel":
      return "Intel & Map";
    case "local":
      return "Local & D-Scan";
    case "timers":
      return "Timers";
    case "debug":
      return "Debug";
  }
}
