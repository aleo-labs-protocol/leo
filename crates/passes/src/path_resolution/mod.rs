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

//! A transform pass that resolves AST paths into explicit local or global references
//! and constructs all local scopes in the symbol table.
//!
//! This pass walks the AST and transforms each `Path` from an unresolved, user-written
//! form into either a local or global target, based on syntactic context and the current
//! symbol table state. Global paths are resolved to fully qualified `Location`s, while
//! local paths are resolved to concrete local symbols. Unresolvable paths are reported
//! as errors.
//!
//! In addition to path resolution, this pass is responsible for creating all local
//! scopes and inserting local bindings (inputs, const parameters, local variables,
//! loop iterators, etc.) into the symbol table. After this pass completes, the symbol
//! table contains a complete and accurate representation of all lexical scopes.
//!
//! # Key behaviors:
//! - Paths with qualifiers are always resolved as global paths.
//! - Unqualified paths are resolved as global or local based on symbol table lookup.
//! - Global paths are resolved relative to the current module and program context.
//! - Local scopes are created for functions, blocks, composites, constructors, and loops.
//! - Local variables are inserted with their declaration kind, but without final types.
//!
//! # Pipeline position:
//! This pass runs after `GlobalVarsCollection` and before `GlobalItemsCollection`.
//! Subsequent passes (e.g. type checking) assume that all paths are resolved and
//! that all scopes already exist, and therefore do not create or mutate scopes.

use crate::Pass;

use indexmap::{IndexMap, IndexSet};
use leo_ast::{
    AleoProgram,
    Ast,
    Expression,
    Library,
    LiteralVariant,
    Location,
    Program,
    Stub,
    TypeKind,
    UnitReconstructor as _,
    const_eval::{self, Value},
};
use leo_errors::Result;
use leo_span::Symbol;

mod ast;

mod program;

mod visitor;
use visitor::*;

/// Safely resolves an unsuffixed literal string to the given numeric type without panicking on
/// out-of-range literals (which later type checking will report).
fn resolve_unsuffixed_literal(s: &str, ty: &Option<TypeKind>) -> Option<Value> {
    let ty = ty.as_ref()?;
    let cleaned = s.replace('_', "");
    match ty {
        TypeKind::Integer(leo_ast::IntegerType::U8) => cleaned.parse::<u8>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::U16) => cleaned.parse::<u16>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::U32) => cleaned.parse::<u32>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::U64) => cleaned.parse::<u64>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::U128) => cleaned.parse::<u128>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::I8) => cleaned.parse::<i8>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::I16) => cleaned.parse::<i16>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::I32) => cleaned.parse::<i32>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::I64) => cleaned.parse::<i64>().ok().map(Value::from),
        TypeKind::Integer(leo_ast::IntegerType::I128) => cleaned.parse::<i128>().ok().map(Value::from),
        _ => None,
    }
}

