import type {
  ColumnAsk,
  ColumnKind,
  ColumnNotice,
  DateFormat,
  Encoding,
  Evidence,
  MethodName,
  PeriodName,
  ThingKind,
} from "../api/generated/commands.ts";
import type { Catalog, Texts } from "./en.ts";

const numbers = new Intl.NumberFormat("es-MX");
const lists = new Intl.ListFormat("es-MX", { type: "conjunction" });
const choices = new Intl.ListFormat("es-MX", { type: "disjunction" });
const n = (value: number): string => numbers.format(value);
/** A number with its word. */
const some = (value: number, one: string, more: string): string => `${n(value)} ${value === 1 ? one : more}`;
/** One year, or the first and the last one. */
const years = ([first = 0, last = first]: readonly number[]): string =>
  first === last ? `de ${String(first)}` : `de ${String(first)} a ${String(last)}`;
const rows = (value: number): string => some(value, "fila", "filas");
/** The first names of a list, and how many more there are. */
const list = (names: readonly string[], format = lists): string => {
  const shown = names.length > 4 ? names.slice(0, 3) : names;
  const more = names.length - shown.length;
  return format.format(more > 0 ? [...shown, `${n(more)} más`] : shown);
};

const PERIODS = {
  month: ["mes", "mes"],
  quarter: ["trimestre", "trimestre"],
  year: ["año", "año"],
  fiveYears: ["periodos de 5 años", "periodo de 5 años"],
  tenYears: ["periodos de 10 años", "periodo de 10 años"],
} satisfies Record<PeriodName, [now: string, old: string]>;

/** What a less exact column becomes, and what the person can no longer do with it. */
function priceOf(column: string, before: MethodName, after: MethodName): string {
  switch (after.type) {
    case "period": {
      const old = before.type === "period" ? PERIODS[before.to][1] : "día";
      return `${column}: ${PERIODS[after.to][0]} en lugar de ${old}. Ya no podrás comparar por ${old}.`;
    }
    case "range": {
      const old = before.type === "range" ? `grupos de ${before.size}` : "el número exacto";
      return `${column}: grupos de ${after.size} en lugar de ${old}. Ya no podrás distinguir dos números del mismo grupo.`;
    }
    case "start": {
      const old = before.type === "start" ? `las primeras ${n(before.letters)}` : "el texto completo";
      const now = after.letters === 1 ? "la primera letra" : `las primeras ${n(after.letters)} letras`;
      return `${column}: ${now} en lugar de ${old}. Ya no podrás distinguir valores que empiezan igual.`;
    }
    case "common":
      return `${column}: solo valores comunes. Ya no verás los que tienen pocas personas.`;
    case "remove":
      return `${column}: fuera de la copia. Ya no podrás usarla.`;
    default:
      return column;
  }
}

const kinds: Record<ColumnKind["type"], string> = {
  raw: "Sin decidir",
  text: "Texto",
  integer: "Número entero",
  decimal: "Número decimal",
  date: "Fecha",
  dateTime: "Fecha y hora",
  time: "Hora",
  boolean: "Sí o no",
};

/** What other people can make in a database. */
const things: Record<ThingKind, string> = {
  table: "la tabla",
  view: "la vista",
  index: "el índice",
  trigger: "el disparador",
  policy: "la regla de acceso",
  other: "el objeto",
};

const formats: Record<DateFormat, string> = {
  yearFirst: "año, mes, día",
  dayFirst: "día, mes, año",
  monthFirst: "mes, día, año",
  named: "el mes con letras",
  serial: "el número de una hoja de cálculo",
};

const evidence: Texts<Evidence> = {
  dayFirst: (it) =>
    `Día, mes, año, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  monthFirst: (it) =>
    `Mes, día, año, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  bothOrders: (it) =>
    `${some(it.day, "valor solo permite", "valores solo permiten")} día, mes, año, y ${n(it.month)} solo mes, día, año.`,
  twoWays: (it) =>
    `${some(it.rows, "valor se puede", "valores se pueden")} leer con el día o con el mes primero.`,
  point: (it) =>
    `El punto separa los decimales, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  comma: (it) =>
    `La coma separa los decimales, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  bothMarks: (it) =>
    `${some(it.point, "valor tiene", "valores tienen")} punto decimal, y ${n(it.comma)} coma decimal.`,
  groups: (it) =>
    `${some(it.rows, "valor es", "valores son")} como 1,234 o 1.234. El signo puede ser de miles o de decimales.`,
  leadingZeros: (it) =>
    `Texto, porque ${some(it.rows, "valor empieza", "valores empiezan")} con un cero que un número perdería.`,
};

const asks: Texts<ColumnAsk> = {
  dateOrder: () => "¿Qué va primero, el día o el mes?",
  decimalMark: () => "¿Qué signo separa los decimales?",
  mixedFormats: (it) =>
    it.twoWays
      ? "Las fechas están escritas de varias formas, y algunas se pueden leer de dos maneras. ¿Es correcto?"
      : "Las fechas están escritas de varias formas. ¿Es correcto?",
  missingWord: (it) => `¿\u201c${it.word}\u201d significa que falta el valor?`,
  mostly: (it) =>
    `${some(it.rows, "valor es distinto", "valores son distintos")} a los demás. ¿Es el tipo correcto?`,
  percentages: () => "Algunos valores tienen signo de porcentaje. 5% se vuelve 0.05. ¿Es correcto?",
  serialDates: () => "Estos números pueden ser fechas de una hoja de cálculo. ¿Son fechas?",
  century: () => "Los años tienen dos cifras. ¿Es correcto el siglo?",
  yesNo: () => "La aplicación lee las dos palabras de esta columna como sí y no. ¿Es correcto?",
  identifier: () =>
    "Puede ser un número para hacer cuentas o una clave. Elige el tipo correcto y confírmalo.",
  misfits: (it) => `${some(it.rows, "valor no coincide", "valores no coinciden")}. ¿Es el tipo correcto?`,
  currencies: () => "Hay varias monedas en esta columna. ¿Es correcto?",
};

const notices: Texts<ColumnNotice> = {
  damagedNumbers: (it) =>
    `${some(it.rows, "valor es", "valores son")} como 1.23E+15. Una hoja de cálculo ya perdió cifras, y solo el archivo original las tiene.`,
  damagedText: (it) =>
    `${some(it.rows, "valor tiene", "valores tienen")} letras dañadas. Se perdieron antes de este archivo.`,
  wrongCheckDigits: (it) =>
    `${some(it.rows, "clave tiene", "claves tienen")} un dígito verificador incorrecto.`,
  formulaErrors: (it) => `${some(it.rows, "celda tiene", "celdas tienen")} un error de fórmula.`,
};

