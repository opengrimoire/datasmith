/** Takes the focus while an element exists, and gives it back when nothing else took it. */
export function holdFocus(node: HTMLElement): () => void {
  const before = document.activeElement;
  node.focus();
  return () => {
    const lost = document.activeElement === document.body || document.activeElement === null;
    if (lost && before instanceof HTMLElement) before.focus();
  };
}
