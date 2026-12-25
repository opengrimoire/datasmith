/** Every text of the interface in English. The other catalogs must have the same parts. */
export const en = {
  common: {
    cancel: "Cancel",
    close: "Close",
    back: "Back",
    retry: "Try again",
    nothingFound: "Nothing found",
  },
  settings: {
    theme: "Theme",
    language: "Language",
    system: "Same as the system",
    light: "Light",
    dark: "Dark",
  },
  problems: {
    request: "This version of the app does not know that action.",
    nothing_open: "The table is not open anymore. Open the project again.",
    storage: "The working data could not be read or written. Your files were not changed.",
    resources: "There was not enough memory or disk space. Your files were not changed.",
    internal: "Something went wrong in the app. Your files were not changed.",
  },
};

/** The shape of a catalog. */
export type Catalog = typeof en;
