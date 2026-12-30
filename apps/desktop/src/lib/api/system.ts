/** What the interface needs from the computer around it. */
export interface System {
  /** Runs a command. It throws the problem as Rust sends it. */
  call: (name: string, input: unknown) => Promise<unknown>;
  /** Asks the person for files, and gives their places. */
  chooseFiles: () => Promise<string[]>;
  /** Asks the person for one folder with files. */
  chooseFolder: () => Promise<string | null>;
  /** Asks the person for one file with a recipe. */
  chooseRecipe: () => Promise<string | null>;
  /** Asks the person where a file goes. It starts at a place, and gives the chosen one. */
  chooseDestination: (place: string) => Promise<string | null>;
  /** Listens to files that somebody drags over the window. It gives a function that stops it. */
  onDrop: (listener: DropListener) => Promise<() => void>;
  /** Listens to a person who closes the window while a run saves. The window waits. It gives a function that stops it. */
  onLeave: (listener: () => void) => Promise<() => void>;
  /** Closes the window, also during a run. */
  leave: () => Promise<void>;
  /** The frame of the window. The system draws none, so the app has its own buttons. */
  frame: Frame;
}

/** What the buttons of the title bar do to the window. */
export interface Frame {
  /** Hides the window in the task bar. */
  minimize: () => Promise<void>;
  /** Fills the screen, or goes back to the size before. */
  toggle: () => Promise<void>;
  /** Asks to close the window, as the button of a system does. A run that saves can ask first. */
  close: () => Promise<void>;
  /** Whether the window fills the screen. */
  isMaximized: () => Promise<boolean>;
}

/** Hears about dragged files. */
export interface DropListener {
  /** Files are over the window, or they left it. */
  over: (isOver: boolean) => void;
  /** Files were dropped. */
  drop: (paths: string[]) => void;
}

/**
 * The system of this window. A browser has it only during development, where a small server stands in for the app. The
 * condition is a constant of the build, so the app does not contain that part.
 */
export const system: Promise<System> =
  import.meta.env.DEV && typeof window !== "undefined" && !("__TAURI_INTERNALS__" in window)
    ? import("./bridge.ts").then((module) => module.bridge)
    : import("./window.ts").then((module) => module.appWindow);
