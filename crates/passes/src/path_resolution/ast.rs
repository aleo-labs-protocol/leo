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

use super::{PathResolutionVisitor, eval_const_expr};
use crate::{VariableSymbol, VariableType};
use leo_ast::{
    ArrayType,
    AstReconstructor,
    Block,
    CallExpression,
    CompositeExpression,
    CompositeFieldInitializer,
    CompositeType,
    ConstDeclaration,
    DefinitionPlace,
    DefinitionStatement,
    ErrExpression,
    Expression,
    FutureType,
    IntegerType,
    IterationStatement,
    Literal,
    Node as _,
    Path,
    Statement,
    TypeInterner,
    TypeKind,
};

impl AstReconstructor for PathResolutionVisitor<'_> {
    type AdditionalInput = ();
    type AdditionalOutput = ();

    fn interner(&self) -> &TypeInterner {
        &self.state.types
    }

    fn reconstruct_future_type(&mut self, input: FutureType) -> (TypeKind, Self::AdditionalOutput) {
        let prev_external = self.external_future_program;
        if let Some(location) = &input.location
            && location.program != self.program
        {
            self.external_future_program = Some(location.program);
        }
        let inputs = input.inputs.into_iter().map(|input| self.reconstruct_type(input).0).collect();
        self.external_future_program = prev_external;
        (TypeKind::Future(FutureType { inputs, ..input }), Default::default())
    }

    fn reconstruct_array_type(&mut self, input: ArrayType) -> (TypeKind, Self::AdditionalOutput) {
        let element_type = Box::new(self.reconstruct_type(*input.element_type).0);
        // An explicit external `Future` embedded in a lifted finalize signature can carry an
        // array length referencing a private `const` from its defining program (e.g. `[u8; N]`).
        // Resolve such constant lengths to concrete `u32` literals before path resolution runs
        // on the length expression so the importer does not report an unknown or inaccessible
        // variable.
        let length = if self.external_future_program.is_some()
            && !matches!(*input.length, Expression::Literal(_))
            && let Some(value) = eval_const_expr(
                &input.length,
                self.program,
                &self.module,
                &self.state.symbol_table.get_imports(&self.program),
                &Some(TypeKind::Integer(IntegerType::U32)),
                &self.global_consts,
            )
            && let Some(len) = value.as_u32()
        {
            Literal::integer(IntegerType::U32, len.to_string(), input.length.span(), self.state.node_builder.next_id())
                .into()
        } else {
            self.reconstruct_expression(*input.length, &()).0
        };
        (TypeKind::Array(ArrayType { element_type, length: Box::new(length) }), Default::default())
    }

    fn reconstruct_composite_type(&mut self, mut input: CompositeType) -> (TypeKind, Self::AdditionalOutput) {
        if !input.path.is_resolved() {
            input.path = input.path.resolve_as_global_in_module(
                self.program,
                &self.state.symbol_table.get_imports(&self.program),
                self.module.clone(),
            );
        }
        (
            TypeKind::Composite(CompositeType {
                path: input.path,
                const_arguments: input
                    .const_arguments
                    .into_iter()
                    .map(|arg| self.reconstruct_expression(arg, &()).0)
                    .collect(),
            }),
            Default::default(),
        )
    }

    fn reconstruct_err(&mut self, input: ErrExpression, _additional: &()) -> (Expression, Self::AdditionalOutput) {
        (input.into(), ())
    }

    fn reconstruct_call(
        &mut self,
        mut input: CallExpression,
        _additional: &(),
    ) -> (Expression, Self::AdditionalOutput) {
        if !input.function.is_resolved() {
            input.function = input.function.resolve_as_global_in_module(
                self.program,
                &self.state.symbol_table.get_imports(&self.program),
                self.module.clone(),
            );
        }
        (
            CallExpression {
                function: input.function,
                const_arguments: input
                    .const_arguments
                    .into_iter()
                    .map(|arg| self.reconstruct_expression(arg, &()).0)
                    .collect(),
                arguments: input.arguments.into_iter().map(|arg| self.reconstruct_expression(arg, &()).0).collect(),
                ..input
            }
            .into(),
            Default::default(),
        )
    }

    fn reconstruct_composite_init(
        &mut self,
        mut input: CompositeExpression,
        _additional: &(),
    ) -> (Expression, Self::AdditionalOutput) {
        if !input.path.is_resolved() {
            input.path = input.path.resolve_as_global_in_module(
                self.program,
                &self.state.symbol_table.get_imports(&self.program),
                self.module.clone(),
            );
        }
        let base = input.base.take().map(|base| Box::new(self.reconstruct_expression(*base, &()).0));
        (
            CompositeExpression {
                path: input.path,
                base,
                const_arguments: input
                    .const_arguments
                    .into_iter()
                    .map(|arg| self.reconstruct_expression(arg, &()).0)
                    .collect(),
                members: input
                    .members
                    .into_iter()
                    .map(|member| CompositeFieldInitializer {
                        identifier: member.identifier,
                        expression: member.expression.map(|expr| self.reconstruct_expression(expr, &()).0),
                        span: member.span,
                        id: member.id,
                    })
                    .collect(),
                ..input
            }
            .into(),
            Default::default(),
        )
    }

    fn reconstruct_path(&mut self, mut input: Path, _additional: &()) -> (Expression, Self::AdditionalOutput) {
        let has_qualifier = !input.qualifier().is_empty();

        if has_qualifier {
            // Paths with qualifiers must refer to a global.
            input = input.resolve_as_global_in_module(
                self.program,
                &self.state.symbol_table.get_imports(&self.program),
                self.module.clone(),
            );
        } else {
            let potentially_global = input.clone().resolve_as_global_in_module(
                self.program,
                &self.state.symbol_table.get_imports(&self.program),
                self.module.clone(),
            );

            if self
                .state
                .symbol_table
                .lookup_global(self.program, potentially_global.expect_global_location())
                .is_some()
            {
                // If already inserted as a global variable in the symbol table, just resolve it to global.
                input = potentially_global;
            } else if input.user_program().is_none()
                && self.state.symbol_table.lookup_local(input.identifier().name).is_some()
            {
                // If already inserted as a local variable in the symbol table, just resolve it to local
                input = input.to_local();
            } else {
                // Otherwise, unknown path.
                self.state.handler.emit_err(crate::errors::type_checker::unknown_sym(
                    "variable",
                    input.clone(),
                    input.span(),
                ));
            }
        }

        // Convert to Expression BEFORE consuming input
        let expr: Expression = input.clone().into();
        (expr, Default::default())
    }

    fn reconstruct_const(&mut self, input: ConstDeclaration) -> (Statement, Self::AdditionalOutput) {
        let reconstructed_type = self.reconstruct_type_node(input.type_).0;
        let reconstructed_value = self.reconstruct_expression(input.value, &Default::default()).0;

        // Are we in a global scope? If not, then this is a local `const`. Insert it as a local in
        // the symbol table.
        if !self.state.symbol_table.global_scope()
            && let Err(err) = self.state.symbol_table.insert_variable(
                self.program,
                &self.module,
                &[input.place.name],
                VariableSymbol {
                    type_: None,
                    span: input.place.span,
                    declaration: VariableType::Const,
                    is_exported: None,
                },
            )
        {
            self.state.handler.emit_err(err);
        }

        (ConstDeclaration { type_: reconstructed_type, value: reconstructed_value, ..input }.into(), Default::default())
    }

    fn reconstruct_definition(&mut self, input: DefinitionStatement) -> (Statement, Self::AdditionalOutput) {
        let reconstructed_type = input.type_.map(|ty| self.reconstruct_type_node(ty).0);
        let reconstructed_value = self.reconstruct_expression(input.value, &Default::default()).0;

        let identifiers = match &input.place {
            DefinitionPlace::Single(identifier) => std::slice::from_ref(identifier),
            DefinitionPlace::Multiple(identifiers) => identifiers.as_slice(),
        };
        for identifier in identifiers {
            if let Err(err) = self.state.symbol_table.insert_variable(
                self.program,
                &self.module,
                &[identifier.name],
                VariableSymbol {
                    type_: None,
                    span: identifier.span,
                    declaration: VariableType::Mut,
                    is_exported: None,
                },
            ) {
                self.state.handler.emit_err(err);
            }
        }

        (
            DefinitionStatement { type_: reconstructed_type, value: reconstructed_value, ..input }.into(),
            Default::default(),
        )
    }

    fn reconstruct_block(&mut self, input: Block) -> (Block, Self::AdditionalOutput) {
        self.in_scope(input.id, |slf| {
            (
                Block {
                    statements: input.statements.into_iter().map(|s| slf.reconstruct_statement(s).0).collect(),
                    span: input.span,
                    id: input.id,
                },
                Default::default(),
            )
        })
    }

    fn reconstruct_iteration(&mut self, input: IterationStatement) -> (Statement, Self::AdditionalOutput) {
        let reconstructed_type = input.type_.map(|ty| self.reconstruct_type_node(ty).0);
        let reconstructed_start = self.reconstruct_expression(input.start, &Default::default()).0;
        let reconstructed_stop = self.reconstruct_expression(input.stop, &Default::default()).0;

        self.in_scope(input.id, |slf| {
            // Insert the iterator into the symbol table.
            if let Err(err) = slf.state.symbol_table.insert_variable(
                slf.program,
                &slf.module,
                &[input.variable.name],
                VariableSymbol {
                    type_: None,
                    span: input.variable.span,
                    declaration: VariableType::Const,
                    is_exported: None,
                },
            ) {
                slf.state.handler.emit_err(err);
            }

            (
                IterationStatement {
                    type_: reconstructed_type,
                    start: reconstructed_start,
                    stop: reconstructed_stop,
                    block: slf.reconstruct_block(input.block).0,
                    ..input
                }
                .into(),
                Default::default(),
            )
        })
    }
}
