/** Makes an effect that calls it run again when one of the values changes, also when it does not use them. */
export function dependOn(...values: readonly unknown[]): number {
  return values.length;
}
