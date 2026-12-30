import type { System } from "./system.ts";

/** Where the development server passes requests to the example `bridge` of the crate `ds-app`. */
const ADDRESS = "/bridge";

async function send(path: string, body: BodyInit): Promise<unknown> {
  const response = await fetch(`${ADDRESS}/${path}`, { method: "POST", body });
  const answer: unknown = await response.json();
  // Rust sends the same value that the window of the app would throw.
  if (!response.ok) throw answer;
  return answer;
}

/** A browser does not say where a file is, so the bridge keeps a copy and gives its place. */
async function keep(files: Iterable<File>): Promise<string[]> {
  const paths: string[] = [];
  for (const file of files) {
    const path = await send(`files/${encodeURIComponent(file.name)}`, file);
    if (typeof path === "string") paths.push(path);
  }
  return paths;
}

/** Keeps a copy of the files directly in a folder, and gives the place of the copy. */
async function keepFolder(files: Iterable<File>): Promise<string[]> {
  const key = crypto.randomUUID();
  let place: string | null = null;
  for (const file of files) {
    const [folder, name, deeper] = file.webkitRelativePath.split("/");
    if (folder === undefined || name === undefined || deeper !== undefined) continue;
    const path = ["folders", key, encodeURIComponent(folder), encodeURIComponent(name)].join("/");
    const answer = await send(path, file);
    if (typeof answer === "string") place = answer;
  }
  return place === null ? [] : [place];
}

function choose(what: "file" | "files" | "folder"): Promise<string[]> {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = what === "files";
    input.webkitdirectory = what === "folder";
    input.addEventListener("change", () => {
      (what === "folder" ? keepFolder : keep)(input.files ?? []).then(resolve, reject);
    });
    input.addEventListener("cancel", () => {
      resolve([]);
    });
    input.click();
  });
}

/** A browser does not say where it saves a file, so the person writes the place. */
function write(place: string): Promise<string | null> {
  return new Promise((resolve) => {
    const dialog = document.createElement("dialog");
    const form = document.createElement("form");
    const input = document.createElement("input");
    form.method = "dialog";
    input.ariaLabel = "Path";
    input.value = place;
    form.append(input);
    dialog.append(form);
    dialog.addEventListener("cancel", () => {
      input.value = "";
    });
    dialog.addEventListener("close", () => {
      dialog.remove();
      resolve(input.value === "" ? null : input.value);
    });
    document.body.append(dialog);
    dialog.showModal();
  });
}

/** The commands of the app in a browser. */
export const bridge: System = {
  call: (name, input) => send(`call/${name}`, JSON.stringify(input)),
  chooseFiles: () => choose("files"),
  chooseFolder: async () => (await choose("folder"))[0] ?? null,
  chooseRecipe: async () => (await choose("file"))[0] ?? null,
  chooseDestination: write,
  onDrop: (listener) => {
    const stop = new AbortController();
    const { signal } = stop;
    const over = (event: DragEvent): void => {
      event.preventDefault();
      listener.over(true);
    };
    const leave = (event: DragEvent): void => {
      if (event.relatedTarget === null) listener.over(false);
    };
    const drop = (event: DragEvent): void => {
      event.preventDefault();
      listener.over(false);
      void keep(event.dataTransfer?.files ?? []).then(listener.drop);
    };
    window.addEventListener("dragover", over, { signal });
    window.addEventListener("dragleave", leave, { signal });
    window.addEventListener("drop", drop, { signal });
    return Promise.resolve(() => {
      stop.abort();
    });
  },
  // A browser closes its own tabs.
  onLeave: () => Promise.resolve(() => undefined),
  leave: () => Promise.resolve(),
  // A browser has its own frame, so the buttons of the app do nothing.
  frame: {
    minimize: () => Promise.resolve(),
    toggle: () => Promise.resolve(),
    close: () => Promise.resolve(),
    isMaximized: () => Promise.resolve(false),
  },
};
