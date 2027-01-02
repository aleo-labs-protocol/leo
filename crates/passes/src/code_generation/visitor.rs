// Copyright (C) 2019-2026 Provable Inc.
// This file is part of the Leo library.

// The Leo library is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.

// The Leo library is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
// GNU General Public License for more details.

// You should have received a copy of the GNU General Public License
// along with the Leo library. If not, see <https://www.gnu.org/licenses/>.

use crate::{
    AleoConstructor,
    AleoExpr,
    AleoFunctional,
    AleoProgram,
    AleoReg,
    AleoStmt,
    CompilerState,
    GeneratedPrograms,
    errors::compiler as compiler_error_fns,
};
use leo_ast::{Ast, Function, Location, NetworkName, Program, ProgramId, Stub, Variant};
use leo_span::{Span, Symbol};

use snarkvm::prelude::{MainnetV0, Network, TestnetV0, Transaction};

use indexmap::{IndexMap, IndexSet};
use itertools::Itertools;
use std::str::FromStr;

pub struct CodeGeneratingVisitor<'a> {
    pub state: &'a CompilerState,
    /// A counter to track the next available register.
    pub next_register: u64,
    /// Reference to the current function.
    pub current_function: Option<&'a Function>,
    /// Mapping of local variables to registers.
    /// Because these are local, we can identify them using only a `Symbol` (i.e. a path is not necessary here).
    pub variable_mapping: IndexMap<Symbol, AleoExpr>,
    /// Mapping of composites to a Boolean indicate whether the composite is a record or not.
    /// A composite here is identified by its `Location`.
    pub composite_mapping: IndexMap<Location, bool>,
    /// Interface specializations referenced by the bytecode currently being generated.
    pub interface_type_uses: IndexSet<Location>,
    /// Mapping of global identifiers to their associated names.
    pub global_mapping: IndexMap<Location, String>,
    /// The variant of the function we are currently traversing.
    pub variant: Option<Variant>,
    /// A reference to program. This is needed to look up external programs.
    pub program: &'a Program,
    /// The program ID of the current program.
    pub program_id: Option<ProgramId>,
    /// A reference to the finalize caller.
    /// Because `async transition`s  can only appear in the top level program scope at this stage,
    /// it's safe to keep this a `Symbol` (i.e. a path is not necessary).
    pub finalize_caller: Option<Symbol>,
    /// A counter to track the next available label.
    pub next_label: u64,
    /// The depth of the current conditional block.
    pub conditional_depth: u64,
    /// Internal record input registers of the current function.
    /// This is necessary as if we output them, we need to clone them.
    pub internal_record_inputs: IndexSet<AleoExpr>,
    /// Source spans of generated entry-point functions, keyed by `(program_name, function_name)`.
    pub entry_function_spans: IndexMap<(Symbol, String), Span>,
}

/// This function checks whether the constructor is well-formed.
/// If an upgrade configuration is provided, it checks that the constructor matches the configuration.
pub(crate) fn check_snarkvm_constructor<N: Network>(actual: &AleoConstructor) -> snarkvm::prelude::Result<()> {
    use snarkvm::synthesizer::program::Constructor as SVMConstructor;
    // Parse the constructor as a snarkVM constructor.
    SVMConstructor::<N>::from_str(actual.to_string().trim())?;

    Ok(())
}

