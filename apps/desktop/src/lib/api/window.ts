import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { System } from "./system.ts";

/** The window of the app. */
export const appWindow: System = {
  call: (name, input) => invoke("call", { name, input }),
  chooseFiles: () => invoke<string[]>("choose_files"),
  chooseFolder: () => invoke<string | null>("choose_folder"),
  chooseRecipe: () => invoke<string | null>("choose_recipe"),
  chooseDestination: (place) => invoke<string | null>("choose_destination", { place }),
  onDrop: (listener) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "over") return;
      listener.over(payload.type === "enter");
      if (payload.type === "drop") listener.drop(payload.paths);
    }),
  onLeave: (listener) => listen("leave", listener),
  leave: () => invoke("leave"),
  frame: {
    minimize: () => getCurrentWindow().minimize(),
    toggle: () => getCurrentWindow().toggleMaximize(),
    close: () => getCurrentWindow().close(),
    isMaximized: () => getCurrentWindow().isMaximized(),
  },
};
