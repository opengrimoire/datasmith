/**
 * The settings of a build in release mode whose programs go to other people.
 *
 * The place of a panic and the texts of other packages have the path of their source file. The folders of the build
 * computer, with the name of its user, are replaced.
 */
import { homedir } from "node:os";
import { resolve } from "node:path";

/** The words for cargo that every build of the packaged programs uses, so that nothing compiles two times. */
export const RELEASE_BUILD: readonly string[] = [
  "build",
  "--release",
  "--locked",
  "--workspace",
  "--features",
  "datasmith-desktop/custom-protocol",
];

/** The programs that ship, as cargo names them. */
export const PROGRAMS: readonly string[] = ["datasmith-app", "datasmith"];

/** The words for cargo that build the programs that ship. Every script uses them, so the programs are the same. */
export const BUILD_PROGRAMS: readonly string[] = RELEASE_BUILD.concat(
  PROGRAMS.flatMap((program) => ["--bin", program]),
);

/** What a build in release mode needs to know. */
export interface Release {
  /** The variables for cargo and the compilers. */
  readonly env: NodeJS.ProcessEnv;
  /** The folder where cargo builds. */
  readonly target: string;
  /** The home folder of the person who builds, which must not be in a program. */
  readonly home: string;
}

/**
 * Makes the variables that take the folders of this computer out of the programs.
 *
 * @param root - The folder of the repository.
 * @returns The variables, the build folder and the home folder.
 */
export function release(root: string): Release {
  const home = homedir();
  const target = resolve(root, process.env["CARGO_TARGET_DIR"] ?? "target");
  // The last rule that fits a path wins.
  const remaps = [`${home}=~`, `${target}=target`, `${root}=.`].map((rule) => `--remap-path-prefix=${rule}`);
  const before = process.env["CARGO_ENCODED_RUSTFLAGS"];
  const env: NodeJS.ProcessEnv = {
    ...process.env,
    CARGO_ENCODED_RUSTFLAGS: [...(before === undefined ? [] : [before]), ...remaps].join("\u{1f}"),
  };
  if (process.platform !== "win32") {
    const map = `-ffile-prefix-map=${home}=~`;
    env["CFLAGS"] = [process.env["CFLAGS"], map].filter(Boolean).join(" ");
    env["CXXFLAGS"] = [process.env["CXXFLAGS"], map].filter(Boolean).join(" ");
  }
  return { env, target, home };
}
