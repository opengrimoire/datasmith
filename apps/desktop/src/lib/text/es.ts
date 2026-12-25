import type { Catalog } from "./en.ts";

/** Every text of the interface in Spanish, for a reader in Mexico. */
export const es: Catalog = {
  common: {
    cancel: "Cancelar",
    close: "Cerrar",
    back: "Volver",
    retry: "Intentar de nuevo",
    nothingFound: "No se encontró nada",
  },
  settings: {
    theme: "Tema",
    language: "Idioma",
    system: "Igual que el sistema",
    light: "Claro",
    dark: "Oscuro",
  },
  problems: {
    request: "Esta versión de la aplicación no conoce esa acción.",
    nothing_open: "La tabla ya no está abierta. Abre el proyecto de nuevo.",
    storage: "No se pudieron leer o guardar los datos de trabajo. Tus archivos no cambiaron.",
    resources: "Faltó memoria o espacio en el disco. Tus archivos no cambiaron.",
    internal: "Algo falló en la aplicación. Tus archivos no cambiaron.",
  },
};
