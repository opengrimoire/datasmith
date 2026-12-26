/** A name that no column has. */
export function unused(name: string, heads: readonly { readonly name: string }[]): string {
  const isUsed = (one: string): boolean => heads.some((head) => head.name === one);
  let next = name;
  for (let number = 2; isUsed(next); number += 1) next = `${name} (${String(number)})`;
  return next;
}
