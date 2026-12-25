//! The list of commands. Types for the interface come from the same list.

use crate::table::{OpenTable, TablePage, TablePageInput, TableShape};
use crate::{App, Problem};
use serde_json::Value;

macro_rules! commands {
    ($($(#[doc = $doc:literal])+ $name:ident($input:ty) -> $output:ty;)+) => {
        impl App {
            /// Runs the command with this name.
            ///
            /// # Errors
            ///
            /// When the name or the input is not known, or when the command fails.
            pub fn call(&self, name: &str, input: Value) -> Result<Value, Problem> {
                match name {
                    $(stringify!($name) => {
                        let input: $input = serde_json::from_value(input).map_err(|_| Problem::Request)?;
                        let output: $output = self.$name(input)?;
                        serde_json::to_value(output).map_err(|_| Problem::Internal)
                    })+
                    _ => Err(Problem::Request),
                }
            }
        }

        #[cfg(test)]
        fn describe(types: &mut tests::Types) {
            types.add::<Problem>();
            $(types.command::<$input, $output>(stringify!($name), &[$($doc),+]);)+
        }
    };
}

commands! {
    /// Opens a table of the working data.
    open_table(OpenTable) -> TableShape;
    /// Reads some cells of the open table.
    table_page(TablePageInput) -> TablePage;
}

#[cfg(test)]
mod tests {
    use super::describe;
    use crate::{App, Problem};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::Path;
    use ts_rs::{Config, TS, TypeVisitor};

    /// Collects the TypeScript declarations of all types that the commands use.
    pub(super) struct Types {
        config: Config,
        declared: BTreeMap<String, String>,
        commands: String,
    }

    impl Types {
        pub(super) fn add<T: TS + 'static + ?Sized>(&mut self) {
            if T::output_path().is_some() {
                let name = T::ident(&self.config);
                if self.declared.contains_key(&name) {
                    return;
                }
                let docs = T::docs().unwrap_or_default();
                let declaration = T::decl(&self.config);
                self.declared
                    .insert(name, format!("{docs}export {declaration}\n"));
            }
            T::visit_dependencies(self);
            T::visit_generics(self);
        }

        pub(super) fn command<I: TS + 'static, O: TS + 'static>(
            &mut self,
            name: &str,
            docs: &[&str],
        ) {
            self.add::<I>();
            self.add::<O>();
            let (input, output) = (I::name(&self.config), O::name(&self.config));
            let docs = docs.join("\n   *");
            self.commands.push_str(&format!(
                "  /**{docs} */\n  {name}: {{ input: {input}; output: {output} }};\n"
            ));
        }
    }

    impl TypeVisitor for Types {
        fn visit<T: TS + 'static + ?Sized>(&mut self) {
            self.add::<T>();
        }
    }

    /// Set `UPDATE_TYPES=1` to write the file, or run `pnpm run types`.
    #[test]
    fn the_types_of_the_interface_are_current() {
        let mut types = Types {
            config: Config::new().with_large_int("number"),
            declared: BTreeMap::new(),
            commands: String::new(),
        };
        describe(&mut types);
        let declared: Vec<String> = types.declared.into_values().collect();
        let content = format!(
            "// Written by a test of the crate `ds-app`. Do not edit it: run `pnpm run types`.\n\n{}\n/** Every command, with its input and its output. */\nexport interface Commands {{\n{}}}\n",
            declared.join("\n"),
            types.commands
        );
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src/lib/api/generated/commands.ts");
        if std::env::var_os("UPDATE_TYPES").is_some() {
            std::fs::write(&file, &content).unwrap();
        }
        let current = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(current == content, "run `pnpm run types`");
    }

    #[test]
    fn an_unknown_request_has_an_answer() {
        let app = App::default();
        assert_eq!(app.call("nothing", json!({})), Err(Problem::Request));
        assert_eq!(
            app.call("table_page", json!({ "table": 1 })),
            Err(Problem::Request)
        );
        let page = json!({ "table": "t", "row": 0, "rows": 1, "column": 0, "columns": 1 });
        assert_eq!(app.call("table_page", page), Err(Problem::NothingOpen));
    }
}
