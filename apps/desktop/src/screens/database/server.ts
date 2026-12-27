const HIGHEST_PORT = 65_535;

/** The port that somebody wrote, or `null` when it is not one. */
export function portOf(text: string): number | null {
  const digits = text.trim();
  if (!/^\d{1,5}$/.test(digits)) return null;
  const port = Number(digits);
  return port >= 1 && port <= HIGHEST_PORT ? port : null;
}