/** Every text of the interface in Spanish, for a reader in Mexico. */
export const es: Catalog = {
  common: {
    app: "Datasmith",
    cancel: "Cancelar",
    close: "Cerrar",
    minimize: "Minimizar",
    maximize: "Maximizar",
    restore: "Restaurar el tamaño",
    leave: "Cerrar Datasmith",
    back: "Volver",
    more: "Más",
    retry: "Intentar de nuevo",
    stop: "Detener",
    undo: "Deshacer",
    redo: "Rehacer",
    nothingFound: "No se encontró nada",
    list: (names) => list(names),
    either: (names) => list(names, choices),
    quoted: (word: string) => `\u201c${word}\u201d`,
  },
  values: { yes: "Sí", no: "No" },
  settings: {
    title: "Ajustes",
    theme: "Tema",
    language: "Idioma",
    system: "Igual que el sistema",
    light: "Claro",
    dark: "Oscuro",
    save: "Guardar",
    licenses: {
      title: "Licencias de los paquetes incluidos",
      show: "Mostrar las licencias",
      none: "Este programa no se instaló desde un paquete, así que no tiene el archivo con las licencias.",
    },
    helper: {
      title: "Ayuda de un modelo de lenguaje",
      way: "Cómo llega la aplicación a él",
      ways: {
        off: "Apagada",
        paste: "Copiar y pegar",
        service: "Un servicio con clave",
        local: "Un servidor en esta computadora",
        program: "Un programa en esta computadora, con tu cuenta",
      },
      agent: "Programa",
      agents: {
        claude: "Claude Code, de Anthropic",
        codex: "Codex, de OpenAI",
        antigravity: "Antigravity, de Google",
        other: "Otro agente (ACP)",
      },
      command: "Dónde está el programa",
      commandNote: (name) =>
        `Déjalo vacío, y la aplicación busca \u201c${name}\u201d en las carpetas habituales.`,
      otherCommand: "Nombre o lugar del programa",
      arguments: "Qué lo inicia como agente",
      argumentsNote: "Las palabras después del nombre, separadas por espacios. Por ejemplo: acp",
      modelNote: "Déjalo vacío para el modelo que elige el programa.",
      signIn: (command) =>
        `El programa usa la cuenta que tienes ahí, y la aplicación no tiene ninguna clave. Para iniciar sesión, escribe \u201c${command}\u201d en una terminal.`,
      absent: (name) =>
        `Esta computadora no tiene un programa \u201c${name}\u201d en las carpetas habituales.`,
      form: "Tipo de servicio",
      forms: {
        anthropic: "Anthropic",
        openAi: "OpenAI, o un servicio con la misma forma",
      },
      address: "Dirección",
      model: "Modelo",
      key: "Clave",
      keyKept: "Esta computadora guarda una clave para esta dirección. Escribe otra para reemplazarla.",
      forgetKey: "Olvidar la clave",
      contacts: {
        off: "La aplicación solo contacta los servidores de bases de datos que tú agregas.",
        paste:
          "La aplicación solo contacta los servidores de bases de datos que tú agregas. Tú copias el texto y lo pegas en el programa que elijas.",
        sends: (host) =>
          `La aplicación solo contacta los servidores de bases de datos que tú agregas, y ${host} cuando presionas \u201cEnviar\u201d en un texto que puedes leer antes.`,
        program: (name) =>
          `La aplicación solo contacta los servidores de bases de datos que tú agregas. Cuando presionas \u201cEnviar\u201d en un texto que puedes leer antes, inicia ${name}, y ese programa envía el texto a su servicio.`,
      },
    },
  },
  helper: {
    open: "Pedir a un modelo de lenguaje",
    words: "¿Qué debe cambiar en esta tabla?",
    names: "Enviar los nombres de las columnas",
    hidden: (names) =>
      `${some(names, "nombre parece", "nombres parecen")} un valor de los datos, así que el texto tiene un número en su lugar.`,
    leftOut: (columns) =>
      `El texto no describe ${some(columns, "columna más", "columnas más")} de esta tabla.`,
    text: "El texto que sale de esta computadora",
    textNote:
      "No tiene ningún valor de tus datos. El nombre de una columna también puede decir algo privado, así que lee el texto antes.",
    pasteNote:
      "No tiene ningún valor de tus datos. Cópialo en el programa que elijas y pega la respuesta abajo.",
    programNote:
      "No tiene ningún valor de tus datos. El nombre de una columna también puede decir algo privado, así que lee el texto antes. El programa le agrega instrucciones propias.",
    reading: "La aplicación está leyendo la tabla.",
    send: (host) => `Enviar a ${host}`,
    sending: "Esperando la respuesta. Puede tardar unos minutos.",
    copy: "Copiar el texto",
    copied: "Copiado",
    notCopied: "No se pudo copiar el texto. Selecciónalo y cópialo tú.",
    answer: "La respuesta",
    read: "Leer la respuesta",
    notMeasured:
      "Nadie midió qué tan seguido un modelo propone los pasos correctos. Cada paso se abre como uno tuyo: mira su resultado antes de aceptarlo.",
    none: "La respuesta no tiene ningún paso.",
    proposed: (steps) =>
      `La respuesta tiene ${some(steps, "paso", "pasos")}. Ves cada uno antes de que algo cambie.`,
    look: "Ver el primer paso",
    next: (kind, at, of) => `Paso propuesto ${n(at)} de ${n(of)}: ${kind}`,
    drop: "Descartar los pasos propuestos",
    lost: "El siguiente paso propuesto no encaja con la tabla como está ahora, por ejemplo porque necesita un paso que no aceptaste. Los pasos propuestos se descartaron.",
    refusals: {
      notJson: "La respuesta no tiene la forma que pide el texto. No se usó nada de ella.",
      notSteps: "La respuesta no es una lista de pasos. No se usó nada de ella.",
      tooMany: "La respuesta tiene demasiados pasos. Pide menos en una sola petición.",
      unknownStep: "La respuesta tiene algo que no es un paso de esta aplicación. No se usó nada de ella.",
      notAllowed:
        "La respuesta tiene una fórmula, una regla, un pivote o columnas de otra tabla. Un modelo no puede proponer eso aquí. No se usó nada de ella.",
      badName: "La respuesta le da a una columna un nombre que no se puede usar. No se usó nada de ella.",
      badValue:
        "La respuesta tiene un valor que no está en tus palabras. Un modelo nunca ve tus datos, así que escribe en tu petición los valores que un paso necesita.",
      doesNotFit: "Un paso de la respuesta no encaja en esta tabla. No se usó nada de ella.",
    },
  },
  projects: {
    title: "Proyectos",
    unnamed: "Proyecto nuevo",
    exampleName: "Tienda de la esquina",
    example: "Probar con un ejemplo",
    openRecipe: "Abrir una receta compartida",
    name: "Nombre",
    opened: "Última vez abierto",
    actions: (name) => `Acciones para ${name}`,
    deleted: "Eliminados",
    restore: "Restaurar",
    open: "Abrir",
    copy: "Hacer una copia",
    copyName: (name) => `${name} (copia)`,
    delete: "Eliminar",
  },
  project: {
    rename: "Cambiar el nombre del proyecto",
    files: "Archivos",
    clean: "Limpiar",
    database: "Base de datos",
    protect: "Proteger",
    run: "Ejecutar",
    questions: (count) => some(count, "pregunta abierta", "preguntas abiertas"),
    leaving: "La aplicación todavía está guardando",
    leavingStops: "Si sales ahora, el proceso se detiene y lo que había antes queda como estaba.",
    stay: "Seguir guardando",
    leave: "Detener y salir",
    work: {
      reading: "Leyendo",
      preparing: "Preparando la tabla",
      checking: "Revisando",
      saving: "Guardando",
      finished: "Terminado",
      needsDecision: "Esperando una decisión",
      failed: "Falló",
      cancelled: "Detenido",
    },
    stopped: "La tabla todavía no está completa.",
    goOn: "Continuar",
  },
  files: {
    drop: "Suelta archivos aquí, o",
    choose: "elígelos",
    chooseFolder: "Usar una carpeta completa como una tabla",
    folder: "carpeta",
    inFolder: (used, all) => `${n(used)} de ${some(all, "archivo", "archivos")} de la carpeta`,
    states: {
      repeats: (name) => `Tiene el mismo contenido que ${name}`,
      already: (name) => `Ya está en el proyecto, en ${name}`,
      otherKind: "Es de otro tipo que la mayoría",
      letters: "Sus letras están escritas de otra forma que en los demás archivos",
      noTable: "No tiene las columnas de los demás archivos",
      unclear: "Tiene más de una tabla con las columnas de los demás archivos",
      otherWay: (columns) => `Sus valores están escritos de otra forma: ${columns}`,
    },
    lacks: (columns) => `No tiene ${columns}`,
    more: (columns) => `Solo este archivo tiene ${columns}, así que eso no se lee`,
    moreTables: (count) => some(count, "tabla más que no se lee", "tablas más que no se leen"),
    moreRows: (count) => `${rows(count)} fuera de sus tablas`,
    columnsWaiting: (name, columns, count) =>
      count === 1
        ? `${name} tiene una columna nueva que no está en ninguna tabla: ${columns}.`
        : `${name} tiene columnas nuevas que no están en ninguna tabla: ${columns}.`,
    addColumns: (count) => (count === 1 ? "Agregarla" : "Agregarlas"),
    neverRead: (count) => (count === 1 ? "Nunca leerla" : "Nunca leerlas"),
    notRead: "No se leen",
    read: "Leer",
    readColumn: (column) => `Leer ${column}`,
    leftOut: "No entra",
    rowsOfFile: (count) => rows(count),
    otherFiles: (count) =>
      `${some(count, "archivo es", "archivos son")} de un tipo que la aplicación no lee.`,
    unnamed: (count) =>
      `${some(count, "archivo tiene un nombre", "archivos tienen nombres")} que la aplicación no puede leer. Cámbia${count === 1 ? "lo para agregar ese archivo" : "los para agregar esos archivos"}.`,
    withName: "Agregar una columna con el nombre del archivo",
    nameOfFile: "Archivo",
    dataOfFiles: (count, files) =>
      `${some(count, "fila", "filas")} de datos en ${some(files, "archivo", "archivos")}`,
    shownFile: (name) => `Este es ${name}. Los demás archivos se leen de la misma forma.`,
    list: "Archivos",
    waiting: "Nuevos",
    none: "Elige un archivo a la izquierda.",
    already: (name) => `Este archivo tiene el mismo contenido que ${name}, que ya está en el proyecto.`,
    again: (name) => `Esta es otra forma de leer ${name}.`,
    add: (count) => (count === 1 ? "Agregar la tabla" : `Agregar ${n(count)} tablas`),
    replace: "Leerlo de esta forma",
    refuse: "No agregar",
    noTables: "No hay una tabla en este archivo.",
    table: (place) => `Tabla ${n(place)}`,
    namesIn: "Nombres en la",
    namesWithout: "sin nombres",
    row: (place) => `fila ${n(place)}`,
    data: (count, first, last) =>
      `${some(count, "fila", "filas")} de datos, de la ${n(first)} a la ${n(last)}`,
    totals: (count) =>
      `${some(count, "fila es un total o repite", "filas son totales o repiten")} los nombres, y se ${count === 1 ? "va" : "van"} a quitar`,
    separatedBy: "separados por",
    separator: "Separador",
    separators: {
      ",": "coma",
      ";": "punto y coma",
      "\t": "tabulador",
      "|": "barra vertical",
      ":": "dos puntos",
      " ": "espacio",
    },
    oneColumn: "nada",
    lettersIn: "letras de",
    letters: "Letras",
    book: "hoja de cálculo",
    database: "base de datos",
    json: "JSON",
    made: { id: "id", place: "lugar", value: "valor" },
    rowsOfData: (count) => `${some(count, "fila", "filas")} de datos`,
    unread: "No se lee:",
    columnOf: (column, table) => `${column} en ${table}`,
    unreadWhy: {
      view: (names) => `${names}: solo es una vista de otras tablas`,
      virtual: (names) => `${names}: otro programa crea sus filas`,
      empty: (names) => `${names}: sin filas`,
      content: (names) => `${names}: imágenes, archivos, letras dañadas o valores muy largos`,
      unreadable: (names) => `${names}: dañada`,
      lists: (names) => `${names}: listas dentro de otras listas`,
      denied: (names) => `${names}: este usuario no tiene permiso para leerla`,
      hidden: (names) => `${names}: el servidor le oculta algunas filas a este usuario`,
    },
    target: "Va a",
    newTable: "una tabla nueva",
    nameOfTable: "Nombre de la tabla",
    sameColumns: (count) => some(count, "columna es igual", "columnas son iguales"),
    similar: (name, count) => `${name} tiene ${n(count)} de estas columnas.`,
    addThere: "Agregar las filas ahí",
    addRows: "Agregar las filas",
    newColumns: (names) => `Solo el archivo tiene: ${names}. Las columnas van al final de la tabla.`,
    goneColumns: (names) => `Solo la tabla tiene: ${names}. Las filas nuevas no tienen valor ahí.`,
    otherWays: (names) => `Quizá están escritas de otra forma que en la tabla: ${names}.`,
    outside: (count) =>
      `${some(count, "fila fuera de las tablas no se va", "filas fuera de las tablas no se van")} a leer:`,
    hiddenSheet: "oculta",
    doubts: {
      letters: "¿Todas las letras se ven bien?",
      header: "¿Esta es la fila con los nombres de las columnas?",
      hiddenRows: (count) =>
        `La hoja de cálculo oculta ${count === null ? "algunas filas" : rows(count)}. ¿Qué hacemos con ellas?`,
      doubtfulTotals: (count) =>
        `${count === null ? "Algunas filas parecen" : some(count, "fila parece", "filas parecen")} el total de otras filas. ¿Qué hacemos con ellas?`,
      singleCells: (count) =>
        `${count === null ? "Algunas filas tienen" : some(count, "fila tiene", "filas tienen")} un solo valor, como un título o una nota. ¿Qué hacemos con ellas?`,
    },
    yes: "Sí",
    choices: { keep: "Conservar", remove: "Quitar", setAside: "Apartar" },
    startHere: "Nombres de las columnas",
    startHereTwo: "Nombres en esta fila y la siguiente",
    startWithout: "Primera fila de datos, sin nombres",
    rawRows: "El archivo tal como es",
    rowActions: (place) => `Acciones para la fila ${n(place)}`,
    before: "Filas anteriores",
    after: "Filas siguientes",
    moreColumns: (count) => some(count, "columna más", "columnas más"),
    lost: "Esta computadora no sabe dónde está el archivo.",
    choosePlace: "Elegir el archivo",
    server: "Tablas de un servidor Postgres",
    useServer: "Usar un servidor Postgres",
    changeServer: "Cambiar el servidor",
    lostFolder: "Esta computadora no sabe dónde está la carpeta.",
    chooseFolderPlace: "Elegir la carpeta",
    readAgain: "Cambiar cómo se lee",
    startsIn: (place) => `La tabla empieza en la fila ${n(place)}`,
  },
  encodings: {
    utf8: "todos los idiomas (UTF-8)",
    utf16Le: "todos los idiomas (UTF-16)",
    utf16Be: "todos los idiomas (UTF-16 BE)",
    windows1252: "Europa occidental y América (Windows-1252)",
    windows1250: "Europa central (Windows-1250)",
    dos850: "programas antiguos (DOS 850)",
    macintosh: "computadoras Mac antiguas (Macintosh)",
  } satisfies Record<Encoding, string>,
  clean: {
    noTables: "Primero agrega una tabla en Archivos.",
    rename: "Cambiar el nombre de la tabla",
    allRows: "Todas las filas",
    empty: "Aquí no hay filas.",
    noRows: "La tabla no tiene filas.",
    sameKey: "Filas que no se distinguen entre sí",
    of: (name, kind) =>
      ({
        fits: `Valores de ${name} que coinciden`,
        doesNotFit: `Valores de ${name} que no coinciden`,
        missing: `Valores que faltan en ${name}`,
      })[kind],
    until: (step) => `La tabla después de: ${step}`,
    copy: "Copiar",
    copyWithNames: "Copiar con los nombres de las columnas",
    edit: "Cambiar este valor",
    openColumn: "Abrir la columna",
    removeColumn: "Quitar la columna",
    keepValue: "Conservar solo las filas con este valor",
    removeValue: "Quitar las filas con este valor",
    keepMissing: "Conservar solo las filas donde falta",
    removeMissing: "Quitar las filas donde falta",
  },
  table: {
    question: "Esta columna tiene una pregunta abierta",
    place: (file, line) => `${file}, fila ${n(line)}`,
    fits: (count) => some(count, "coincide", "coinciden"),
    doesNotFit: (count) => some(count, "no coincide", "no coinciden"),
    missing: (count) => some(count, "falta", "faltan"),
    goes: { removed: "Este paso la quita", setAside: "Este paso la aparta" },
  },
  tests: {
    oneOf: "es",
    notOneOf: "no es",
    contains: "contiene",
    atLeast: "es al menos",
    atMost: "es como máximo",
    empty: "falta",
    notEmpty: "tiene un valor",
    from: "es igual o posterior a",
    until: "es igual o anterior a",
  },
  editor: {
    label: "Valor nuevo",
    save: "Cambiar",
    every: "También cambian todos los valores iguales de esta columna.",
    becomes: (text) => `Se vuelve ${text}`,
    misfit: "Esto no coincide con el tipo de la columna.",
    missing: "Se vuelve un valor que falta.",
  },
  steps: {
    label: "Pasos",
    read: "Filas de los archivos",
    byReading: { keep: "Filas conservadas", remove: "Totales y notas", setAside: "Filas dudosas" },
    required: (column) => `Falta ${column}`,
    noPartner: (columns, table) => `${columns} no está en ${table}`,
    added: "Agregadas para otras tablas",
    joined: "Unidas con otras",
    setAside: "apartadas",
    saved: "Se van a guardar",
    quiet: (count) => some(count, "paso sin cambios en las filas", "pasos sin cambios en las filas"),
    hideQuiet: "Mostrar menos pasos",
    actions: (step) => `Acciones para: ${step}`,
    edit: "Cambiar este paso",
    up: "Subir",
    down: "Bajar",
    see: "Ver la tabla después de este paso",
    turnOff: "Desactivar",
    turnOn: "Activar",
    remove: "Quitar",
    off: "desactivado",
    rename: (column, name) => `${column} ahora es ${name}`,
    removeColumns: (columns) => `Sin ${columns}`,
    clean: (columns, changes) => `${columns}: ${changes}`,
    cleaned: {
      spaces: "espacios limpios",
      accents: "sin acentos",
      case: { lower: "en minúsculas", upper: "en mayúsculas", words: "con mayúscula en cada palabra" },
    },
    copy: (column, name) => `${name} es una copia de ${column}`,
    formula: (name) => `Calcular ${name}`,
    join: (columns, name) => `${name} tiene juntas ${columns}`,
    cut: (column, names) => `${column} en partes: ${names}`,
    fill: (columns) => `Las celdas vacías de ${columns} toman el valor de arriba`,
    broken: {
      noColumn: "No hace nada, porque ya no está una columna que necesita.",
      type: "No hace nada, porque una columna que necesita ahora tiene otro tipo.",
      nothingLeft: "No hace nada, porque no quedaría ninguna columna.",
      sameName: "No hace nada, porque otra columna tiene el mismo nombre.",
      filled: "No hace nada, porque esta columna ya toma valores de arriba.",
      noValues: "No hace nada, porque sus valores no están en esta computadora.",
      value: "No hace nada, porque uno de sus valores ya no es del tipo de la columna.",
      other: "No hace nada después de los cambios anteriores.",
    },
    missing: (columns, words) => `${words} en ${columns} significa que falta`,
    missingUnknown: (columns) => `Palabras para valores que faltan en ${columns}`,
    replace: (columns) => `Valores cambiados en ${columns}`,
    setType: (columns, kind) => `${columns}: ${kind.toLowerCase()}`,
    filter: (keep, conditions) => `${keep ? "Conservar" : "Quitar"} las filas donde ${conditions}`,
    filterKeep: "Conservar solo algunas filas",
    filterRemove: "Quitar algunas filas",
    sameRows: "Las filas iguales, una sola vez",
    duplicates: {
      first: (columns) => `Una fila por cada ${columns}, la primera`,
      last: (columns) => `Una fila por cada ${columns}, la última`,
      largest: (columns, by) => `Una fila por cada ${columns}, con el valor más grande de ${by}`,
      smallest: (columns, by) => `Una fila por cada ${columns}, con el valor más pequeño de ${by}`,
      latest: (columns, by) => `Una fila por cada ${columns}, con lo más reciente de ${by}`,
      earliest: (columns, by) => `Una fila por cada ${columns}, con lo más antiguo de ${by}`,
    },
    lookup: (columns, from) => `${columns} de ${from}`,
    unpivot: (count, label, value) => `${some(count, "columna", "columnas")} a filas, en ${label} y ${value}`,
    pivot: (label, value) => `${label} a columnas, con ${value}`,
    group: (columns, figures) => `Una fila por cada ${columns}, con ${figures}`,
    newRows: "Filas nuevas",
    change: "Cambiar el paso",
    ties: "No está claro cuál se queda",
    noKey: "Sin clave para la otra tabla",
    split: "Una tabla propia",
  },
  unite: {
    which: "Tabla",
    what: (other, into) => `Las filas de ${other} van debajo de las filas de ${into}, y ${other} desaparece.`,
    newColumns: (other, names) => `Solo ${other} tiene: ${names}. Las columnas van al final de la tabla.`,
    goneColumns: (into, names) => `Solo ${into} tiene: ${names}. Las filas nuevas no tienen valor ahí.`,
    otherWays: (names) => `Quizá están escritas de otra forma en las dos tablas: ${names}.`,
    lost: (other, count) =>
      count === 1 ? `Este paso de ${other} desaparece:` : `Estos pasos de ${other} desaparecen:`,
    accept: "Agregar las filas",
    none: "Ninguna otra tabla tiene suficientes de estas columnas.",
    waits: "Los archivos todavía se están leyendo.",
  },
  lookup: {
    table: "Tabla donde buscar",
    pairs: "Cómo encuentra una fila su pareja",
    own: "Buscar el valor de",
    ownAt: (place) => `Buscar el valor de la columna ${n(place)}`,
    there: (table) => `En esta columna de ${table}`,
    thereAt: (table, place) => `En la columna ${n(place)} de ${table}`,
    addPair: "Otra columna también debe coincidir",
    dropPair: (place) => `Quitar la columna ${n(place)}`,
    take: "Columnas que se traen",
    allFound: (table) => `Cada fila encuentra su pareja en ${table}.`,
    withoutPartner: (count, table) =>
      `${rows(count)} no ${count === 1 ? "encuentra" : "encuentran"} pareja en ${table}. Ahí las columnas nuevas quedan vacías.`,
    withoutValue: (count) => `${rows(count)} no ${count === 1 ? "tiene" : "tienen"} un valor para buscar.`,
    onlyAlone: "Mostrar solo las filas sin pareja",
    alone: (count) => `${rows(count)} sin pareja`,
    aloneIn: (step) => `${step}, filas sin pareja`,
    repeated: (table, count) =>
      `${table} tiene ${rows(count)} con un valor que debe estar solo una vez, así que no está claro qué fila cuenta.`,
    chooseOne: "Elegir la fila que se queda",
  },
  rules: {
    what: "Qué debe cumplirse",
    kinds: {
      notEmpty: "Tiene un valor",
      unique: "No se repite",
      range: "Está entre dos límites",
      list: "Está en una lista",
      like: "Está escrito como un ejemplo",
      email: "Es un correo electrónico",
      exists: "Está en otra tabla",
    },
    together: "Solo se repiten las filas con el mismo valor en todas estas columnas.",
    least: "Al menos",
    most: "Como máximo",
    values: "Valores correctos",
    takeValues: (count) => `Agregar ${some(count, "valor", "valores")} de la columna`,
    takeOthers: (count) => `Agregar ${some(count, "valor más", "valores más")} de la columna`,
    tooMany: (count) =>
      `Esta columna tiene más de ${n(count)} valores distintos. Para una lista tan larga, usa otra tabla.`,
    shapes: "Ejemplos correctos",
    moreShapes: "Aquí solo están las formas de escribir más comunes.",
    example: "Otro ejemplo",
    exampleNote: "Las letras y las cifras pueden ser otras: Ab-12 también permite Xy-90.",
    otherwise: "Cuando no se cumple",
    fails: (count) => `${rows(count)} no ${count === 1 ? "cumple" : "cumplen"}.`,
    allPass: "Todas las filas cumplen.",
    onlyFailing: "Mostrar solo las filas que no cumplen",
    stopped: (table, count, rule) =>
      `${rows(count)} de ${table} no ${count === 1 ? "cumple" : "cumplen"} esta regla: ${rule}.`,
    texts: {
      notEmpty: (column) => `Cada ${column} tiene un valor`,
      unique: (columns) => `Cada ${columns} está una sola vez`,
      range: (column, least, most) => {
        if (least !== null && most !== null) return `Cada ${column} está entre ${least} y ${most}`;
        if (least !== null) return `Cada ${column} es al menos ${least}`;
        return most === null
          ? `Cada ${column} está entre sus límites`
          : `Cada ${column} es como máximo ${most}`;
      },
      list: (column) => `Cada ${column} está en su lista`,
      values: (column, values) => `Cada ${column} es ${values}`,
      like: (column) => `Cada ${column} está escrito como sus ejemplos`,
      email: (column) => `Cada ${column} es un correo electrónico`,
      exists: (column, table) => `Cada ${column} está en ${table}`,
    },
  },
  suggestions: {
    label: "Sugerencias",
    refuse: (text) => `No sugerir: ${text}`,
    spaces: (cells) => `${some(cells, "celda tiene", "celdas tienen")} espacios de más`,
    emptyOne: (column) => `${column} siempre está vacía`,
    empty: (count) => `${n(count)} columnas siempre están vacías`,
    periods: (count) => `${n(count)} columnas son meses o fechas que podrían ser filas`,
    fill: (columns, cells) =>
      `${some(cells, "celda vacía", "celdas vacías")} de ${columns} ${cells === 1 ? "podría" : "podrían"} tomar el valor de arriba`,
    spellings: (count, column) =>
      `${some(count, "nombre", "nombres")} de ${column} con más de una forma de escribirse`,
    copies: (count) => `${some(count, "fila es copia exacta", "filas son copias exactas")} de otra`,
    repeated: (count, columns) => `${some(count, "fila repite", "filas repiten")} ${columns} de otra`,
  },
  spellings: {
    groups: "Grupos de formas de escribir",
    none: "Ningún valor de esta columna parece ser lo mismo que otro.",
    joinSure: (count: number) => `Unir los ${n(count)} grupos con las mismas letras`,
    use: (value: string) => `Escribir todos como ${value}`,
    more: "Hay más grupos. Aparecen después de unir estos.",
    leftOut: "Esta columna tiene demasiados valores distintos. Los menos comunes no se compararon.",
  },
  unpivot: {
    start: { month: "Mes", label: "Columna", value: "Valor" },
    columns: "Columnas que se vuelven filas",
    label: "Columna nueva para sus nombres",
    value: "Columna nueva para sus valores",
    leaveOut: "Dejar fuera las celdas sin valor",

    gone: (count) =>
      `${rows(count)} ${count === 1 ? "desaparece, porque no tiene" : "desaparecen, porque no tienen"} ningún valor en estas columnas.`,
  },
  pivot: {
    label: "Columna cuyos valores se vuelven columnas",
    value: "Columna que las llena",
    made: "Columnas nuevas",
    nameOf: (value) => `Nombre de la columna para ${value}`,
    several: "Cuando varias filas llenan la misma celda",
    ask: "Preguntarme",
    shared: (count) =>
      `${rows(count)} llenarían las mismas celdas de las columnas nuevas, y cada celda tiene un valor. Elige cuál cuenta.`,
    tooMany: (count) =>
      `Esta columna tiene más de ${n(count)} valores distintos. Son demasiados para columnas nuevas.`,
    noValues: "Esta columna no tiene valores.",
  },
  group: {
    start: {
      rows: "Filas",
      count: (column) => `Cuenta de ${column}`,
      sum: (column) => `Suma de ${column}`,
      average: (column) => `Promedio de ${column}`,
      smallest: (column) => `${column} (mínimo)`,
      largest: (column) => `${column} (máximo)`,
      earliest: (column) => `${column} (más antiguo)`,
      latest: (column) => `${column} (más reciente)`,
      first: (column) => `${column} (primer valor)`,
      last: (column) => `${column} (último valor)`,
    },
    columns: "Una fila por cada",
    figures: "Resultados",
    what: "Con estos resultados",
    whatAt: (place) => `Resultado ${n(place)}`,
    ofAt: (place) => `Columna del resultado ${n(place)}`,
    nameAt: (place) => `Nombre del resultado ${n(place)}`,
    allRows: "Todas las filas",
    summaries: {
      count: "Cuenta",
      sum: "Suma",
      average: "Promedio",
      smallest: "Mínimo",
      largest: "Máximo",
      first: "Primer valor",
      last: "Último valor",
    },
    days: { smallest: "Lo más antiguo", largest: "Lo más reciente" },
    add: "Otro resultado",
    drop: (place) => `Quitar el resultado ${n(place)}`,
    partial: (count) =>
      `${rows(count)} ${count === 1 ? "está apartada" : "están apartadas"}, así que los resultados no ${count === 1 ? "la" : "las"} incluyen.`,
    without: (count) => `Sin ${rows(count)} ${count === 1 ? "apartada" : "apartadas"}`,
  },
  formula: {
    start: "Resultado",
    label: "Fórmula",
    placeholder: "[Precio] * [Piezas]",
    pieces: "Columnas y funciones",
    signs: "También + - * / y = < > para comparar. El signo & junta textos.",
    aside: (count) =>
      `${rows(count)} ${count === 1 ? "queda apartada" : "quedan apartadas"}, porque ahí la fórmula no tiene resultado, como al dividir entre cero.`,
    onlyAside: "Mostrar solo estas filas",
    wrong: "La fórmula tiene un error.",
    faults: {
      empty: "La fórmula está vacía.",
      sign: (part) => `Una fórmula no puede usar ${part}. Los textos van entre comillas, como "norte".`,
      unfinished: "Falta cerrar unas comillas o un corchete.",
      missing: "Aquí falta algo: una columna, un valor o una función.",
      open: "Falta cerrar este paréntesis.",
      unexpected: (part) => `${part} no va aquí. Puede faltar un signo o una coma antes.`,
      comma: "Escribe los decimales con punto, como 2.5. La coma solo separa las partes de una función.",
      unknownFunction: (part) => `No existe la función ${part}.`,
      unknownColumn: (part) => `No existe la columna ${part}. Los textos van entre comillas.`,
      unclear: (part) =>
        `Varias columnas pueden ser ${part}. Escribe el nombre exactamente como en la tabla.`,
      parts: (least, most) => {
        if (least === most) return `Esta función necesita ${some(least, "parte", "partes")}.`;
        return `Esta función necesita de ${n(least)} a ${some(most, "parte", "partes")}.`;
      },
      kind: (wanted, has) => `Esto debe ser ${wanted}, pero su tipo es \u201c${has}\u201d.`,
      noValue: (wanted) => `Esto debe ser ${wanted}, pero siempre falta.`,
      digits: "Este número tiene demasiados dígitos.",
      tooLarge: "La fórmula es demasiado larga. Calcula una parte en otro paso antes.",
    },
    needs: {
      number: "un número",
      whole: "un número entero",
      text: "un texto",
      day: "una fecha",
      truth: "una comparación, u otra cosa que sea verdadera o falsa",
      order: "un número, una fecha o una hora",
      written: "un valor, y no una comparación",
      same: (kind) => `del tipo \u201c${kind}\u201d como las otras partes`,
    },
    functions: {
      if: { of: "condición, valor, otro valor", note: "Un valor cuando es verdad y otro cuando no" },
      and: { of: "condición, condición", note: "Verdadero cuando todas lo son" },
      or: { of: "condición, condición", note: "Verdadero cuando al menos una lo es" },
      not: { of: "condición", note: "Verdadero cuando no lo es" },
      isBlank: { of: "columna", note: "Verdadero cuando falta el valor" },
      ifBlank: { of: "columna, valor", note: "El primero que no falta" },
      round: { of: "número, decimales", note: "El número más cercano. Una mitad se aleja del cero" },
      abs: { of: "número", note: "El número sin su signo menos" },
      mod: { of: "número, divisor", note: "Lo que sobra de una división" },
      sum: { of: "número, número", note: "La suma de estas columnas en la misma fila" },
      average: { of: "número, número", note: "El promedio de estas columnas en la misma fila" },
      min: { of: "valor, valor", note: "Lo menor o más antiguo en la misma fila" },
      max: { of: "valor, valor", note: "Lo mayor o más reciente en la misma fila" },
      left: { of: "texto, letras", note: "Las primeras letras" },
      right: { of: "texto, letras", note: "Las últimas letras" },
      middle: { of: "texto, inicio, letras", note: "Letras desde un lugar. El primer lugar es 1" },
      length: { of: "texto", note: "Cuántas letras tiene" },
      upper: { of: "texto", note: "TODO EN MAYÚSCULAS" },
      lower: { of: "texto", note: "todo en minúsculas" },
      proper: { of: "texto", note: "La Primera Letra De Cada Palabra" },
      trim: { of: "texto", note: "Sin espacios de más" },
      substitute: { of: "texto, viejo, nuevo", note: "Otro texto en lugar de una parte" },
      contains: {
        of: "texto, parte",
        note: "Verdadero cuando la contiene. No importan acentos ni mayúsculas",
      },
      year: { of: "fecha", note: "El año como número" },
      month: { of: "fecha", note: "El mes, de 1 a 12" },
      day: { of: "fecha", note: "El día del mes" },
      weekday: { of: "fecha", note: "El día de la semana. El domingo es 1" },
      date: { of: "año, mes, día", note: "Una fecha con tres números, o la fecha sin su hora" },
    },
  },
  forms: {
    add: "Agregar un paso",
    searchSteps: "Buscar en los pasos",
    names: {
      filter: "Conservar o quitar filas",
      duplicates: "Quitar filas duplicadas",
      lookup: "Traer columnas de otra tabla",
      unpivot: "Convertir columnas en filas",
      pivot: "Convertir filas en columnas",
      group: "Resumir filas por grupos",
      formula: "Calcular una columna",
      rule: "Revisar los valores",
      remove: "Quitar columnas",
      clean: "Limpiar texto",
      spellings: "Unir formas de escribir parecidas",
      replace: "Reemplazar valores",
      fill: "Llenar celdas vacías desde arriba",
      cut: "Separar una columna",
      join: "Unir columnas",
      copy: "Copiar una columna",
      unite: "Agregar las filas de otra tabla",
    },
    notes: {
      filter: "Solo las filas que cumplen una condición, un filtro",
      duplicates: "Filas que están dos veces, o solo la más reciente de cada cliente",
      lookup: "Cada pedido encuentra su cliente, como con BUSCARV",
      unpivot: "Una tabla con una columna por mes pasa a tener una fila por mes",
      pivot: "Una tabla con una fila por mes pasa a tener una columna por mes",
      group: "Totales y promedios de cada cliente o mes",
      formula: "Una fórmula con otras columnas, como precio por piezas, o con SI",
      rule: "Un código no se repite, un monto tiene límites, una ciudad está en una lista",
      remove: "Deja fuera las columnas que nadie necesita",
      clean: "Espacios de más, acentos, mayúsculas",
      spellings: "Nombres y lugares escritos de varias maneras",
      replace: "Cambia un valor en toda la columna",
      fill: "Para nombres que solo están en la primera fila de un grupo",
      cut: "Una columna se vuelve varias, como nombre y apellido",
      join: "Varias columnas se vuelven una",
      copy: "Conserva la original y cambia la copia",
      unite: "Dos tablas con las mismas columnas se vuelven una, una unión",
    },
    column: "Columna",
    columns: "Columnas",
    search: "Buscar en las columnas",
    copyOf: (name) => `${name} (copia)`,
    newName: "Nombre de la columna nueva",
    spaces: "Quitar espacios de más",
    accents: "Quitar acentos",
    case: "Mayúsculas",
    cases: {
      same: "Dejarlas como están",
      lower: "todo en minúsculas",
      upper: "TODO EN MAYÚSCULAS",
      words: "Mayúscula En Cada Palabra",
    },
    rows: "Filas",
    keeps: { keep: "Conservar las filas donde", remove: "Quitar las filas donde" },
    allOrAny: "Cuántas condiciones",
    all: "todo esto se cumple",
    any: "se cumple algo de esto",
    condition: (place) => `Condición ${n(place)}`,
    test: "Condición",
    addCondition: "Otra condición",
    dropCondition: (place) => `Quitar la condición ${n(place)}`,
    value: (place) => `Valor ${n(place)}`,
    writeLike: (example) => `Escríbelo como ${example}`,
    or: "o",
    goes: (count) => `${count === 1 ? "Sale" : "Salen"} ${rows(count)} de la tabla.`,
    nothingGoes: "Ninguna fila sale de la tabla.",
    onlyGoing: "Mostrar solo las filas que se van",
    ties: (count) =>
      `${count === 1 ? "Se aparta" : "Se apartan"} ${rows(count)}, porque no está claro cuál se queda.`,
    same: "Las filas son duplicadas cuando",
    sames: { all: "todas las columnas son iguales", some: "estas columnas son iguales" },
    sameNote: "Una fila donde falta una de estas columnas nunca es duplicada.",
    stays: "La fila que se queda",
    keepsOne: {
      first: "La primera",
      last: "La última",
      largest: "La más grande o reciente",
      smallest: "La más pequeña o antigua",
    },
    by: "Según esta columna",
    fillNote:
      "Cada celda vacía toma el último valor de arriba en el mismo archivo. También pasa de un grupo a otro, así que revisa el resultado.",
    between: "Entre los valores",
    cutAt: "Separar en",
    separators: {
      nothing: "nada",
      space: "espacio",
      comma: "coma ,",
      semicolon: "punto y coma ;",
      dash: "guion -",
      slash: "diagonal /",
      point: "punto .",
      colon: "dos puntos :",
      underscore: "guion bajo _",
      bar: "barra |",
      line: "línea nueva",
    },
    rest: "Cuando hay más partes que columnas",
    rests: { start: "La última columna toma el resto", end: "La primera columna toma el resto" },
    parts: "Columnas nuevas",
    part: (place) => `Nombre de la columna nueva ${n(place)}`,
    addPart: "Otra columna",
    dropPart: (place) => `Quitar la columna nueva ${n(place)}`,
    pairs: "Valores para reemplazar",
    from: "Valor",
    to: "Valor nuevo",
    pair: { from: (place) => `Valor ${n(place)}`, to: (place) => `Valor nuevo ${n(place)}` },
    toMissing: "falta",
    dropPair: (place) => `Quitar el valor ${n(place)}`,
    made: "Columnas nuevas con sus tipos",
    changes: "Celdas que cambian",
    cells: (count) => some(count, "celda", "celdas"),
    nothingChanges: "No cambia ninguna celda.",
    onlyTouched: "Mostrar solo las filas que cambian",
    becomes: (before, after) => `La tabla tiene ${rows(after)} en lugar de ${n(before)}.`,
    saved: (before, after) => `Filas para guardar: ${n(after)} en lugar de ${n(before)}`,
    breaks: (count) =>
      count === 1 ? "Otro paso dejaría de funcionar:" : "Otros pasos dejarían de funcionar:",
    accept: "Agregar",
    change: "Cambiar",
  },
  column: {
    name: "Nombre",
    type: "Tipo",
    fits: "coinciden",
    doesNotFit: "no coinciden",
    missing: "faltan",
    order: "Orden de la fecha",
    mark: "Escrito como",
    scale: "Decimales",
    markExample: { point: "Punto, como en 1,234.50", comma: "Coma, como en 1.234,50" },
    written: (formats) => `Formas de escribirla: ${formats}`,
    firstYear: "Primer año de dos cifras",
    years: (first, last) => `Dos cifras significan de ${String(first)} a ${String(last)}`,
    confirm: "Sí, es correcto",
    check: "Revisa cómo se lee esta columna.",
    misfits: "Valores que no coinciden con el tipo",
    misfitChoices: {
      setAside: "Apartar la fila, sin guardarla",
      empty: "Dejar el valor vacío",
      stop: "Detenerse y preguntarme",
    },
    words: "Palabras que significan vacío",
    wordsNote: "Escribe una y presiona Enter.",
    dropWord: (word) => `Quitar ${word}`,
    noWord: "Es un valor",
    isMissing: "Significa que falta",
    common: "Valores más comunes",
    counted: (values, different) =>
      different === null
        ? some(values, "valor", "valores")
        : `${some(values, "valor", "valores")}, ${some(different, "distinto", "distintos")}`,
    longest: (letters) => `El más largo tiene ${some(letters, "letra", "letras")}`,
  },
  database: {
    proposals: "Cambios propuestos",
    tables: "Tablas",
    looking: "Buscando qué datos van juntos",
    acceptAll: (count, all) =>
      count === all ? `Aceptar los ${n(count)}` : `Aceptar los ${n(count)} que coinciden por completo`,
    accept: "Aceptar",
    refuse: "Dejar como está",
    spaces: (table, count) =>
      `En ${table}, ${some(count, "celda tiene", "celdas tienen")} espacios de más. Un código con un espacio no es igual al código sin él.`,
    cleanSpaces: "Quitar los espacios",
    same: (table, into) =>
      `${table} y ${into} tienen las mismas columnas. Sus filas pueden estar en una sola tabla, ${into}.`,
    split: (count, columns, table, key, name) =>
      `En ${table}, ${columns} ${count === 1 ? "es igual" : "son iguales"} cada vez que ${key} es igual. ${count === 1 ? "Puede" : "Pueden"} ir en una tabla propia, ${name}.`,
    fewer: (things, all, name) =>
      `${name} tendría ${rows(things)}, y ahora ${rows(all)} repiten esa información.`,
    conflicts: (count, key) =>
      `${rows(count)} ${count === 1 ? "dice" : "dicen"} algo distinto que otras filas con el mismo valor en ${key}. La app pregunta cuál es correcto.`,
    filled: (count, key) =>
      `${rows(count)} ${count === 1 ? "tiene" : "tienen"} una celda vacía donde otras filas con el mismo valor en ${key} tienen un dato.`,
    withoutKey: (count, key) =>
      `${rows(count)} no ${count === 1 ? "tiene" : "tienen"} valor en ${key}, así que ${count === 1 ? "quedaría apartada" : "quedarían apartadas"}.`,
    relation: (table, to, columns) =>
      `Cada fila de ${table} pertenece a una fila de ${to}, por medio de ${columns}.`,
    allFound: (different, to) =>
      different === 1
        ? `Su único valor está en ${to}.`
        : `Los ${n(different)} valores distintos están en ${to}.`,
    someFound: (different, missing, count, to) =>
      `${n(different - missing)} de ${n(different)} valores distintos están en ${to}. ${n(missing)} no ${missing === 1 ? "está" : "están"}, en ${rows(count)}.`,
    becomesText: (column, table) => `${column} de ${table} sería un texto, como en la otra tabla.`,
    isKey: "Cada fila se reconoce por esta columna",
    newNumber: "Número nuevo",
    refersTo: (table) => `→ ${table}`,
    allColumns: (count) => `Mostrar las ${n(count)} columnas`,
    details: (table) => `Cambiar ${table}`,
    name: "Nombre",
    meaning: "Qué significa",
    meaningNote: "Aparece en la página que explica las tablas guardadas.",
    knownBy: "Cada fila se reconoce por",
    changeKey: "Elegir otras columnas",
    useColumns: "Usar estas columnas",
    fixedKey: (table) => `Sus filas vienen de ${table}, y esto es lo que las distingue ahí.`,
    connect: "Conectar con otra tabla",
    connectWith: "Tabla con la que se conecta",
    keyThere: (table) => `Cada fila de ${table} se reconoce por`,
    sameHere: (table) => `${table} lo dice en`,
    connectNow: "Conectar",
    own: "Pasar columnas a una tabla nueva",
    ownName: "Nombre de la tabla nueva",
    ownKey: "Ahí, cada fila se reconoce por",
    ownColumns: (key) => `Columnas que solo dependen de ${key}`,
    ownNow: "Pasar",
    relations: "Cómo se relacionan las tablas",
    without: (table) => `Cuando una fila tiene un valor que no está en ${table}:`,
    ask: "Preguntarme",
    alone: (count) => `${rows(count)} ${count === 1 ? "tiene" : "tienen"} un valor así ahora.`,
    broken:
      "No hace nada, porque cambió una de sus columnas o lo que distingue a las filas de la otra tabla.",
    remove: "Quitar",
    removeRelation: (table, to) => `Quitar la conexión de ${table} con ${to}`,
    where: "Dónde se guardará",
    kind: "Guardar como:",
    kinds: {
      sqlite: { label: "Base de datos SQLite", note: "Un archivo para aplicaciones y desarrolladores." },
      postgres: {
        label: "Base de datos Postgres",
        note: "Tablas en un servidor que muchas personas pueden usar.",
      },
      excel: { label: "Libro de Excel", note: "Una hoja para cada tabla." },
      csv: { label: "Archivos CSV", note: "Una carpeta con un archivo de texto para cada tabla." },
      parquet: {
        label: "Archivos Parquet",
        note: "Una carpeta con un archivo para cada tabla, para herramientas de datos.",
      },
    },
    server: {
      none: "un servidor Postgres",
      choose: "Elegir el servidor",
      about: (schema, user) => `Esquema ${schema}, usuario ${user}`,
      host: "Servidor",
      port: "Puerto",
      badPort: "Un número del 1 al 65535.",
      database: "Base de datos",
      schema: "Esquema",
      schemaNote: "Se crea si no existe.",
      user: "Usuario",
      password: "Contraseña",
      passwordNote:
        "Se guarda en un archivo de esta computadora que solo tu usuario puede abrir. No está cifrada.",
      passwordKept: "Vacía conserva la guardada.",
      protection: "Protección de la conexión:",
      protections: {
        checked: {
          label: "Cifrada, y se comprueba el servidor",
          note: "Nadie entre las dos computadoras puede leer o cambiar los datos.",
        },
        unchecked: {
          label: "Solo cifrada",
          note: "Otra computadora puede hacerse pasar por el servidor.",
        },
        off: { label: "Ninguna", note: "Solo para un servidor en esta computadora." },
      },
      authority: "Archivo con el certificado de la autoridad",
      connect: "Conectar",
      connecting: "Conectando",
    },
    how: "Cuando la base de datos ya existe:",
    ways: {
      replace: { label: "Reemplazar sus tablas", note: "Solo tienen lo que hay ahora en los archivos." },
      add: { label: "Agregar las filas nuevas", note: "Lo que la base de datos ya tiene no cambia." },
      update: {
        label: "Agregar las filas nuevas y actualizar las demás",
        note: "Las filas que no están en los archivos se quedan.",
      },
    },
    onlyNew: (table) =>
      `Ninguna columna dice cuál es cada fila de ${table}, así que se agregan las nuevas y las demás no se actualizan.`,
    otherValues: (table) => `Cuando una fila de ${table} tiene otros valores en los archivos:`,
    blankValues: (table) =>
      `Cuando una celda de ${table} está vacía en los archivos y la base de datos tiene un valor:`,
  },
  protect: {
    firstTitle: "Haz una copia que puedas compartir",
    first:
      "La copia quita o cambia lo que dice quién es una persona. Después la aplicación mide qué podría averiguar alguien todavía.",
    name: "Nombre de la copia",
    receives: "¿Quién la recibe?",
    receivers: {
      team: { label: "Mi equipo", note: "Ya trabaja con estas personas." },
      organization: { label: "Otra organización", note: "Puede conocer a algunas de las personas." },
      everybody: {
        label: "Todo el mundo",
        note: "Cualquiera puede combinarla con otra información, para siempre.",
      },
    },
    add: "Nueva copia",
    make: "Crear la copia",
    rename: "Cambiar el nombre de la copia",
    drop: "Quitar del proyecto",
    dropTitle: (name: string) => `¿Quitar ${name} del proyecto?`,
    dropNote: "Los archivos que ya creó se quedan donde están.",
    looking: "Viendo qué dicen las columnas sobre personas",
    measuring: "Midiendo otra vez",
    about: "Cada fila es sobre:",
    whoColumn: (column: string) => `la persona que ${column} nombra`,
    whoThrough: (table: string) => `la persona de su fila en ${table}`,
    whoNobody: "ninguna persona",
    whoOpen: "Elige",
    whoAsk:
      "Aquí ninguna columna muestra a una persona. Elige sobre quién son las filas, o “ninguna persona”.",
    whoFirst: (tables: string) =>
      `Primero di sobre quién son las filas de ${tables}. Eso cambia lo que significan las columnas.`,
    column: "Columna",
    is: "Qué es",
    happens: "En la copia",
    before: "Original",
    after: "Copia",
    notThere: "no está en la copia",
    waiting: (count: number) =>
      `${some(count, "columna te espera", "columnas te esperan")}. Una columna no entra en la copia hasta que la confirmes.`,
    confirm: (count: number): string =>
      count === 1 ? "Confirmar la propuesta" : `Confirmar las ${n(count)}`,
    confirmOne: "Confirmar",
    classes: {
      identifies: "Otro identificador",
      describes: "Describe a la persona",
      sensitive: "Sensible",
      freeText: "Texto libre",
      other: "No es sobre una persona",
    },
    identifiers: {
      curp: "CURP",
      rfc: "RFC",
      nss: "Número de seguridad social",
      clabe: "CLABE",
      iban: "IBAN",
      card: "Número de tarjeta",
      email: "Correo electrónico",
      phone: "Teléfono",
      ip: "Dirección de internet",
      coordinates: "Coordenadas",
      name: "Nombre completo",
      firstName: "Nombre",
      surname: "Apellido",
      company: "Nombre de una empresa",
      address: "Domicilio",
      code: "Código de una persona",
    },
    reasons: {
      shape: (it) => `El ${n(it.percent)}% de los valores se ve así.`,
      name: () => "Lo dice el nombre de la columna.",
      key: () => "Distingue las filas.",
      file: () => "Tiene los nombres de tus archivos, y pueden revelar un mes o un lugar.",
      allDifferent: () => "Casi todos los valores son diferentes.",
      inside: () => "Algunos textos tienen dentro un teléfono, un correo u otro identificador.",
      long: () => "Los textos son largos y pueden decir cualquier cosa.",
      when: () => "Dice cuándo pasó algo.",
      onePerPerson: () => "Cada persona tiene un solo valor.",
      nothing: () => "Nada muestra que sea sobre una persona.",
    },
    ways: {
      keep: "Se queda igual",
      remove: "Fuera de la copia",
      token: "Código secreto",
      invented: "Valor inventado",
      period: "Fecha menos exacta",
      range: "Grupo de números",
      start: "Primeras letras",
      common: "Solo valores comunes",
      moveDates: "Fechas movidas",
      changeAmounts: "Cantidades cambiadas",
      exchange: "Intercambiado en grupos pequeños",
    },
    wayNotes: {
      keep: "Todos los que reciben la copia ven el valor original.",
      remove: "Nada de esta columna sale.",
      token: "El mismo valor tiene el mismo código, así que las tablas siguen coincidiendo.",
      invented: "Parece real, pero es inventado. Dos personas pueden recibir el mismo.",
      period: "El primer día del mes, del año o de un tiempo más largo.",
      range: "El número más bajo de su grupo.",
      start: "El resto del texto se quita.",
      common: "Un valor que tienen pocas personas queda vacío.",
      moveDates: "Cada persona tiene otro número de días, así que el tiempo entre dos fechas se conserva.",
      changeAmounts: "Cada persona tiene otro factor, así que sus cantidades siguen coincidiendo.",
      exchange: "Las personas parecidas reciben el valor de otra.",
    },
    period: "Exacta hasta",
    periods: {
      month: "Mes",
      quarter: "Trimestre",
      year: "Año",
      fiveYears: "5 años",
      tenYears: "10 años",
    },
    size: "Tamaño de un grupo",
    least: "Más bajo",
    most: "Más alto",
    noLimit: "Vacío para no poner límite.",
    letters: "Letras que se quedan",
    calculated: "Se calcula con otras columnas:",
    link: (result: string, parts: readonly string[], product: boolean) =>
      `${result} = ${parts.join(product ? " \u00d7 " : " + ")}`,
    linkRows: (right: number, of: number) => `en ${n(right)} de ${rows(of)}`,
    remains: "Lo que queda",
    limits:
      "La app nunca dice que una copia es anónima. Estos números hablan solo de este archivo. No saben qué sabe ya la persona que lo recibe, ni qué otros archivos tiene.",
    alone: (alone: number, people: number, columns: string) =>
      alone === 0
        ? `Nadie es la única persona con su ${columns}.`
        : `${n(alone)} de ${some(people, "persona", "personas")} ${alone === 1 ? "es la única" : "son las únicas"} con su ${columns}. Quien sepa eso puede encontrar sus filas.`,
    few: (few: number, group: number) =>
      few === 0
        ? `Cada grupo tiene al menos ${n(group)} personas.`
        : `${some(few, "persona está", "personas están")} en un grupo de menos de ${n(group)}.`,
    noDescriptions: "Ninguna columna de la copia describe a una persona.",
    nothingYet: "Todavía no se mide nada, porque la copia espera tus respuestas de arriba.",
    secret: (count: number, columns: string) =>
      count === 0
        ? `El grupo de una persona no revela su ${columns}.`
        : `${some(count, "persona está", "personas están")} en un grupo donde todos tienen lo mismo en ${columns}. Basta conocer el grupo para saberlo.`,
    found: ([one, two, three]: readonly [number, number, number], tried: number, columns: string) =>
      `Quien sepa un evento de una persona (${columns}) encuentra a ${n(one)} de ${some(tried, "persona", "personas")}. Con dos eventos, a ${n(two)}. Con tres, a ${n(three)}.`,
    matched: (count: number, people: number) =>
      count === 0
        ? "Quien tenga el original no encuentra a nadie al comparar los dos archivos."
        : `Quien tenga el original encuentra a ${n(count)} de ${some(people, "persona", "personas")} al comparar los dos archivos.`,
    leftOut: (people: number, count: number) =>
      `${some(people, "persona", "personas")} con ${rows(count)} ${people === 1 ? "queda" : "quedan"} fuera de la copia, porque su grupo es muy pequeño.`,
    worse:
      "Se puede encontrar a más personas, o se dejan fuera más personas, que en la copia que aceptaste. Al guardar aceptas los números nuevos.",
    see: "Ver",
    improve: "Mejorar",
    searching: "Buscando la pérdida más pequeña",
    better: (group: number) => `Para tener al menos ${n(group)} personas en cada grupo:`,
    nearly: (people: number) => `O perder menos y dejar fuera a ${some(people, "persona", "personas")}:`,
    use: "Usar esto",
    lost: (percent: number) => `Estas columnas pierden cerca del ${n(percent)}% de su detalle.`,
    heavy: "Es mucho. Una copia sin una de estas columnas puede ser más útil.",
    noBetter: (group: number) =>
      `Ningún cambio de estas columnas da ${n(group)} personas a cada grupo. Quita una de ellas o elige grupos más pequeños.`,
    already: "Cada grupo ya tiene suficientes personas.",
    incomplete:
      "Había demasiadas formas para probarlas todas, así que puede existir una pérdida más pequeña.",
    tooMany:
      "Las personas son demasiado diferentes para esta búsqueda. Primero haz menos exacta una de las columnas.",
    change: priceOf,
    blocks: {
      noPerson: (it) => `Di sobre quién son las filas de ${it.name}.`,
      noColumns: () => "La copia todavía no tiene columnas.",
      leftover: (it) =>
        `${it.column.name} de ${it.column.tableName} todavía tiene identificadores de ${some(it.people, "persona", "personas")}.`,
      open: (it) =>
        `${it.column.name} de ${it.column.tableName} identifica a una persona. Solo puede salir como un código secreto o como un valor inventado. Elige uno de ellos, o quita la columna.`,
      name: (it) => `El nombre ${it.column ?? it.table ?? ""} tiene algo de una persona. Ponle otro nombre.`,
      pattern: (it) =>
        `Todos los valores de ${it.column.name} se movieron igual, así que un valor conocido revela todos.`,
      telling: (it) =>
        `${it.column.name} todavía dice cuándo fue ${it.date.name}, así que mover esa fecha no oculta nada. Quita ${it.column.name} o haz menos exactas las dos.`,
      key: (it) =>
        `${rows(it.rows)} de ${it.table} ya no se podrían distinguir. Usa un código secreto para lo que las identifica.`,
      repeated: (it) =>
        `${it.column.name} debe ser diferente en cada fila, y ${rows(it.rows)} tendrían el mismo valor.`,
      rule: (it) => `${rows(it.rows)} no cumplirían la regla de ${it.column.name}.`,
      noValue: (it) => `${it.column.name} debe tener un valor, y ${rows(it.rows)} no lo tendrían.`,
    },
    showAll: "Mostrar todo",
    useful: "Para qué sirven todavía los datos",
    average: (column: string, before: string, after: string) =>
      before === after
        ? `El promedio de ${column} sigue en ${before}.`
        : `El promedio de ${column} pasa de ${before} a ${after}.`,
    different: (column: string, before: number, after: number) =>
      before === after
        ? `${column} conserva ${some(before, "valor diferente", "valores diferentes")}.`
        : `${column} pasa de ${some(before, "valor diferente", "valores diferentes")} a ${n(after)}.`,
    related: (one: string, other: string, before: string, after: string) =>
      `La relación entre ${one} y ${other} es ${after}, y ${before} en el original (de −1 a 1, y 0 es sin relación).`,
    settings: "Grupos y códigos",
    group: "Grupo más pequeño",
    groupNote: (offered: number) =>
      `Personas. Aquí la aplicación ofrece ${n(offered)}. El número es nuestro, no de una ley.`,
    badGroup: "Un número entero desde 2.",
    leaveOut: "Dejar fuera a las personas con un grupo más pequeño",
    language: "Valores inventados en",
    languages: { en: "Inglés", es: "Español" },
    key: "Secreto de los códigos",
    keys: {
      kept: "El suyo, guardado en esta computadora",
      once: "Uno nuevo cada vez, sin guardarlo",
      same: (name: string) => `El mismo que ${name}`,
      missing: "No está en esta computadora",
      fresh: "Otro nuevo",
    },
    keyNotes: {
      kept: (copies: number): string =>
        copies < 2
          ? "La siguiente copia tendrá los mismos códigos, así que se podrán unir."
          : `${n(copies)} copias tienen los mismos códigos. Quien tenga varias puede unirlas.`,
      once: "Dos copias nunca tienen los mismos códigos, así que nadie puede unirlas.",
      missing:
        "El secreto de esta copia está en otra computadora. Con uno nuevo, los códigos no coincidirán con los de copias anteriores.",
    },
    where: "Dónde se guardará",
    kind: "Guardar como",
    choosePlace: "Elegir otro lugar",
    save: "Guardar la copia",
    saving: "Guardando la copia",
    accepts: "Guardar significa que aceptas lo que queda.",
    why: {
      blocks: (count: number) => `${some(count, "cosa", "cosas")} por resolver antes de guardar la copia`,
      leftovers: (count: number) =>
        `${some(count, "columna todavía contiene", "columnas todavía contienen")} valores originales`,
      place: "Primero elige el servidor",
      questions: "El proyecto tiene preguntas abiertas",
    },
    ends: {
      saved: (place: string | null) => (place === null ? "Guardada." : `Guardada en ${place}`),
      waits: "No se guardó. Los archivos necesitan antes una respuesta, en la pestaña Guardar.",
      blocked: "No se guardó. Las filas que se leyeron ahora no dejan salir la copia:",
      worse:
        "No se guardó. Con las filas que se leyeron ahora se puede encontrar o se dejan fuera a más personas de las que aceptaste. Mira los números y guarda otra vez.",
      original: "No se guardó. En ese lugar está el original, un archivo de origen u otra copia.",
      shared: "No se guardó. Esa base de datos tiene tablas que esta copia no creó. Elige una vacía.",
    },
    last: "Últimas copias",
    report: (name: string) => `La página ${name} dice cómo se hizo la copia y qué queda.`,
  },
  run: {
    title: (tables) => (tables === 1 ? "Guardar esta tabla en" : "Guardar estas tablas en"),
    choosePlace: "Cambiar dónde se guarda",
    looking: "Buscando qué distingue a cada fila",
    number: "un número nuevo",
    numberName: "número",
    save: "Guardar",
    questions: (count) => `Hay ${some(count, "pregunta abierta", "preguntas abiertas")}.`,
    answer: "Responder",
    repeated: (count, table, columns) =>
      `${some(count, "fila", "filas")} de ${table} no ${count === 1 ? "tiene" : "tienen"} valor en ${columns}, o ${count === 1 ? "repite" : "repiten"} el de otra fila.`,
    repeatedRows: (count, table) =>
      `${some(count, "fila", "filas")} de ${table} no se ${count === 1 ? "distingue" : "distinguen"} de otra fila.`,
    useNumber: "Dar un número a cada fila",
    file: (name) => `${name}:`,
    noTable: (name) => `La tabla ya no está en ${name}.`,
    letters: (name, damaged) =>
      damaged
        ? `Algunas letras de ${name} están dañadas, así que puede haber nombres mal escritos.`
        : `${name} usa otras letras que la última vez, así que los nombres con acentos pueden quedar mal.`,
    unclear: (name) =>
      `${name} tiene más de una tabla que puede ser la de este proyecto. Lee el archivo de nuevo para elegir una.`,
    rowsOutside: (name, now, before) =>
      `${name} tiene ${rows(now)} fuera de sus tablas y la última vez tenía ${n(before)}. No se guardan.`,
    moreTables: (name, now, before) =>
      `${name} tiene ${some(now, "tabla", "tablas")} y la última vez tenía ${n(before)}. Las nuevas no se guardan.`,
    moreSheets: (name, sheets, count) =>
      count === 1
        ? `${name} tiene una hoja nueva: ${sheets}. No se guarda.`
        : `${name} tiene hojas nuevas: ${sheets}. No se guardan.`,
    otherOrder: (name, column) =>
      `En ${name}, algunas fechas de ${column} solo tienen sentido con el día y el mes al revés, así que las demás también pueden estar mal.`,
    otherMark: (name, column) =>
      `En ${name}, algunos números de ${column} solo tienen sentido con el otro signo decimal, así que los demás también pueden estar mal.`,
    noColumns: (name, columns) => `Estas columnas ya no están en ${name}: ${columns}.`,
    sameColumn: (name, missing, other, examples) =>
      `La columna ${missing} no está en ${name}. ${other} tiene el mismo tipo de valores (${examples}). ¿Es la misma?`,
    isSame: "Sí, siempre",
    isOther: "No, detener aquí",
    goWithout: (missing) => `No, continuar sin ${missing}`,
    newColumns: (name, columns, beside, examples, count) =>
      count === 1
        ? `La columna ${columns} es nueva en ${name} (${examples}). Un paso convierte ${beside} y otras parecidas en filas. ¿Va con ellas?`
        : `Estas columnas son nuevas en ${name}: ${columns}. Un paso convierte ${beside} y otras parecidas en filas. ¿Van con ellas?`,
    toRows: "Sí, convertirla también en filas",
    allToRows: "Sí, convertirlas también en filas",
    neverRead: "No, nunca leerla",
    neverReadThem: "No, nunca leerlas",
    withoutColumns: (count) => (count === 1 ? "Continuar sin ella" : "Continuar sin ellas"),
    readOtherWay: "Leer la columna al revés desde ahora",
    readThemToo: {
      dates: "Leer también estas fechas desde ahora",
      numbers: "Leer también estos números desde ahora",
    },
    becomes: (example, value) => `Si se leen, ${example} queda como ${value}.`,
    newForm: (name, column, before, example) =>
      `Hasta ahora, ${column} se escribía como ${before}. En ${name} se escribe como ${example}.`,
    zerosGone: (name, columns, example) =>
      `Hasta ahora, los valores de ${columns} tenían ceros al inicio. En ${name} no los tienen, por ejemplo ${example}.`,
    zerosNew: (name, columns, example) =>
      `Hasta ahora, los valores de ${columns} no tenían ceros al inicio. En ${name} sí los tienen, por ejemplo ${example}.`,
    noMark: (name, columns, example) =>
      `Hasta ahora, los números de ${columns} tenían decimales. En ${name} ninguno los tiene, por ejemplo ${example}.`,
    twoOrders: (name, column, now, turned) =>
      `Todas las fechas de ${column} en ${name} se pueden leer de dos formas. Leídas como hasta ahora, son de ${some(now, "mes", "meses")}. Con el día y el mes al revés, son de ${some(turned, "mes", "meses")}.`,
    farYears: (name, column, before, now) =>
      `Hasta ahora, las fechas de ${column} eran ${years(before)}. En ${name} son ${years(now)}.`,
    larger: (name, column, example) =>
      `Los números de ${column} son al menos diez veces más grandes en ${name} que hasta ahora, por ejemplo ${example}.`,
    smaller: (name, column, example) =>
      `Los números de ${column} son al menos diez veces más pequeños en ${name} que hasta ahora, por ejemplo ${example}.`,
    newWords: (name, column, example) =>
      `${column} siempre tenía uno de unos pocos valores. En ${name} ninguno se repite y hay otros, como ${example}.`,
    emptied: (name, columns) =>
      `Hasta ahora, la mayoría de las filas tenía un valor en ${columns}. En ${name}, la mayoría no lo tiene.`,
    lost: {
      negative: (name, columns) =>
        `Hasta ahora, algunos números de ${columns} eran menores que cero. En ${name}, ninguno lo es.`,
      timed: (name, columns) =>
        `Hasta ahora, ${columns} tenía la hora del día. En ${name}, todas las horas son 00:00.`,
      afternoon: (name, columns) =>
        `Hasta ahora, algunas horas de ${columns} eran después de las 13:00. En ${name}, ninguna lo es. Tal vez el archivo dice 1:00 en lugar de 13:00.`,
      accented: (name, columns) =>
        `Hasta ahora, algunos textos de ${columns} tenían letras como é o ñ. En ${name}, ninguno las tiene.`,
    },
    rewritten: (name, columns, example) =>
      `En ${name}, los valores de ${columns} se escriben de otra forma que hasta ahora, por ejemplo ${example}.`,
    broken: (name, columns, example) =>
      `Algunas letras de ${columns} están dañadas en ${name}, por ejemplo ${example}. El programa que hizo el archivo las guardó mal.`,
    fewRows: (name, now, before) => `${name} solo tiene ${rows(now)}. La última vez tenía ${n(before)}.`,
    misfitValues: (name, column, now, of, examples) =>
      `En ${name}, ${n(now)} de ${rows(of)} tienen un valor de ${column} que no coincide, como ${examples}.`,
    misfitStep: (name, step, now, of) =>
      `En ${name}, ${n(now)} de ${rows(of)} no coinciden con este paso: ${step}.`,
    fewSaved: (name, now, of) =>
      now === 0
        ? `No se guardaría ninguna de las ${rows(of)} de ${name}.`
        : `Solo se guardarían ${n(now)} de ${rows(of)} de ${name}.`,
    lastTime: (count, of) => `La última vez fueron ${n(count)} de ${n(of)}.`,
    otherFiles: (count, of) => `En otro archivo de la carpeta fueron ${n(count)} de ${n(of)}.`,
    misfits: (table, count) =>
      `${some(count, "fila", "filas")} de ${table} ${count === 1 ? "tiene un valor que no coincide" : "tienen valores que no coinciden"}.`,
    longNumbers: (table, column, more) => {
      const others = more === 0 ? "" : ` y de ${some(more, "columna más", "columnas más")}`;
      return `Algunos números de ${column}${others} en ${table} ahora tienen más de 15 dígitos. La base de datos solo puede guardarlos exactos como texto. La última vez los guardó como números, así que un programa que lee la base de datos puede notarlo.`;
    },
    otherDatabase: (name) =>
      `Ya hay una base de datos llamada ${name} y este proyecto no la hizo. Al guardar se reemplaza todo lo que tiene.`,
    otherStructure: (name, table, column) => {
      const again =
        "La aplicación puede hacerla de nuevo con estos archivos. Las filas que solo tiene la base de datos se pierden.";
      if (table === null) return `${name} tiene otras tablas que las de este proyecto. ${again}`;
      if (column === null) return `Las columnas de ${table} no son las que tiene ${name}. ${again}`;
      return `Algunos números de ${column} en ${table} ahora tienen más de 15 dígitos, y ${name} no los guardaría exactos. ${again}`;
    },
    makeAgain: "Hacerla de nuevo",
    otherValues: (table, count) =>
      `En ${table}, ${some(count, "fila tiene", "filas tienen")} otros valores en los archivos que en la base de datos.`,
    blankValues: (table, count) =>
      `En ${table}, ${some(count, "fila tiene", "filas tienen")} una celda vacía en los archivos donde la base de datos tiene un valor.`,
    overwrites: (name, table, count) =>
      `Alguien cambió ${name} después de la última vez. Al guardar, ${rows(count)} de ${table} ${count === 1 ? "recibe" : "reciben"} otros valores.`,
    rowsThere: (file, table, count, there) =>
      `${table} ya tiene ${n(there)} de las ${rows(count)} de ${file}. Nada dice si son las mismas u otras con valores iguales.`,
    loadedBefore: (file, table, count, there) =>
      `${file} da otras filas que la última vez. ${table} ya tiene ${n(there)} de las ${n(count)}, y las anteriores se quedan ahí.`,
    addOthers: (count) => {
      if (count === 0) return "No agregar ninguna";
      return count === 1 ? "Agregar la otra" : `Agregar las otras ${n(count)}`;
    },
    addAll: (count) => (count === 1 ? "Agregarla" : `Agregar las ${n(count)}`),
    needsKey: (name, table) =>
      `Un paso de ${table} une filas de varios archivos. Para agregar a ${name}, la aplicación debe saber qué columnas identifican cada fila.`,
    chooseKey: "Elegir las columnas",
    overwrite: "Guardar los valores de los archivos",
    useFiles: "Usar los valores de los archivos",
    keepDatabase: "Conservar los valores de la base de datos",
    emptyDatabase: "Dejarlos vacíos",
    changedDatabase: (name, stays) =>
      stays
        ? `Alguien cambió ${name} después de la última vez. Al guardar se hacen de nuevo las tablas de este proyecto, sin esos cambios. Todo lo demás en la base de datos se queda.`
        : `Alguien cambió ${name} después de la última vez. Al guardar se reemplazan esos cambios.`,
    otherFile: (name) =>
      `Ya hay un archivo llamado ${name} y este proyecto no lo hizo. Al guardar se reemplaza.`,
    strangeFile: (folder, name) =>
      `La carpeta ${folder} tiene ${name}, que este proyecto no hizo. La aplicación no lo quita. Elige otra carpeta o muévelo a otro lugar.`,
    notInExcel: (table, why, column) => {
      const reasons = {
        name: `Excel no acepta el nombre ${table} para una hoja. Puede tener 31 caracteres y ninguno de estos: [ ] : * ? / \\`,
        sameName: `Para Excel, el nombre ${table} es igual al de otra tabla. Cambia el nombre de una de ellas.`,
        rows: `${table} tiene más filas de las que caben en una hoja de Excel.`,
        columns: `${table} tiene más columnas de las que caben en una hoja de Excel.`,
        cell: `${column} en ${table} tiene un texto demasiado largo para una celda de Excel.`,
      };
      return reasons[why];
    },
    otherKind: "Guardar de otra forma",
    others: (name, others) => {
      const named = (isLost: boolean) => {
        const found = others.filter((other) => other.isLost === isLost);
        return lists.format(found.map(({ kind, name }) => `${things[kind]} ${name}`));
      };
      const [stops, lost] = [named(false), named(true)];
      const parts = [
        `Las tablas nuevas no son compatibles con todo lo que otras personas hicieron en ${name}.`,
        stops === "" ? "" : `Esto se queda, pero no funciona como antes: ${stops}.`,
        lost === "" ? "" : `Esto se elimina: ${lost}.`,
      ];
      return parts.filter((part) => part !== "").join(" ");
    },
    saveAnyway: "Guardar de todos modos",
    otherServer: (name) =>
      `${name} ya tiene tablas de este proyecto, y esta computadora no fue la última en guardarlas. Al guardar quedan iguales a estos archivos.`,
    inTheWay: (name, others) => {
      const found = lists.format(others.map(({ kind, name }) => `${things[kind]} ${name}`));
      return `Las columnas cambiaron, así que hay que hacer de nuevo las tablas en ${name}. Otras personas hicieron algo que depende de ellas: ${found}. La aplicación no lo elimina. Elimínalo ahí primero, o elige otro esquema.`;
    },
    rowsInUse: (table, count) =>
      `La tabla ${table}, que este proyecto no hizo, necesita ${count === null ? "filas" : rows(count)} que ya no están en los archivos. No se quitó nada. Cámbiala ahí primero, o conserva las filas que no están en los archivos.`,
    otherWay: "Cambiar cómo se guarda",
    zeroByte: (table, column) =>
      `${column} en ${table} tiene un carácter oculto que Postgres no puede guardar. Limpia los caracteres ocultos de esta columna.`,
    seeTable: "Ver la tabla",
    nameTaken: (name, thing) =>
      `Este proyecto necesita el nombre ${thing} en ${name}, y otras personas ya lo usan ahí para otra cosa.`,
    seeFile: "Ver el archivo",
    seeFolder: "Ver la carpeta",
    seeServer: "Ver el servidor",
    rows: (name, kinds) => `${name} tiene filas de un tipo que no tenía la última vez: ${kinds}.`,
    rowKinds: {
      hiddenRows: "filas ocultas",
      doubtfulTotals: "filas que parecen totales",
      singleCells: "filas con un solo valor",
      letters: "filas con letras dañadas",
      header: "nombres de columnas que no están claros",
    },
    treatAsBefore: "Guardar de todos modos",
    filesGone: (folder, names, count) =>
      count === 1
        ? `El contenido de ${names} ya no está en ${folder}, así que sus filas saldrían del resultado.`
        : `El contenido de estos archivos ya no está en ${folder}, así que sus filas saldrían del resultado: ${names}.`,
    withoutGone: "Guardar sin esas filas",
    unclearInFolder: (name) => `${name} tiene más de una tabla con las columnas de los demás archivos.`,
    newFile: {
      noTable: (name) => `${name} es nuevo en la carpeta y no tiene las columnas de los demás archivos.`,
      letters: (name) =>
        `${name} es nuevo en la carpeta y usa otras letras que los demás archivos, así que los nombres con acentos pueden quedar mal.`,
      rowsOutside: (name, now) =>
        `${name} es nuevo en la carpeta y tiene ${rows(now)} fuera de sus tablas. No se guardan.`,
      moreTables: (name, now) =>
        `${name} es nuevo en la carpeta y tiene ${some(now, "tabla", "tablas")}, más que los demás archivos. Las otras no se guardan.`,
      moreSheets: (name, sheets, count) =>
        count === 1
          ? `${name} es nuevo en la carpeta y tiene una hoja que los demás archivos no tienen: ${sheets}. No se guarda.`
          : `${name} es nuevo en la carpeta y tiene hojas que los demás archivos no tienen: ${sheets}. No se guardan.`,
      noColumns: (name, columns) => `${name} es nuevo en la carpeta y no tiene estas columnas: ${columns}.`,
      rows: (name, kinds) =>
        `${name} es nuevo en la carpeta y tiene filas de un tipo que los demás archivos no tienen: ${kinds}.`,
    },
    withoutFile: "Continuar sin este archivo",
    seeRows: "Ver las filas",
    saveFewer: "Guardar con menos filas",
    keepAsText: "Guardarlos como texto",
    readAsBefore: "Leerlo como antes",
    withoutRows: "Guardar sin esas filas",
    withoutTables: "Guardar sin las nuevas",
    withoutSheets: (count) => (count === 1 ? "Guardar sin la hoja nueva" : "Guardar sin las hojas nuevas"),
    replace: "Reemplazarla",
    replaceTables: "Hacer las tablas de nuevo",
    column: "Columna",
    databaseValue: "En la base de datos",
    filesValue: "En los archivos",
    empty: "vacía",
    otherPlace: "Elegir otro lugar",
    last: "Últimos intentos",
    nothingNew: "Lo guardado ya está al día con estos archivos y pasos.",
    otherForm: (names) =>
      `Las columnas de ${names} llegaron en otro orden o escritas de otra forma. Cada una quedó en su lugar.`,
    outcomes: {
      started: "En proceso",
      saved: "Guardado",
      nothingNew: "Nada nuevo que guardar",
      needsDecision: "Sin guardar, faltaba una decisión",
      failed: "Sin guardar",
      cancelled: "Detenido",
    },
    causes: {
      questions: "Había preguntas abiertas.",
      file: "No se pudo leer un archivo.",
      shape: "Un archivo era diferente de la última vez.",
      misfits: "Algunos valores no coincidían.",
      rule: "Algunas filas no cumplían una regla.",
      key: "Algunas filas no se podían distinguir.",
      tables: "Algunas filas no coincidían con otra tabla.",
      destination: "En ese lugar ya había algo diferente.",
      workbook: "Una de las tablas no cabe en Excel.",
      write: "No se pudo escribir el resultado.",
      server: "El servidor no dejó terminar.",
      unsure: "La conexión se perdió al final, así que no se sabe si las tablas se guardaron.",
      step: "Un paso no pudo terminar.",
      protection: "La copia mostraría demasiado sobre las personas.",
      program: "La aplicación se cerró antes del final, o algo falló en ella.",
    },
    counts: {
      saved: (count) => some(count, "guardada", "guardadas"),
      joined: (count) => some(count, "unida", "unidas"),
      setAside: (count) => some(count, "apartada", "apartadas"),
      removed: (count) => some(count, "quitada", "quitadas"),
      added: (count) => some(count, "agregada para otras tablas", "agregadas para otras tablas"),
    },
    changes: {
      inserted: (count) => some(count, "nueva", "nuevas"),
      updated: (count) => some(count, "actualizada", "actualizadas"),
      there: (count) => `${n(count)} ya ${count === 1 ? "estaba" : "estaban"}`,
    },
    newNumbers: "Todas sus filas tienen un número nuevo.",
    guarded: (count) =>
      `${some(count, "texto empieza", "textos empiezan")} ahora con ' para que una hoja de cálculo no ${count === 1 ? "lo" : "los"} ejecute como fórmula.`,
    asText: (names) =>
      `Se guardó como texto, porque Excel cambiaría algunos de sus números o días: ${names}.`,
    dictionary: (name) => `La página ${name} dice qué es cada tabla y columna.`,
    noDictionary:
      "Las tablas se guardaron, pero no la página que las explica. Quizá otro archivo tiene su nombre, o la carpeta no lo permite. Guarda otra vez para intentarlo de nuevo.",
    inDatabase: (parts, total) => `En la base de datos: ${parts}, ${rows(total)} en total`,
    keeps: (count) =>
      `${rows(count)} de los archivos ${count === 1 ? "tenía" : "tenían"} otros valores, y la base de datos conservó los suyos`,
    of: (count) => `de ${rows(count)}`,
    several: (table, count) =>
      `En ${table}, ${rows(count)} llenarían las mismas celdas de las columnas nuevas, y cada celda tiene un valor.`,
    conflicts: (table, count, key, part) =>
      `En ${table}, ${some(count, "fila dice", "filas dicen")} algo distinto que otras filas con el mismo valor en ${key}. ${part} tiene una fila por cada ${key}.`,
    filled: (table, count, key, part) =>
      `En ${table}, ${some(count, "fila no tiene", "filas no tienen")} nada donde otras filas con el mismo valor en ${key} tienen un valor. ${part} conserva ese valor.`,
    keepCommon: "Conservar los valores más comunes",
    keepLast: "Conservar los últimos valores",
    noPartner: (table, count, columns, other, examples) =>
      `En ${table}, ${some(count, "fila tiene", "filas tienen")} en ${columns} un valor que no está en ${other}, como ${examples}.`,
    fewPartners: (name, now, of, columns, other, examples) =>
      `En ${name}, ${n(now)} de ${rows(of)} tienen en ${columns} un valor que no está en ${other}, como ${examples}.`,
    makeEmpty: (columns) => `Guardarlas sin ${columns}`,
    addThere: (table) => `Agregar estos valores a ${table}`,
    setThemAside: "Apartar estas filas",
    isRight: "Es correcto",
    tooLarge: (table) =>
      `El resultado de un paso de ${table} sería demasiado grande. Tiene demasiadas filas, o una suma tiene demasiadas cifras.`,
    became: (count) => `${rows(count)} después de los pasos`,
    without: {
      schedule: {
        label: "Cuándo empieza una ejecución",
        kinds: {
          off: "Solo cuando alguien la inicia",
          every: "Cada día",
          week: "Cada semana",
          month: "Cada mes",
          newFile: "Cuando un archivo es nuevo o cambió",
        },
        days: {
          monday: "lunes",
          tuesday: "martes",
          wednesday: "miércoles",
          thursday: "jueves",
          friday: "viernes",
          saturday: "sábado",
          sunday: "domingo",
        },
        on: "el",
        onDay: "el día",
        at: "a las",
        day: "Día de la semana",
        dayOfMonth: "Día del mes",
        hour: "Hora",
        minute: "Minuto",
        does: "la carpeta lee los archivos otra vez y guarda",
        next: (moment) => `Siguiente inicio: ${moment}`,
        watching: "La computadora busca archivos mientras tu usuario tiene una sesión en ella.",
        lost: "El sistema ya no tiene este horario.",
        again: "Instalarlo otra vez",
        unavailable:
          "Esta computadora no tiene un programa que inicie una ejecución a una hora fija. La página de la carpeta dice otras formas de iniciar una ejecución.",
        unknown: "El sistema tiene un horario para esta carpeta que el proyecto no conoce.",
        remove: "Quitarlo",
      },
      folder: {
        title: "Ejecutar sin la aplicación",
        about:
          "Una carpeta con un programa pequeño que hace el mismo trabajo desde una terminal, en un momento que se repite, o desde otro programa. Puede ir a otra computadora.",
        create: "Crear la carpeta",
        states: {
          gone: "La carpeta ya no está en este lugar.",
          problem: "La carpeta no se puede usar como está.",
          current: "La carpeta tiene el proyecto como está ahora.",
          behind: "El proyecto cambió después de que se escribió la carpeta.",
          answered:
            "Alguien respondió una pregunta en la carpeta. Las respuestas entran al proyecto cuando actualizas la carpeta.",
          both: "El proyecto cambió aquí, y alguien respondió una pregunta en la carpeta. Solo uno de los dos puede quedarse.",
        },
        update: "Actualizar la carpeta",
        writeAgain: "Escribirla otra vez",
        other: "Elegir otro lugar",
        keepFolder: "Conservar las respuestas de la carpeta",
        keepApp: "Conservar los cambios de la aplicación",
        taken: "Respuestas de la carpeta",
        page: (page) => `La página ${page} de la carpeta dice cómo usarla.`,
        question: "La carpeta espera una respuesta",
        noAnswers:
          "Esta pregunta necesita un cambio del proyecto. Decídela con el archivo nuevo en la pantalla Archivos, y actualiza la carpeta.",
        secrets: {
          title: "Contraseñas y secretos",
          destination: "Contraseña de la base de datos",
          source: (name) => `Contraseña de ${name}`,
          copy: (name) => `Contraseña de la copia ${name}`,
          key: (name) => `Secreto de la copia ${name}`,
          file: (file) => `archivo ${file}`,
          variable: (name) => `variable ${name}`,
          states: {
            ready: "Listo",
            missing: "Falta",
            readable: "Otros usuarios de esta computadora pueden leer el archivo",
            wrong: "El archivo no tiene una contraseña ni un secreto",
            other: "No es el secreto que tiene la aplicación, así que la misma persona tendría otros códigos",
          },
          write: "Escribirlos en la carpeta",
          warning: "Cualquiera que tenga la carpeta puede leerlos.",
        },
        runs: "Últimos intentos sin la aplicación",
        runOf: (copy) => `Copia protegida ${copy}`,
      },
      api: {
        title: "API local",
        about: (what) =>
          `Otros programas de esta computadora pueden leer ${what} mientras la carpeta la sirve. Cada petición necesita un token.`,
        original: "la base de datos",
        copy: (name) => `la copia protegida ${name}`,
        address: "Dirección",
        start: "Iníciala en la carpeta",
        example: "Ejemplo",
        tokens: (count) =>
          count === 0
            ? "La carpeta no tiene ningún token, así que la API no inicia."
            : `La carpeta tiene ${some(count, "token", "tokens")}.`,
        newRead: "Token nuevo para leer",
        newRun: "Token nuevo para leer e iniciar ejecuciones",
        removeAll: "Quitar todos los tokens",
        once: "Este token solo se ve ahora. Cópialo antes de salir de esta pantalla.",
        copyToken: "Copiar",
        copied: "Copiado",
        notCopied: "La ventana no dejó que la aplicación lo copiara. Selecciona el token y cópialo.",
        hide: "Ocultarlo",
      },
    },
  },
  kinds,
  formats,

  evidence,
  asks,
  notices,
  problems: {
    request: "Esta versión de la aplicación no conoce esa acción.",
    nothing_open: "El proyecto ya no está abierto. Ábrelo de nuevo.",
    stale: "Algo cambió en el mismo momento. Revísalo e inténtalo de nuevo.",
    not_there: "Eso ya no está en el proyecto.",
    damaged: "El archivo de este proyecto está dañado. Tus otros archivos no cambiaron.",
    newer: "Una versión más nueva de la aplicación hizo este proyecto. Actualiza la aplicación para abrirlo.",
    changed_outside: "Otro programa cambió la receta de este proyecto. Abre el proyecto de nuevo.",
    in_use: "Este proyecto está abierto en otra ventana.",
    disk_full: "El disco está lleno. Libera espacio e inténtalo de nuevo.",
    folder: "No se pudo usar la carpeta. Revisa que puedas escribir en ella.",
    schedule:
      "El horario de este proyecto no se pudo quitar del sistema, así que el proyecto no se borró. Abre el proyecto y quita su horario en la pantalla Ejecutar.",
    does_not_fit: "Este cambio no es compatible con los otros pasos, así que nada cambió.",
    name_taken: "Ya hay otra columna con este nombre.",
    needs_header: "Primero indica qué fila tiene los nombres de las columnas.",
    unclear_table: "Más de una tabla del archivo puede ser esta. Lee el archivo de nuevo para elegir una.",
    several: "Varias filas llenan la misma celda de una columna nueva.",
    not_unique: "Otra tabla tiene varias filas donde un paso necesita solo una.",
    needs_values:
      "Algunos valores de este proyecto no están en esta computadora. Alguien tiene que escribirlos de nuevo.",
    bad_value: "Un valor no tiene la forma correcta.",
    too_many: "Es demasiado a la vez. Selecciona menos celdas.",
    result_too_large:
      "El resultado sería demasiado grande. Tiene demasiadas filas, o una suma tiene demasiadas cifras.",
    made_by_step:
      "Un paso anterior hizo este valor o su fila. Elige en la lista el paso anterior a ese y corrige el valor ahí.",
    too_large: "El proyecto sería demasiado grande para abrirlo de nuevo, así que nada cambió.",
    storage: "No se pudieron leer o guardar los datos de trabajo. Tus archivos no cambiaron.",
    resources: "Faltó memoria o espacio en el disco. Tus archivos no cambiaron.",
    stopped: "Detenido.",
    internal: "Algo falló en la aplicación. Tus archivos no cambiaron.",
  },
  helperProblems: {
    off: "No hay una forma elegida de llegar a un modelo de lenguaje. Elige una en los ajustes.",
    address:
      "Esta dirección no se puede usar. Empieza con https://, o con http:// cuando está en esta computadora, y no tiene usuario, contraseña ni signo de interrogación.",
    notLocal: "Esta dirección no está en esta computadora. Usa localhost o 127.0.0.1.",
    model: "Escribe el nombre del modelo.",
    noKey: "La clave tiene un signo que no se puede enviar. Cópiala otra vez.",
    unreachable: "Nadie responde en esta dirección. Revisa la dirección en los ajustes y tu red.",
    slow: "La respuesta no llegó a tiempo. Intenta de nuevo.",
    key: "El servicio rechaza la clave. Revisa la clave en los ajustes.",
    notFound: "El servicio no conoce este modelo o esta dirección. Revisa ambos en los ajustes.",
    limit: "La cuenta del servicio llegó a un límite o no tiene crédito. Intenta más tarde.",
    busy: "El servicio tiene un problema propio. Intenta más tarde.",
    refused: "El servicio rechazó la petición.",
    answer: "La respuesta del servicio no se puede leer.",
    declined: "El modelo no quiso responder.",
    cutShort: "La respuesta no llegó completa. Pide menos en una sola petición.",
    command:
      "Este programa no se puede usar. Escribe su nombre, o su lugar completo desde la primera carpeta, y como máximo 24 palabras después.",
    noProgram: "Esta computadora no tiene ese programa. Revisa su nombre o su lugar en los ajustes.",
    script:
      "Esto es un script del sistema, y la aplicación solo inicia programas. Escribe en los ajustes el lugar del programa mismo.",
    signedOut:
      "El programa no tiene una cuenta con sesión iniciada. Inicia sesión con el programa en una terminal e intenta de nuevo.",
    failed: "El programa terminó sin respuesta. Pruébalo en una terminal para ver qué dice.",
    tools:
      "El programa empezó a usar una herramienta, así que la aplicación lo detuvo. No se usó nada de su respuesta.",
  },
  connectionProblems: {
    name: "El servidor, la base de datos, el esquema o el usuario tiene un signo que no se puede usar.",
    environment:
      "Esta computadora tiene ajustes para Postgres (PGOPTIONS, PGHOSTADDR o PGSSL...) que cambiarían la conexión. Quítalos y abre la aplicación de nuevo.",
    noComputer: "Ninguna computadora tiene este nombre. Revisa el servidor.",
    noServer:
      "La computadora responde, pero no en este puerto. Revisa el puerto y que Postgres esté funcionando.",
    noAnswer: "El servidor no respondió. Revisa su nombre y tu red.",
    notPostgres: "Lo que responde ahí no es Postgres. Revisa el puerto.",
    noTls:
      "El servidor no ofrece una conexión cifrada. Si está en esta computadora, elige “Ninguna” como protección.",
    authority:
      "Esta computadora no conoce la autoridad que firmó el certificado del servidor. Pide el archivo de esa autoridad a quien administra el servidor.",
    otherComputer:
      "El certificado del servidor es para otro nombre. Escribe el servidor como dice el certificado.",
    certificate: "El certificado del servidor no es válido. Quizá ya venció.",
    authorityFile: "El archivo de la autoridad no se puede leer, o no tiene un certificado.",
    login: "El servidor no acepta este usuario y contraseña.",
    notAllowed: "El servidor no deja que este usuario se conecte desde esta computadora.",
    noDatabase: "El servidor no tiene una base de datos con este nombre.",
    busy: "El servidor tiene demasiadas conexiones. Inténtalo más tarde.",
    tooOld: "Esta versión de Postgres es demasiado antigua. Debe ser la 14 o una más nueva.",
    encoding: "La base de datos no usa UTF-8, así que perdería letras. Elige otra base de datos.",
    readOnly: "Este servidor solo deja leer. Elige el servidor principal.",
    noSchema: "La base de datos no tiene un esquema con este nombre.",
    noSchemaRight: "Este usuario no puede usar este esquema.",
    noCreateRight:
      "Este usuario no puede hacer tablas ahí. Pide el permiso CREATE a quien administra el servidor.",
    noTemporaryRight:
      "Este usuario no puede hacer tablas temporales. Pide el permiso TEMPORARY a quien administra el servidor.",
  },
  serverProblems: {
    lost: "Se perdió la conexión con el servidor. Nada cambió. Inténtalo de nuevo.",
    unsure:
      "La conexión se perdió al final, así que no se sabe si las tablas se guardaron. La aplicación lo revisa la próxima vez.",
    in_use: "Alguien más está cambiando estas tablas. Nada cambió. Inténtalo más tarde.",
    changed: "Alguien cambió la base de datos durante el trabajo. No se reemplazó nada. Inténtalo de nuevo.",
    denied: "Este usuario no tiene permiso para cambiar estas tablas. Nada cambió.",
    full: "El servidor ya no tiene espacio o memoria. Nada cambió.",
    too_large: "Una fila es demasiado grande para Postgres. Quita columnas o divide la tabla.",
    other: "El servidor no aceptó las tablas. Nada cambió.",
  },
  destinationProblems: {
    no_folder: "La carpeta donde se guarda no está. Elige otro lugar.",
    not_a_database: "En ese lugar hay un archivo que no es una base de datos. Elige otro nombre.",
    occupied: "En ese lugar hay otra cosa con este nombre. Elige otro nombre.",
    in_use: "Otro programa usa lo que hay ahí. Ciérralo e inténtalo de nuevo.",
    changed:
      "Otro programa cambió lo que hay ahí durante el trabajo. No se reemplazó nada. Inténtalo de nuevo.",
    denied: "El sistema no permite escribir ahí. Elige otro lugar.",
    is_source: "En ese lugar están los archivos que lee el proyecto. Elige otro nombre.",
    write: "No se pudo escribir el resultado. Lo que había no cambió.",
  },
  fileProblems: {
    unreadable: "Este archivo no se puede leer como una tabla.",
    gone: "El archivo ya no está en su lugar.",
    locked: "Otro programa usa el archivo. Ciérralo ahí e inténtalo de nuevo.",
    changed: "El archivo cambió mientras se leía. Inténtalo de nuevo.",
    no_table: "No hay una tabla en este archivo.",
    broken: "El archivo está dañado. Intenta exportarlo de nuevo.",
    too_large: "El archivo es más grande de lo que la aplicación puede leer.",
    too_many: "La carpeta tiene más archivos de los que la aplicación puede leer como una tabla.",
    password: "El archivo tiene contraseña. Guárdalo sin ella e inténtalo de nuevo.",
    unsupported: "La aplicación no puede leer este tipo de archivo. Guárdalo como CSV o XLSX.",
  },
};
