export function listFiles(dir: string): string[];
export function checkBuild(
  dist: string,
  pages: string[],
  localDirs: (string | undefined)[],
): { built: string[]; problems: string[] };
export const TYPES: Record<string, string[]>;
export function checkServed(dir: string, base: URL): Promise<{ files: string[]; problems: string[] }>;