fn eval_const_expr(
    expr: &Expression,
    program: Symbol,
    module: &[Symbol],
    imports: &IndexSet<Symbol>,
    expected: &Option<TypeKind>,
    resolved: &IndexMap<Location, Value>,
) -> Option<Value> {
    match expr {
        Expression::Literal(lit) => {
            if let LiteralVariant::Unsuffixed(s) = &lit.variant {
                resolve_unsuffixed_literal(s, expected).or_else(|| const_eval::literal_to_value(lit, &None).ok())
            } else {
                const_eval::literal_to_value(lit, &None).ok()
            }
        }
        Expression::Path(path) => {
            let loc = if let Some(loc) = path.try_global_location() {
                loc.clone()
            } else {
                path.clone()
                    .resolve_as_global_in_module(program, imports, module.to_vec())
                    .expect_global_location()
                    .clone()
            };
            resolved.get(&loc).cloned()
        }
        Expression::Unary(unary) => {
            let value = eval_const_expr(&unary.receiver, program, module, imports, expected, resolved)?;
            const_eval::evaluate_unary(unary.span, unary.op, &value, expected).ok()
        }
        Expression::Binary(binary) => {
            let lhs = eval_const_expr(&binary.left, program, module, imports, expected, resolved)?;
            let rhs = eval_const_expr(&binary.right, program, module, imports, expected, resolved)?;
            const_eval::evaluate_binary(binary.span, binary.op, &lhs, &rhs, expected).ok()
        }
        Expression::Cast(cast) => {
            let value = eval_const_expr(&cast.expression, program, module, imports, &None, resolved)?;
            value.cast(cast.type_.kind())
        }
        Expression::Ternary(ternary) => {
            let cond = eval_const_expr(&ternary.condition, program, module, imports, &None, resolved)?;
            if const_eval::TryAsRef::<bool>::try_as_ref(&cond).copied()? {
                eval_const_expr(&ternary.if_true, program, module, imports, expected, resolved)
            } else {
                eval_const_expr(&ternary.if_false, program, module, imports, expected, resolved)
            }
        }
        Expression::Tuple(tuple) => {
            let elems = tuple
                .elements
                .iter()
                .map(|elem| eval_const_expr(elem, program, module, imports, &None, resolved))
                .collect::<Option<Vec<_>>>()?;
            Some(Value::make_tuple(elems))
        }
        Expression::Array(array) => {
            let elems = array
                .elements
                .iter()
                .map(|elem| eval_const_expr(elem, program, module, imports, &None, resolved))
                .collect::<Option<Vec<_>>>()?;
            Some(Value::make_array(elems.into_iter()))
        }
        Expression::Repeat(repeat) => {
            let value = eval_const_expr(&repeat.expr, program, module, imports, &None, resolved)?;
            let count = eval_const_expr(&repeat.count, program, module, imports, &None, resolved)?.as_u32()?;
            Some(Value::make_array(std::iter::repeat_n(value, count as usize)))
        }
        Expression::ArrayAccess(access) => {
            let arr = eval_const_expr(&access.array, program, module, imports, &None, resolved)?;
            let idx = eval_const_expr(&access.index, program, module, imports, &None, resolved)?.as_u32()?;
            arr.array_index(idx as usize)
        }
        Expression::TupleAccess(access) => {
            let tuple = eval_const_expr(&access.tuple, program, module, imports, &None, resolved)?;
            tuple.tuple_index(access.index.value())
        }
        _ => None,
    }
}

