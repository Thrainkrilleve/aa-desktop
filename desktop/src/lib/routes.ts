export type Route = "dashboard" | "leaderboard" | "my-stats" | "uploader" | "settings";

export const ROUTES: Route[] = ["dashboard", "leaderboard", "my-stats", "uploader", "settings"];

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
    case "settings":
      return "Servers & Settings";
  }
}
