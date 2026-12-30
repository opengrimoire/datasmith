import {
  type Placement,
  type VirtualElement,
  autoUpdate,
  computePosition,
  flip,
  offset,
  shift,
  size,
} from "@floating-ui/dom";

/** What a floating surface stands next to: an element, or a point such as the pointer. */
export type Anchor = Element | VirtualElement;

/** An anchor at a point of the window. */
export function point(x: number, y: number): Anchor {
  return { getBoundingClientRect: () => new DOMRect(x, y, 0, 0) };
}

/**
 * Shows an element above everything, next to its anchor, while it exists.
 *
 * @param anchor - What it stands next to.
 * @param placement - The side that is tried first.
 * @param wide - True to be at least as wide as the anchor.
 */
export function floating(anchor: Anchor, placement: Placement, wide = false) {
  return (surface: HTMLElement): (() => void) => {
    surface.popover = "manual";
    surface.showPopover();
    const place = async (): Promise<void> => {
      const { x, y } = await computePosition(anchor, surface, {
        placement,
        strategy: "fixed",
        middleware: [
          offset(4),
          flip({ padding: 8 }),
          shift({ padding: 8 }),
          size({
            padding: 8,
            apply: ({ availableHeight, rects }) => {
              surface.style.maxHeight = `${Math.max(120, availableHeight)}px`;
              if (wide) surface.style.minWidth = `${rects.reference.width}px`;
            },
          }),
        ],
      });
      surface.style.left = `${x}px`;
      surface.style.top = `${y}px`;
    };
    return autoUpdate(anchor, surface, () => void place());
  };
}

/** Calls a function when the person presses the pointer outside of the elements. */
export function outside(inside: () => (Element | undefined)[], close: () => void): () => void {
  const pressed = (event: PointerEvent): void => {
    const target = event.target;
    if (target instanceof Node && !inside().some((element) => element?.contains(target))) close();
  };
  document.addEventListener("pointerdown", pressed, true);
  return () => {
    document.removeEventListener("pointerdown", pressed, true);
  };
}
