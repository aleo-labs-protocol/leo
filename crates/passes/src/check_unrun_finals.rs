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

//! Rejects an entry point `fn` that gets a `Final` from an external or dynamic call but has no
//! final block.
//!
//! Such a `Final` can only be run from the entry point's final block. Without one, it never runs,
//! and snarkVM rejects the deployment: a function that calls another program's function with a
//! finalize must have a finalize itself.
//!
//! The check runs once loop unrolling has finished, so a call in a loop that is unrolled away is
//! not counted, and it looks at calls rather than bindings, so a call whose `Final` is discarded
//! (`other.aleo::f(x);`) is counted as well. Final blocks have been lifted into `Finalize`
//! functions by then, so an entry point has one if it calls a `Finalize` function. Local
//! dependencies compiled from source are checked as well.

use crate::{CompilerState, Pass};

use leo_ast::*;
use leo_errors::Result;
use leo_span::{Span, Symbol};

use indexmap::IndexSet;

pub struct CheckUnrunFinals;

impl Pass for CheckUnrunFinals {
    type Input = ();
    type Output = ();

    const NAME: &'static str = "CheckUnrunFinals";

    fn do_pass(_: Self::Input, state: &mut CompilerState) -> Result<Self::Output> {
        // An unrolled loop repeats a call with the same span, so each call is reported once.
        let mut unrun = IndexSet::new();

        if let Ast::Program(program) = &state.ast {
            // Local dependencies compiled from source are stubs, and are checked too.
            let dependencies = program.stubs.values().filter_map(|stub| match stub {
                Stub::FromLeo { program, .. } => Some(program),
                _ => None,
            });
            let scopes =
                std::iter::once(program).chain(dependencies).flat_map(|program| program.program_scopes.values());
            for scope in scopes {
                let program_name = scope.program_id.as_symbol();
                for (_, function) in &scope.functions {
                    if function.variant != Variant::EntryPoint {
                        continue;
                    }
                    let mut finder = FinalCallFinder {
                        state,
                        program: program_name,
                        calls_finalize: false,
                        final_calls: Vec::new(),
                    };
                    finder.visit_block(&function.block);
                    if !finder.calls_finalize {
                        unrun.extend(finder.final_calls);
                    }
                }
            }
        }

        for (callee, span) in unrun {
            state.handler.emit_err(crate::errors::type_checker::final_not_consumed_without_final_block(callee, span));
        }

        state.handler.last_err()?;
        Ok(())
    }
}

/// Collects the calls in an entry point that produce a `Final`, and whether it calls a `Finalize`.
struct FinalCallFinder<'a> {
    state: &'a CompilerState,
    program: Symbol,
    calls_finalize: bool,
    final_calls: Vec<(String, Span)>,
}

impl FinalCallFinder<'_> {
    fn produces_final(&self, id: NodeID) -> bool {
        fn contains_final(ty: &TypeKind) -> bool {
            match ty {
                TypeKind::Future(_) => true,
                TypeKind::Tuple(tuple) => tuple.elements().iter().any(contains_final),
                _ => false,
            }
        }
        self.state.type_table.get(&id).is_some_and(|ty| contains_final(&self.state.types.resolve(ty)))
    }
}

impl AstVisitor for FinalCallFinder<'_> {
    type AdditionalInput = ();
    type Output = ();

    fn visit_call(&mut self, input: &CallExpression, _additional: &Self::AdditionalInput) -> Self::Output {
        if let Some(location) = input.function.try_global_location() {
            if location.program == self.program {
                let is_finalize = self
                    .state
                    .symbol_table
                    .lookup_function(self.program, location)
                    .is_some_and(|symbol| symbol.function.variant == Variant::Finalize);
                self.calls_finalize |= is_finalize;
            } else if self.produces_final(input.id) {
                self.final_calls.push((input.function.to_string(), input.span));
            }
        }

        input.const_arguments.iter().for_each(|expr| self.visit_expression(expr, &()));
        input.arguments.iter().for_each(|expr| self.visit_expression(expr, &()));
    }

    fn visit_dynamic_op(&mut self, input: &DynamicOpExpression, _additional: &Self::AdditionalInput) -> Self::Output {
        if matches!(input.kind, DynamicOpKind::Call { .. }) && self.produces_final(input.id) {
            self.final_calls.push(("a dynamic call".to_string(), input.span));
        }

        self.visit_expression(&input.target_program, &());
        if let Some(network) = &input.network {
            self.visit_expression(network, &());
        }
        if let DynamicOpKind::Call { arguments, .. } | DynamicOpKind::Op { arguments, .. } = &input.kind {
            arguments.iter().for_each(|expr| self.visit_expression(expr, &()));
        }
    }

    fn visit_intrinsic(&mut self, input: &IntrinsicExpression, _additional: &Self::AdditionalInput) -> Self::Output {
        if input.name == leo_span::sym::_dynamic_call && self.produces_final(input.id) {
            self.final_calls.push(("a dynamic call".to_string(), input.span));
        }

        input.arguments.iter().for_each(|expr| self.visit_expression(expr, &()));
    }
}
