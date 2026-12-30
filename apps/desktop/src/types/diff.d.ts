declare module 'diff' {
  export interface Change {
    value: string;
    added?: boolean;
    removed?: boolean;
    count?: number;
  }

  export interface DiffLinesOptions {
    newlineIsToken?: boolean;
    ignoreWhitespace?: boolean;
    ignoreCase?: boolean;
  }

  export function diffLines(
    oldStr: string,
    newStr: string,
    options?: DiffLinesOptions,
  ): Change[];
}
