import { floating } from "./floating.ts";

const DELAY = 400;

/**
 * Shows a short text next to an element, for the pointer and for the keyboard. The text must only repeat the name of
 * the element, because a touch screen does not show it.
 *
 * @param text - The text.
 */
export function tip(text: string) {
  return (element: HTMLElement): (() => void) => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let shown: { surface: HTMLElement; stop: () => void } | undefined;
    const show = (): void => {
      if (shown !== undefined) return;
      const surface = document.createElement("div");
      surface.className =
        "fixed m-0 max-w-80 rounded-md border border-rule bg-raised px-2 py-1 text-[0.78125rem] leading-4 text-text shadow-float";
      surface.setAttribute("aria-hidden", "true");
      surface.textContent = text;
      document.body.append(surface);
      shown = { surface, stop: floating(element, "bottom")(surface) };
    };
    const hide = (): void => {
      clearTimeout(timer);
      shown?.stop();
      shown?.surface.remove();
      shown = undefined;
    };
    const enter = (): void => {
      clearTimeout(timer);
      timer = setTimeout(show, DELAY);
    };
    const focus = (): void => {
      if (element.matches(":focus-visible")) show();
    };
    const listeners = { pointerenter: enter, pointerleave: hide, pointerdown: hide, focus, blur: hide };
    for (const [name, listener] of Object.entries(listeners)) element.addEventListener(name, listener);
    return () => {
      hide();
      for (const [name, listener] of Object.entries(listeners)) element.removeEventListener(name, listener);
    };
  };
}
