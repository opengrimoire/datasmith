/** A name that no column has. Large and small letters are the same, as in the names of a database. */
export function unused(name: string, heads: readonly { readonly name: string }[]): string {
  const used = heads.map((head) => head.name.toLowerCase());
  let next = name;
  for (let number = 2; used.includes(next.toLowerCase()); number += 1) next = `${name} (${String(number)})`;
  return next;
}