/// Evaluates global `const` declarations across the compilation unit and all stubs so that
/// array lengths inside lifted external `Future` types can be resolved to concrete `u32` literals
/// even when they reference private constants from their defining program.
fn resolve_global_consts(ast: &Ast) -> IndexMap<Location, Value> {
    struct PendingConst {
        module: Vec<Symbol>,
        imports: IndexSet<Symbol>,
        expected: Option<TypeKind>,
        value: Expression,
    }

    fn collect_program(
        program: &Program,
        entries: &mut Vec<(Location, PendingConst)>,
        visited: &mut std::collections::HashSet<Symbol>,
    ) {
        let library_imports: Vec<Symbol> =
            program.stubs.iter().filter_map(|(sym, stub)| stub.is_library().then_some(*sym)).collect();
        for (_, scope) in &program.program_scopes {
            let prog = scope.program_id.as_symbol();
            if !visited.insert(prog) {
                continue;
            }
            let imports: IndexSet<Symbol> =
                program.imports.keys().copied().chain(library_imports.iter().copied()).collect();
            for (name, decl) in &scope.consts {
                let location = Location::new(prog, vec![*name]);
                entries.push((location, PendingConst {
                    module: Vec::new(),
                    imports: imports.clone(),
                    expected: Some(decl.type_.kind().clone()),
                    value: decl.value.clone(),
                }));
            }
            for (mod_path, module) in &program.modules {
                for (name, decl) in &module.consts {
                    let mut path = mod_path.clone();
                    path.push(*name);
                    let location = Location::new(prog, path);
                    entries.push((location, PendingConst {
                        module: mod_path.clone(),
                        imports: imports.clone(),
                        expected: Some(decl.type_.kind().clone()),
                        value: decl.value.clone(),
                    }));
                }
            }
        }
        for stub in program.stubs.values() {
            collect_stub(stub, entries, visited);
        }
    }

    fn collect_library(
        library: &Library,
        entries: &mut Vec<(Location, PendingConst)>,
        visited: &mut std::collections::HashSet<Symbol>,
    ) {
        if !visited.insert(library.name) {
            return;
        }
        let imports: IndexSet<Symbol> =
            library.stubs.iter().filter_map(|(sym, stub)| stub.is_library().then_some(*sym)).collect();
        for (name, decl) in &library.consts {
            let location = Location::new(library.name, vec![*name]);
            entries.push((location, PendingConst {
                module: Vec::new(),
                imports: imports.clone(),
                expected: Some(decl.type_.kind().clone()),
                value: decl.value.clone(),
            }));
        }
        for (mod_path, module) in &library.modules {
            for (name, decl) in &module.consts {
                let mut path = mod_path.clone();
                path.push(*name);
                let location = Location::new(library.name, path);
                entries.push((location, PendingConst {
                    module: mod_path.clone(),
                    imports: imports.clone(),
                    expected: Some(decl.type_.kind().clone()),
                    value: decl.value.clone(),
                }));
            }
        }
        for stub in library.stubs.values() {
            collect_stub(stub, entries, visited);
        }
    }

    fn collect_aleo(
        program: &AleoProgram,
        entries: &mut Vec<(Location, PendingConst)>,
        visited: &mut std::collections::HashSet<Symbol>,
    ) {
        let prog = program.stub_id.as_symbol();
        if !visited.insert(prog) {
            return;
        }
        for (name, decl) in &program.consts {
            let location = Location::new(prog, vec![*name]);
            entries.push((location, PendingConst {
                module: Vec::new(),
                imports: IndexSet::new(),
                expected: Some(decl.type_.kind().clone()),
                value: decl.value.clone(),
            }));
        }
    }

    fn collect_stub(
        stub: &Stub,
        entries: &mut Vec<(Location, PendingConst)>,
        visited: &mut std::collections::HashSet<Symbol>,
    ) {
        match stub {
            Stub::FromLeo { program, .. } => collect_program(program, entries, visited),
            Stub::FromLibrary { library, .. } => collect_library(library, entries, visited),
            Stub::FromAleo { program, .. } => collect_aleo(program, entries, visited),
        }
    }

    let mut entries = Vec::new();
    let mut visited = std::collections::HashSet::new();
    match ast {
        Ast::Program(program) => collect_program(program, &mut entries, &mut visited),
        Ast::Library(library) => collect_library(library, &mut entries, &mut visited),
    }

    let mut resolved: IndexMap<Location, Value> = IndexMap::new();
    loop {
        let mut progress = false;
        for (loc, pending) in &entries {
            if resolved.contains_key(loc) {
                continue;
            }
            if let Some(val) = eval_const_expr(
                &pending.value,
                loc.program,
                &pending.module,
                &pending.imports,
                &pending.expected,
                &resolved,
            ) {
                resolved.insert(loc.clone(), val);
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    resolved
}

pub struct PathResolution;

impl Pass for PathResolution {
    type Input = ();
    type Output = ();

    const NAME: &str = "PathResolution";

    fn do_pass(_input: Self::Input, state: &mut crate::CompilerState) -> Result<Self::Output> {
        let ast = std::mem::take(&mut state.ast);
        let global_consts = resolve_global_consts(&ast);
        let mut visitor = PathResolutionVisitor {
            state,
            program: Symbol::intern(""),
            module: Vec::new(),
            global_consts,
            external_future_program: None,
        };

        let ast = match ast {
            Ast::Program(program) => Ast::Program(visitor.reconstruct_program(program)),
            Ast::Library(library) => Ast::Library(visitor.reconstruct_library(library)),
        };

        visitor.state.handler.last_err()?;
        visitor.state.ast = ast;

        Ok(())
    }
}
