// Tests read the stylesheets Vitest otherwise stubs out. The app itself never touches Node.
declare module "node:fs" {
  export function readFileSync(path: string, encoding: "utf8"): string;
}
