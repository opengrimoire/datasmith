import { type Component, mount } from "svelte";
import Window from "./Window.svelte";
import "./lib/styles/app.css";

/** Shows a page inside the window, with the language and the theme of the person. */
export function start(page: Component): void {
  const target = document.getElementById("app");
  if (target === null) throw new Error("The page has no place for the app");
  mount(Window, { target, props: { page } });
}
