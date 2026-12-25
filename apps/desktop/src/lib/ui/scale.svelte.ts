/** The size of the root text that the design uses, in pixels. */
const NORMAL = 16;

/**
 * How much larger the text is than in the design: 2 for a person who made it twice as large. Parts that calculate
 * their places in pixels multiply by it, because CSS cannot do it for them.
 */
class Scale {
  value = $state(1);

  /** Follows the size of the text while an element is on the page. The element is as high as one `rem`. */
  readonly follow = (node: HTMLElement): (() => void) => {
    const observer = new ResizeObserver(() => {
      const size = Number.parseFloat(getComputedStyle(node).height);
      if (size > 0) this.value = size / NORMAL;
    });
    observer.observe(node);
    return () => {
      observer.disconnect();
    };
  };
}

export const scale = new Scale();