impl CodeGeneratingVisitor<'_> {
    pub(crate) fn visit_package(&mut self) -> GeneratedPrograms {
        self.entry_function_spans.clear();
        let mut imports = Vec::new();

        match &self.state.ast {
            Ast::Program(program) => {
                for stub in program.stubs.values() {
                    match stub {
                        leo_ast::Stub::FromLeo { program, .. } => {
                            let program_name = program
                                .program_scopes
                                .first()
                                .expect("programs must have a single program scope at this time.")
                                .0;

                            let transitive_imports = self
                                .state
                                .symbol_table
                                .get_transitive_imports(program_name)
                                .into_iter()
                                .map(|sym| sym.to_string())
                                .sorted()
                                .collect::<Vec<_>>();

                            let mut generated = self.visit_program(program);
                            generated.imports.extend(transitive_imports);

                            imports.push((program_name.to_string(), generated));
                        }
                        leo_ast::Stub::FromAleo { program, .. } => {
                            for (name, _) in &program.mappings {
                                self.global_mapping
                                    .insert(Location::new(program.stub_id.as_symbol(), vec![*name]), name.to_string());
                            }
                            for (name, leo_ast::Composite { is_record, .. }) in &program.composites {
                                self.composite_mapping
                                    .insert(Location::new(program.stub_id.as_symbol(), vec![*name]), *is_record);
                            }
                        }
                        leo_ast::Stub::FromLibrary { .. } => {
                            // no-op
                        }
                    }
                }
            }
            Ast::Library(_) => {
                // no-op for libraries
            }
        }

        // Generate primary program
        let primary = match &self.state.ast {
            Ast::Program(program) => Some(self.visit_program(program)),
            Ast::Library(_) => None,
        };

        let generated = GeneratedPrograms { primary, imports };
        self.check_transition_call_limits(&generated);
        generated
    }

    /// Checks that every generated entry-point function stays strictly below snarkVM's
    /// `Transaction::MAX_TRANSITIONS` limit (one slot is reserved for the fee transition).
    fn check_transition_call_limits(&mut self, generated: &GeneratedPrograms) {
        let max_transitions = match self.state.network {
            NetworkName::MainnetV0 => Transaction::<MainnetV0>::MAX_TRANSITIONS,
            NetworkName::TestnetV0 => Transaction::<TestnetV0>::MAX_TRANSITIONS,
        };
        let max_allowed = max_transitions.saturating_sub(1);

        let mut counter = TransitionCallCounter::new(generated, &self.program.stubs);

        // Check dependencies first, then the primary program, so diagnostics are deterministic.
        let mut entry_points: Vec<(Symbol, String, Span)> = Vec::with_capacity(self.entry_function_spans.len());
        for (_, import) in &generated.imports {
            let prog_sym = import.program_id.as_symbol();
            for functional in &import.functions {
                if let AleoFunctional::Function(fun) = functional
                    && let Some(&span) = self.entry_function_spans.get(&(prog_sym, fun.name.clone()))
                {
                    entry_points.push((prog_sym, fun.name.clone(), span));
                }
            }
        }
        if let Some(primary) = &generated.primary {
            let prog_sym = primary.program_id.as_symbol();
            for functional in &primary.functions {
                if let AleoFunctional::Function(fun) = functional
                    && let Some(&span) = self.entry_function_spans.get(&(prog_sym, fun.name.clone()))
                {
                    entry_points.push((prog_sym, fun.name.clone(), span));
                }
            }
        }

        for (program, function_name, span) in entry_points {
            match counter.count_transitions(program, &function_name) {
                CallCount::Finite { count, has_dynamic: _ } if count < max_transitions => {}
                CallCount::Finite { count, has_dynamic } => {
                    self.state.handler.emit_err(compiler_error_fns::too_many_transition_calls(
                        count,
                        max_allowed,
                        has_dynamic,
                        span,
                    ));
                }
                CallCount::Cycle => {
                    self.state.handler.emit_err(compiler_error_fns::recursive_transition_calls(max_allowed, span));
                }
            }
        }
    }

    pub(crate) fn next_register(&mut self) -> AleoReg {
        self.next_register += 1;
        AleoReg::R(self.next_register - 1)
    }

    /// Returns the legalized Aleo name for a composite at the given location.
    ///
    /// For local composites the path alone is used (e.g. `[Foo]` → `"Foo"`).
    /// For library composites the library name is prepended so that the resulting
    /// identifier is unique and cannot collide with a local type of the same base
    /// name (e.g. `[math_lib, Foo]` → `"Foo__<hash>"`).
    pub(crate) fn legalize_composite_name(&mut self, loc: &Location) -> String {
        if self.state.interface_only_structs.contains(loc) || self.state.legacy_storage_options.contains_key(loc) {
            self.interface_type_uses.insert(loc.clone());
        }
        Self::composite_name(self.state, self.bytecode_location(loc))
    }

    pub(super) fn bytecode_location<'a>(&'a self, loc: &'a Location) -> &'a Location {
        if self.state.interface_only_structs.contains(loc) {
            self.state.legacy_interface_types.get(loc).map_or(loc, |ty| ty.path.expect_global_location())
        } else if let Some((old, value, _, _)) = self.state.legacy_storage_options.get(loc)
            && self.state.interface_only_structs.contains(value)
        {
            old
        } else {
            loc
        }
    }

    pub(super) fn composite_name(state: &CompilerState, loc: &Location) -> String {
        if state.symbol_table.is_library(loc.program) {
            let full_path: Vec<Symbol> = std::iter::once(loc.program).chain(loc.path.iter().copied()).collect();
            Self::legalize_path(&full_path)
                .unwrap_or_else(|| panic!("path format cannot be legalized at this point: {}", loc))
        } else {
            Self::legalize_path(&loc.path)
                .unwrap_or_else(|| panic!("path format cannot be legalized at this point: {}", loc))
        }
    }

    /// Converts a path into a legal Aleo identifier, if possible.
    ///
    /// # Behavior
    /// - If the path is a single valid Leo identifier (`[a-zA-Z][a-zA-Z0-9_]*`), it's returned as-is.
    /// - If the last segment matches `Name::[args]` (e.g. `Vec3::[3, 4]`), it's converted to a legal identifier using hashing.
    /// - If the path has multiple segments, and all segments are valid identifiers except the last one (which may be `Name::[args]`),
    ///   it's hashed using the last segment as base.
    /// - Returns `None` if:
    ///   - The path is empty
    ///   - Any segment other than the last is not a valid identifier
    ///   - The last segment is invalid and not legalizable
    ///
    /// # Parameters
    /// - `path`: A slice of `Symbol`s representing a path to an item.
    ///
    /// # Returns
    /// - `Some(String)`: A valid Leo identifier.
    /// - `None`: If the path is invalid or cannot be legalized.
    pub(crate) fn legalize_path(path: &[impl std::fmt::Display]) -> Option<String> {
        /// Checks if a string is a legal Leo identifier: [a-zA-Z][a-zA-Z0-9_]*
        fn is_legal_identifier(s: &str) -> bool {
            let mut chars = s.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
                && s.len() <= 31
        }

        /// Generates a hashed Leo identifier from the full path, using the given base segment.
        fn generate_hashed_name(path: &[impl std::fmt::Display], base: &str) -> String {
            use base62::encode;
            use sha2::{Digest, Sha256};
            use std::fmt::Write;

            let full_path = path.iter().format("::").to_string();

            let mut hasher = Sha256::new();
            hasher.update(full_path.as_bytes());
            let hash = hasher.finalize();

            let hash_number = u64::from_be_bytes(hash[..8].try_into().unwrap());
            let hash_base62 = encode(hash_number);

            let fixed_suffix_len = 2 + hash_base62.len(); // "__" + hash
            let max_ident_len = 31 - fixed_suffix_len;

            let mut result = String::new();
            write!(&mut result, "{base:.max_ident_len$}__{hash_base62}").unwrap();
            result
        }

        let last = path.last()?.to_string();

        // Validate all segments except the last
        if path.len() > 1 && !path[..path.len() - 1].iter().all(|sym| is_legal_identifier(&sym.to_string())) {
            return None;
        }

        // === Case 1: Single, legal identifier ===
        if path.len() == 1 && is_legal_identifier(&last) {
            return Some(last);
        }

        // === Case 2: Storage-generated identifiers ===
        //
        // These occur after lowering storage variables into mappings.
        // They can take the forms:
        //   - `some_var__` (for singleton storage)
        //   - `some_var__len__` (for vector length mapping)
        //
        // Both can exceed 31 chars once the "__" or "__len__" suffix is added,
        // so we truncate the base portion to preserve the suffix and make space
        // for the hash. The truncation lengths below were chosen so that:
        // ```
        // total_length = prefix_len + suffix_len + "__" + hash_len <= 31
        // ```
        // where hash_len = 11.
        if let Some(prefix) = last.strip_suffix("__len__") {
            // "some_very_long_storage_variable__len__"
            //  - Keep at most 13 chars from the prefix
            //  - Produces something like: "some_very_lon__len__CpUbpLTf1Ow"
            let truncated_prefix = prefix.get(..13.min(prefix.len()))?;
            return Some(generate_hashed_name(path, &(truncated_prefix.to_owned() + "__len")));
        }

        if let Some(prefix) = last.strip_suffix("__") {
            // "some_very_long_storage_variable__"
            //  - Keep at most 18 chars from the prefix
            //  - Produces something like: "some_very_long_sto__Hn1pThQeV3"
            let truncated_prefix = prefix.get(..18.min(prefix.len()))?;
            return Some(generate_hashed_name(path, &(truncated_prefix.to_owned() + "__")));
        }

        // === Case 3: Matches special form like `path::to::Name::[3, 4]` ===
        let re = regex::Regex::new(r#"^([a-zA-Z_][\w]*)(?:::\[.*?\])?$"#).unwrap();

        if let Some(captures) = re.captures(&last) {
            let ident = captures.get(1)?.as_str();

            // The produced name here will be of the form: `<last>__AYMqiUeJeQN`.
            return Some(generate_hashed_name(path, ident));
        }

        // === Case 4: Matches special form like `path::to::Name?` (last always ends with `?`) ===
        if last.ends_with('?') {
            // Because the last segment of `path` always ends with `?` in case 3, we can guarantee
            // that there will be no conflicts with case 2 (which doesn't allow `?` anywhere).
            //
            // The produced name here will be of the form: `Optional__JZCpIGdQvEZ`.
            return Some(generate_hashed_name(path, "Optional"));
        }

        // Last segment is neither legal nor matches special pattern
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallCount {
    Finite { count: usize, has_dynamic: bool },
    Cycle,
}

struct TransitionCallCounter<'a> {
    leo_programs: IndexMap<Symbol, &'a AleoProgram>,
    stubs: &'a IndexMap<Symbol, Stub>,
    memo: IndexMap<(Symbol, String), CallCount>,
    visiting: IndexSet<(Symbol, String)>,
}

impl<'a> TransitionCallCounter<'a> {
    fn new(generated: &'a GeneratedPrograms, stubs: &'a IndexMap<Symbol, Stub>) -> Self {
        let mut leo_programs: IndexMap<Symbol, &'a AleoProgram> =
            generated.imports.iter().map(|(name, prog)| (Symbol::intern(name), prog)).collect();
        if let Some(primary) = &generated.primary {
            leo_programs.insert(primary.program_id.as_symbol(), primary);
        }
        Self { leo_programs, stubs, memo: IndexMap::new(), visiting: IndexSet::new() }
    }

    fn count_transitions(&mut self, program: Symbol, function_name: &str) -> CallCount {
        let key = (program, function_name.to_owned());
        if let Some(&cached) = self.memo.get(&key) {
            return cached;
        }
        if !self.visiting.insert(key) {
            return CallCount::Cycle;
        }

        let Some(&aleo_program) = self.leo_programs.get(&program) else {
            self.visiting.pop();
            return CallCount::Finite { count: 1, has_dynamic: false };
        };

        let Some(function) = aleo_program.functions.iter().find_map(|functional| match functional {
            AleoFunctional::Function(fun) if fun.name == function_name => Some(fun),
            _ => None,
        }) else {
            self.visiting.pop();
            return CallCount::Finite { count: 1, has_dynamic: false };
        };

        let mut total: usize = 1;
        let mut has_dynamic = false;

        for stmt in &function.statements {
            match stmt {
                AleoStmt::Call(target, ..) => {
                    let sub = self.count_call_target(program, aleo_program, target);
                    match sub {
                        CallCount::Cycle => {
                            self.visiting.pop();
                            return CallCount::Cycle;
                        }
                        CallCount::Finite { count, has_dynamic: sub_dynamic } => {
                            total = total.saturating_add(count);
                            has_dynamic |= sub_dynamic;
                        }
                    }
                }
                AleoStmt::CallDynamic(..) => {
                    has_dynamic = true;
                    total = total.saturating_add(1);
                }
                _ => {}
            }
        }

        self.visiting.pop();
        let result = CallCount::Finite { count: total, has_dynamic };
        self.memo.insert((program, function_name.to_owned()), result);
        result
    }

    fn count_call_target(&mut self, caller_program: Symbol, caller_aleo: &'a AleoProgram, target: &str) -> CallCount {
        if let Some((callee_prog_str, callee_fn)) = target.split_once('/') {
            let callee_prog = Symbol::intern(callee_prog_str);
            if let Some(&callee_aleo) = self.leo_programs.get(&callee_prog) {
                match callee_aleo.functions.iter().find(|f| functional_name(f) == Some(callee_fn)) {
                    Some(AleoFunctional::Function(_)) => self.count_transitions(callee_prog, callee_fn),
                    Some(AleoFunctional::Closure(_) | AleoFunctional::Finalize(_) | AleoFunctional::View(_)) | None => {
                        CallCount::Finite { count: 0, has_dynamic: false }
                    }
                }
            } else if let Some(Stub::FromAleo { program: aleo_stub, .. }) = self.stubs.get(&callee_prog) {
                let callee_sym = Symbol::intern(callee_fn);
                let is_entry = aleo_stub
                    .functions
                    .iter()
                    .find(|(sym, stub)| *sym == callee_sym || stub.identifier.name == callee_sym)
                    .is_some_and(|(_, stub)| stub.variant == Variant::EntryPoint);
                CallCount::Finite { count: usize::from(is_entry), has_dynamic: false }
            } else {
                CallCount::Finite { count: 1, has_dynamic: false }
            }
        } else {
            match caller_aleo.functions.iter().find(|f| functional_name(f) == Some(target)) {
                Some(AleoFunctional::Function(_)) => self.count_transitions(caller_program, target),
                Some(AleoFunctional::Closure(_) | AleoFunctional::Finalize(_) | AleoFunctional::View(_)) | None => {
                    CallCount::Finite { count: 0, has_dynamic: false }
                }
            }
        }
    }
}

fn functional_name(functional: &AleoFunctional) -> Option<&str> {
    match functional {
        AleoFunctional::Function(fun) => Some(&fun.name),
        AleoFunctional::Closure(closure) => Some(&closure.name),
        AleoFunctional::View(view) => Some(&view.name),
        AleoFunctional::Finalize(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AleoClosure, AleoFunction, AleoView};
    use leo_ast::{FunctionStub, Identifier, NodeID};
    use leo_span::sym;

    fn make_program_id(name: &str) -> ProgramId {
        let bare = name.strip_suffix(".aleo").unwrap_or(name);
        ProgramId {
            name: Identifier::new(Symbol::intern(bare), NodeID::default()),
            network: Identifier::new(sym::aleo, NodeID::default()),
        }
    }

    fn make_program(name: &str, functions: Vec<AleoFunctional>) -> AleoProgram {
        AleoProgram {
            imports: Vec::new(),
            program_id: make_program_id(name),
            data_types: Vec::new(),
            mappings: Vec::new(),
            functions,
            constructor: None,
        }
    }

    fn make_fn(name: &str, statements: Vec<AleoStmt>) -> AleoFunctional {
        AleoFunctional::Function(AleoFunction { name: name.to_owned(), inputs: Vec::new(), statements, finalize: None })
    }

    #[test]
    fn transition_call_counter_transitive_closure_dynamic_and_cycle() {
        leo_span::create_session_if_not_set_then(|_| {
            let leaf = make_program("leaf.aleo", vec![make_fn("mint", vec![])]);
            let mid = make_program("mid.aleo", vec![
                make_fn("f", vec![
                    AleoStmt::Call("leaf.aleo/mint".to_owned(), vec![], vec![]),
                    AleoStmt::Call("helper".to_owned(), vec![], vec![]),
                ]),
                AleoFunctional::Closure(AleoClosure { name: "helper".to_owned(), inputs: vec![], statements: vec![] }),
                AleoFunctional::View(AleoView { name: "peek".to_owned(), inputs: vec![], statements: vec![] }),
            ]);
            let top = make_program("top.aleo", vec![
                make_fn("main", vec![
                    AleoStmt::Call("mid.aleo/f".to_owned(), vec![], vec![]),
                    AleoStmt::Call("mid.aleo/f".to_owned(), vec![], vec![]),
                ]),
                make_fn("dyn", vec![AleoStmt::CallDynamic(
                    AleoExpr::U64(0),
                    AleoExpr::RawName("'aleo'".to_owned()),
                    AleoExpr::RawName("'mint'".to_owned()),
                    vec![],
                    vec![],
                    vec![],
                    vec![],
                )]),
                make_fn("cycle_a", vec![AleoStmt::Call("cycle_b".to_owned(), vec![], vec![])]),
                make_fn("cycle_b", vec![AleoStmt::Call("cycle_a".to_owned(), vec![], vec![])]),
            ]);

            // External Aleo stub with one entry point and one closure.
            let mut stubs = IndexMap::new();
            let aleo_stub = leo_ast::AleoProgram {
                stub_id: make_program_id("ext.aleo"),
                functions: vec![
                    (
                        Symbol::intern("ext_entry"),
                        FunctionStub::new(
                            vec![],
                            false,
                            Variant::EntryPoint,
                            Identifier::new(Symbol::intern("ext_entry"), NodeID::default()),
                            vec![],
                            vec![],
                            Span::default(),
                            NodeID::default(),
                        ),
                    ),
                    (
                        Symbol::intern("ext_closure"),
                        FunctionStub::new(
                            vec![],
                            false,
                            Variant::Fn,
                            Identifier::new(Symbol::intern("ext_closure"), NodeID::default()),
                            vec![],
                            vec![],
                            Span::default(),
                            NodeID::default(),
                        ),
                    ),
                ],
                ..Default::default()
            };
            stubs.insert(Symbol::intern("ext.aleo"), Stub::from(aleo_stub));

            let generated = GeneratedPrograms {
                imports: vec![("leaf.aleo".to_owned(), leaf), ("mid.aleo".to_owned(), mid)],
                primary: Some(top),
            };
            let mut counter = TransitionCallCounter::new(&generated, &stubs);

            assert_eq!(counter.count_transitions(Symbol::intern("mid.aleo"), "f"), CallCount::Finite {
                count: 2,
                has_dynamic: false
            });
            assert_eq!(counter.count_transitions(Symbol::intern("top.aleo"), "main"), CallCount::Finite {
                count: 5,
                has_dynamic: false
            });
            assert!(matches!(counter.count_transitions(Symbol::intern("top.aleo"), "dyn"), CallCount::Finite {
                count: 2,
                has_dynamic: true
            }));
            assert!(matches!(
                counter.count_call_target(
                    Symbol::intern("top.aleo"),
                    generated.primary.as_ref().unwrap(),
                    "ext.aleo/ext_entry"
                ),
                CallCount::Finite { count: 1, has_dynamic: false }
            ));
            assert!(matches!(
                counter.count_call_target(
                    Symbol::intern("top.aleo"),
                    generated.primary.as_ref().unwrap(),
                    "ext.aleo/ext_closure"
                ),
                CallCount::Finite { count: 0, has_dynamic: false }
            ));
            assert!(matches!(counter.count_transitions(Symbol::intern("top.aleo"), "cycle_a"), CallCount::Cycle));
        });
    }
}
