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

use super::OptionLoweringVisitor;

use leo_ast::*;
use leo_span::{Span, Symbol};

use indexmap::IndexMap;

impl leo_ast::AstReconstructor for OptionLoweringVisitor<'_> {
    type AdditionalInput = Option<TypeKind>;
    type AdditionalOutput = Vec<Statement>;

    fn interner(&self) -> &TypeInterner {
        &self.state.types
    }

    /* Types */
    fn reconstruct_array_type(&mut self, input: ArrayType) -> (TypeKind, Self::AdditionalOutput) {
        let (length, stmts) = self.reconstruct_expression(*input.length, &None);
        (
            TypeKind::Array(ArrayType {
                element_type: Box::new(self.reconstruct_type(*input.element_type).0),
                length: Box::new(length),
            }),
            stmts,
        )
    }

    fn reconstruct_composite_type(&mut self, input: CompositeType) -> (TypeKind, Self::AdditionalOutput) {
        let mut statements = Vec::new();

        let const_arguments = input
            .const_arguments
            .into_iter()
            .map(|arg| {
                let (expr, stmts) = self.reconstruct_expression(arg, &None);
                statements.extend(stmts);
                expr
            })
            .collect();

        (TypeKind::Composite(CompositeType { const_arguments, ..input }), statements)
    }

    fn reconstruct_optional_type(&mut self, input: OptionalType) -> (TypeKind, Self::AdditionalOutput) {
        let (inner_type, _) = self.reconstruct_type(*input.inner.clone());

        // Create an optional wrapper struct for `inner_type`
        let struct_name = self.insert_optional_wrapper_struct(&inner_type, None);

        (
            TypeKind::Composite(CompositeType {
                path: Path::from(Identifier::new(struct_name, self.state.node_builder.next_id()))
                    .to_global(Location::new(self.program, vec![struct_name])),
                const_arguments: vec![], // this is not a generic struct
            }),
            Default::default(),
        )
    }

    fn reconstruct_future_type(&mut self, input: FutureType) -> (TypeKind, Self::AdditionalOutput) {
        let target_scope = input.location.as_ref().and_then(|loc| {
            let target_program = loc.program;
            let target_module = if loc.path.len() > 1 { loc.path[..loc.path.len() - 1].to_vec() } else { vec![] };
            (target_program != self.program || target_module != self.module).then_some((target_program, target_module))
        });
        if let Some((target_program, target_module)) = target_scope {
            let future_ty = self.in_unit_scope(target_program, &target_module, |slf| {
                TypeKind::Future(FutureType {
                    inputs: input.inputs.into_iter().map(|ty| slf.reconstruct_type(ty).0).collect(),
                    ..input
                })
            });
            return (future_ty, Default::default());
        }
        (
            TypeKind::Future(FutureType {
                inputs: input.inputs.into_iter().map(|input| self.reconstruct_type(input).0).collect(),
                ..input
            }),
            Default::default(),
        )
    }

    /* Expressions */
    fn reconstruct_expression(
        &mut self,
        input: Expression,
        additional: &Option<TypeKind>,
    ) -> (Expression, Self::AdditionalOutput) {
        // Handle `None` literal separately
        if let Expression::Literal(Literal { variant: LiteralVariant::None, .. }) = input {
            if let Some(TypeKind::Composite(ct)) = additional {
                let loc = ct.path.expect_global_location();
                if let Some(val_ty) = self.optional_wrapper_val_ty(loc).cloned() {
                    let target_program = loc.program;
                    let none_expr = self.in_unit_scope(target_program, &[], |slf| slf.wrap_none(&val_ty, input.id()));
                    return (none_expr, vec![]);
                }
            }
            let Some(TypeKind::Optional(OptionalType { inner })) =
                self.state.type_table.get(&input.id()).map(|t| self.state.types.resolve(t))
            else {
                panic!("Type checking guarantees that `None` has an Optional type");
            };

            return (self.wrap_none(&inner, input.id()), vec![]);
        }

        // Reconstruct the expression based on its variant
        let (expr, mut stmts) = match input {
            Expression::Intrinsic(e) => self.reconstruct_intrinsic(*e, additional),
            Expression::Async(e) => self.reconstruct_async(e, additional),
            Expression::Array(e) => self.reconstruct_array(e, additional),
            Expression::ArrayAccess(e) => self.reconstruct_array_access(*e, additional),
            Expression::Binary(e) => self.reconstruct_binary(*e, additional),
            Expression::Call(e) => self.reconstruct_call(*e, additional),
            Expression::DynamicOp(e) => self.reconstruct_dynamic_op(*e, additional),
            Expression::Cast(e) => self.reconstruct_cast(*e, additional),
            Expression::Composite(e) => self.reconstruct_composite_init(e, additional),
            Expression::Err(e) => self.reconstruct_err(e, additional),
            Expression::Path(e) => self.reconstruct_path(e, additional),
            Expression::Literal(e) => self.reconstruct_literal(e, additional),
            Expression::MemberAccess(e) => self.reconstruct_member_access(*e, additional),
            Expression::Repeat(e) => self.reconstruct_repeat(*e, additional),
            Expression::Ternary(e) => self.reconstruct_ternary(*e, additional),
            Expression::Tuple(e) => self.reconstruct_tuple(e, additional),
            Expression::TupleAccess(e) => self.reconstruct_tuple_access(*e, additional),
            Expression::Unary(e) => self.reconstruct_unary(*e, additional),
            Expression::Unit(e) => self.reconstruct_unit(e, additional),
        };

        // Optionally wrap in an optional if expected type is `Optional<T>` (or a lowered optional
        // wrapper struct), or coerce between lowered optional wrapper structs owned by different
        // compilation units.
        if let Some(expected_unlowered) = additional {
            let actual_expr_type =
                self.state.types.resolve(self.state.type_table.get(&expr.id()).expect(
                    "Type table must contain type for this expression ID; IDs are not modified during lowering",
                ));

            let expected_inner_opt = match expected_unlowered {
                TypeKind::Optional(OptionalType { inner }) => Some((None, inner.as_ref().clone())),
                TypeKind::Composite(comp) => {
                    let loc = comp.path.expect_global_location();
                    self.optional_wrapper_val_ty(loc).cloned().map(|val_ty| {
                        let target_program = loc.program;
                        let target_module =
                            if loc.path.len() > 1 { loc.path[..loc.path.len() - 1].to_vec() } else { vec![] };
                        (Some((target_program, target_module)), val_ty)
                    })
                }
                _ => None,
            };

            if let Some((target_scope, inner)) = expected_inner_opt {
                let unlowered_inner = self.unlower_optional_type(&inner);
                if actual_expr_type.can_coerce_to(&unlowered_inner) {
                    let wrapped = match target_scope {
                        Some((target_program, target_module)) => {
                            self.in_unit_scope(target_program, &target_module, |slf| {
                                slf.wrap_optional_value(expr, inner.clone())
                            })
                        }
                        None => self.wrap_optional_value(expr, inner.clone()),
                    };
                    return (wrapped, stmts);
                }
            }

            let expected_lowered = match &expected_unlowered {
                TypeKind::Optional(OptionalType { inner }) => {
                    let lowered_inner = self.reconstruct_type((**inner).clone()).0;
                    let struct_name = crate::make_optional_struct_symbol(&lowered_inner);
                    let loc = Location::new(self.program, vec![struct_name]);
                    if self.composites.contains_key(&loc) {
                        TypeKind::Composite(CompositeType {
                            path: Path::from(Identifier::new(struct_name, self.state.node_builder.next_id()))
                                .to_global(loc),
                            const_arguments: vec![],
                        })
                    } else {
                        self.reconstruct_type(expected_unlowered.clone()).0
                    }
                }
                _ => self.reconstruct_type(expected_unlowered.clone()).0,
            };
            let expr = self.coerce_expression_to_type(expr, &actual_expr_type, &expected_lowered, &mut stmts);
            return (expr, stmts);
        }

        (expr, stmts)
    }

    fn reconstruct_array_access(
        &mut self,
        mut input: ArrayAccess,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let (array, mut stmts_array) = self.reconstruct_expression(input.array, &None);
        let (index, mut stmts_index) = self.reconstruct_expression(input.index, &None);

        if let Some(TypeKind::Array(array_ty)) =
            self.state.type_table.get(&array.id()).map(|t| self.state.types.resolve(t))
        {
            let elem_ty_id = self.state.types.intern(&array_ty.element_type);
            self.state.type_table.insert(input.id, elem_ty_id);
        }

        input.array = array;
        input.index = index;

        // Merge side effects
        stmts_array.append(&mut stmts_index);

        (input.into(), stmts_array)
    }

    fn reconstruct_intrinsic(
        &mut self,
        mut input: IntrinsicExpression,
        _additional: &Option<TypeKind>,
    ) -> (Expression, Self::AdditionalOutput) {
        match Intrinsic::from_symbol(input.name, &input.type_parameters) {
            Some(Intrinsic::OptionalUnwrap) => {
                let [optional_expr] = &input.arguments[..] else {
                    panic!("guaranteed by type checking");
                };

                // Capture the inner `T` before reconstructing the receiver, handling both
                // unlowered `Optional<T>` and already-lowered optional wrapper structs.
                let inner = self.extract_optional_inner_ty(optional_expr.id());

                let (reconstructed_optional_expr, mut stmts) =
                    self.reconstruct_expression(optional_expr.clone(), &None);

                // Bind the receiver so `.is_some` and `.val` don't duplicate its subtree.
                let (bind_stmt, receiver) = self.bind_optional_receiver(reconstructed_optional_expr);
                stmts.push(bind_stmt);

                // Access `.val` and `.is_some` from the bound receiver.
                let val_access = MemberAccess {
                    inner: receiver.clone(),
                    name: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                };
                let inner_ty = self.state.types.intern(&inner);
                self.state.type_table.insert(val_access.id(), inner_ty);

                let is_some_access = MemberAccess {
                    inner: receiver,
                    name: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                };
                self.state.type_table.insert(is_some_access.id(), Type::BOOLEAN);

                // Create assertion: ensure `is_some` is `true`.
                let assert_stmt = AssertStatement {
                    variant: AssertVariant::Assert(is_some_access.into()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                };

                // Combine all statements.
                stmts.push(assert_stmt.into());

                (val_access.into(), stmts)
            }
            Some(Intrinsic::OptionalUnwrapOr) => {
                let [optional_expr, default_expr] = &input.arguments[..] else {
                    panic!("unwrap_or must have 2 arguments: optional and default");
                };

                // Capture the inner `T` before reconstructing the receiver, handling both
                // unlowered `Optional<T>` and already-lowered optional wrapper structs.
                let expected_inner_type = self.extract_optional_inner_ty(optional_expr.id());

                let (reconstructed_optional_expr, mut stmts1) =
                    self.reconstruct_expression(optional_expr.clone(), &None);

                let (reconstructed_fallback_expr, stmts2) =
                    self.reconstruct_expression(default_expr.clone(), &Some(expected_inner_type.clone()));

                // Bind the receiver so `.is_some` and `.val` don't duplicate its subtree.
                let (bind_stmt, receiver) = self.bind_optional_receiver(reconstructed_optional_expr);

                // Access `.val` and `.is_some` from the bound receiver.
                let val_access = MemberAccess {
                    inner: receiver.clone(),
                    name: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                };
                let inner_ty = self.state.types.intern(&expected_inner_type);
                self.state.type_table.insert(val_access.id(), inner_ty);

                let is_some_access = MemberAccess {
                    inner: receiver,
                    name: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                };
                self.state.type_table.insert(is_some_access.id(), Type::BOOLEAN);

                // s.is_some ? s.val : fallback
                let ternary_expr = TernaryExpression {
                    condition: is_some_access.into(),
                    if_true: val_access.into(),
                    if_false: reconstructed_fallback_expr,
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                };
                self.state.type_table.insert(ternary_expr.id(), inner_ty);

                stmts1.extend(stmts2);
                stmts1.push(bind_stmt);
                (ternary_expr.into(), stmts1)
            }
            _ => {
                input.type_parameters =
                    input.type_parameters.into_iter().map(|(ty, span)| (self.reconstruct_type(ty).0, span)).collect();
                input.input_types = input
                    .input_types
                    .into_iter()
                    .map(|(mode, ty, span)| (mode, self.reconstruct_type(ty).0, span))
                    .collect();
                input.return_types = input
                    .return_types
                    .into_iter()
                    .map(|(mode, ty, span)| (mode, self.reconstruct_type(ty).0, span))
                    .collect();
                let statements: Vec<_> = input
                    .arguments
                    .iter_mut()
                    .flat_map(|arg| {
                        let (expr, stmts) = self.reconstruct_expression(std::mem::take(arg), &None);
                        *arg = expr;
                        stmts
                    })
                    .collect();

                (input.into(), statements)
            }
        }
    }

    fn reconstruct_member_access(
        &mut self,
        mut input: MemberAccess,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let (inner, stmts_inner) = self.reconstruct_expression(input.inner, &None);

        if let Some(TypeKind::Composite(comp)) =
            self.state.type_table.get(&inner.id()).map(|t| self.state.types.resolve(t))
        {
            let loc = comp.path.expect_global_location();
            if let Some(member_ty) = self
                .composites
                .get(loc)
                .and_then(|c| c.members.iter().find(|m| m.identifier.name == input.name.name))
                .map(|m| m.type_.kind().clone())
            {
                let member_ty_id = self.state.types.intern(&member_ty);
                self.state.type_table.insert(input.id, member_ty_id);
            }
        }

        input.inner = inner;

        (input.into(), stmts_inner)
    }

    fn reconstruct_repeat(
        &mut self,
        mut input: RepeatExpression,
        additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        // Derive expected element type from the type of the whole expression
        let expected_element_type = additional
            .clone()
            .or_else(|| self.state.type_table.get(&input.id).map(|t| self.state.types.resolve(t)))
            .and_then(|ty| match self.unwrap_optional_or_wrapper(ty) {
                TypeKind::Array(array_ty) => Some(*array_ty.element_type),
                _ => None,
            });

        // Use expected type (if available) for `expr`
        let (expr, mut stmts_expr) = self.reconstruct_expression(input.expr, &expected_element_type);

        let (count, mut stmts_count) = self.reconstruct_expression(input.count, &None);

        input.expr = expr;
        input.count = count;

        stmts_expr.append(&mut stmts_count);

        (input.into(), stmts_expr)
    }

    fn reconstruct_tuple_access(
        &mut self,
        mut input: TupleAccess,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let (tuple, stmts) = self.reconstruct_expression(input.tuple, &None);

        if let Some(TypeKind::Tuple(tuple_ty)) =
            self.state.type_table.get(&tuple.id()).map(|t| self.state.types.resolve(t))
            && let Some(elem_ty) = tuple_ty.elements().get(input.index.value())
        {
            let elem_ty_id = self.state.types.intern(elem_ty);
            self.state.type_table.insert(input.id, elem_ty_id);
        }

        input.tuple = tuple;

        (input.into(), stmts)
    }

    fn reconstruct_array(
        &mut self,
        mut input: ArrayExpression,
        additional: &Option<TypeKind>,
    ) -> (Expression, Self::AdditionalOutput) {
        let expected_element_type = additional
            .clone()
            .or_else(|| self.state.type_table.get(&input.id).map(|t| self.state.types.resolve(t)))
            .and_then(|ty| match self.unwrap_optional_or_wrapper(ty) {
                TypeKind::Array(array_ty) => Some(*array_ty.element_type),
                _ => None,
            })
            .expect("guaranteed by type checking");

        let mut all_stmts = Vec::new();
        let mut new_elements = Vec::with_capacity(input.elements.len());

        for element in input.elements.into_iter() {
            let (expr, mut stmts) = self.reconstruct_expression(element, &Some(expected_element_type.clone()));
            all_stmts.append(&mut stmts);
            new_elements.push(expr);
        }

        input.elements = new_elements;

        (input.into(), all_stmts)
    }

    fn reconstruct_binary(
        &mut self,
        mut input: BinaryExpression,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let (left, mut stmts_left) = self.reconstruct_expression(input.left, &None);
        let right_expected = if matches!(input.op, BinaryOperation::Eq | BinaryOperation::Neq) {
            self.state
                .type_table
                .get(&left.id())
                .map(|t| self.state.types.resolve(t))
                .filter(|ty| matches!(ty, TypeKind::Composite(_) | TypeKind::Array(_) | TypeKind::Tuple(_)))
        } else {
            None
        };
        let (right, mut stmts_right) = self.reconstruct_expression(input.right, &right_expected);

        input.left = left;
        input.right = right;

        // Merge side effects
        stmts_left.append(&mut stmts_right);

        (input.into(), stmts_left)
    }

    fn reconstruct_call(
        &mut self,
        mut input: CallExpression,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let callee_location = input.function.expect_global_location();
        let callee_program = callee_location.program;
        let callee_module =
            if callee_location.path.len() > 1 { &callee_location.path[..callee_location.path.len() - 1] } else { &[] };
        let func_symbol = self
            .state
            .symbol_table
            .lookup_function(self.program, callee_location)
            .expect("The symbol table creator should already have visited all functions.")
            .clone();

        let mut all_stmts = Vec::new();

        // Reconstruct const arguments with expected types lowered in the callee's unit
        let mut const_arguments = Vec::with_capacity(input.const_arguments.len());
        for (arg, param) in input.const_arguments.into_iter().zip(func_symbol.function.const_parameters.iter()) {
            let expected_type = Some(self.in_unit_scope(callee_program, callee_module, |slf| {
                slf.reconstruct_type(param.type_.kind().clone()).0
            }));
            let (expr, mut stmts) = self.reconstruct_expression(arg, &expected_type);
            all_stmts.append(&mut stmts);
            const_arguments.push(expr);
        }

        // Reconstruct normal arguments with expected types lowered in the callee's unit
        let mut arguments = Vec::with_capacity(input.arguments.len());
        for (arg, param) in input.arguments.into_iter().zip(func_symbol.function.input.iter()) {
            let expected_type = Some(self.in_unit_scope(callee_program, callee_module, |slf| {
                slf.reconstruct_type(param.type_.kind().clone()).0
            }));
            let (expr, mut stmts) = self.reconstruct_expression(arg, &expected_type);
            all_stmts.append(&mut stmts);
            arguments.push(expr);
        }

        input.const_arguments = const_arguments;
        input.arguments = arguments;

        if let TypeKind::Optional(opt) = func_symbol.function.output_type {
            let lowered_output = self.in_unit_scope(callee_program, callee_module, |slf| {
                slf.reconstruct_type(TypeKind::Optional(opt.clone())).0
            });
            let lowered_output_id = self.state.types.intern(&lowered_output);
            self.state.type_table.insert(input.id, lowered_output_id);
        }

        (input.into(), all_stmts)
    }

    fn reconstruct_dynamic_op(
        &mut self,
        mut input: DynamicOpExpression,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        // Keep the statements that lowering the operands emits (for example the temporaries
        // behind `unwrap_or`), since the expression that uses them is kept.
        let mut all_stmts = Vec::new();

        let (target_program, mut stmts) = self.reconstruct_expression(input.target_program, &None);
        all_stmts.append(&mut stmts);
        input.target_program = target_program;

        input.network = input.network.map(|network| {
            let (network, mut stmts) = self.reconstruct_expression(network, &None);
            all_stmts.append(&mut stmts);
            network
        });

        if let DynamicOpKind::Call { arguments, .. } | DynamicOpKind::Op { arguments, .. } = &mut input.kind {
            for arg in arguments.iter_mut() {
                let (expr, mut stmts) = self.reconstruct_expression(std::mem::take(arg), &None);
                all_stmts.append(&mut stmts);
                *arg = expr;
            }
        }

        input.interface = self.reconstruct_type(input.interface).0;

        (input.into(), all_stmts)
    }

    fn reconstruct_cast(
        &mut self,
        mut input: CastExpression,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let (expr, stmts) = self.reconstruct_expression(input.expression, &None);

        input.expression = expr;
        input.type_ = self.reconstruct_type_node(input.type_).0;

        (input.into(), stmts)
    }

    fn reconstruct_composite_init(
        &mut self,
        mut input: CompositeExpression,
        additional: &Option<TypeKind>,
    ) -> (Expression, Self::AdditionalOutput) {
        let (const_parameters, member_types, expected_composite_ty): (
            Vec<TypeKind>,
            IndexMap<Symbol, TypeKind>,
            TypeKind,
        ) = {
            let ty = additional
                .clone()
                .or_else(|| self.state.type_table.get(&input.id).map(|t| self.state.types.resolve(t)))
                .expect("type checked");

            if let TypeKind::Composite(composite) = self.unwrap_optional_or_wrapper(ty) {
                let composite_location = composite.path.expect_global_location();
                let composite_program = composite_location.program;
                let composite_module = if composite_location.path.len() > 1 {
                    &composite_location.path[..composite_location.path.len() - 1]
                } else {
                    &[]
                };
                let composite_def = self
                    .state
                    .symbol_table
                    .lookup_record(self.program, composite_location)
                    .or_else(|| self.state.symbol_table.lookup_struct(self.program, composite_location))
                    .or_else(|| self.composites.get(composite_location))
                    .expect("guaranteed by type checking")
                    .clone();

                let const_parameters = self.in_unit_scope(composite_program, composite_module, |slf| {
                    composite_def
                        .const_parameters
                        .iter()
                        .map(|param| slf.reconstruct_type(param.type_.kind().clone()).0)
                        .collect()
                });
                let member_types = self.in_unit_scope(composite_program, composite_module, |slf| {
                    composite_def
                        .members
                        .iter()
                        .map(|member| (member.identifier.name, slf.reconstruct_type(member.type_.kind().clone()).0))
                        .collect()
                });

                (const_parameters, member_types, TypeKind::Composite(composite))
            } else {
                panic!("expected TypeKind::Composite")
            }
        };

        // Reconstruct const arguments with expected types
        let (const_arguments, mut const_arg_stmts): (Vec<_>, Vec<_>) = input
            .const_arguments
            .into_iter()
            .zip(const_parameters.iter())
            .map(|(arg, ty)| self.reconstruct_expression(arg, &Some(ty.clone())))
            .unzip();

        // Reconstruct members
        let (members, mut member_stmts): (Vec<_>, Vec<_>) = input
            .members
            .into_iter()
            .map(|member| {
                let expected_type =
                    member_types.get(&member.identifier.name).expect("guaranteed by type checking").clone();

                let expression = member.expression.unwrap_or_else(|| Path::from(member.identifier).to_local().into());

                let (new_expr, stmts) = self.reconstruct_expression(expression, &Some(expected_type));

                (
                    CompositeFieldInitializer {
                        identifier: member.identifier,
                        expression: Some(new_expr),
                        span: member.span,
                        id: member.id,
                    },
                    stmts,
                )
            })
            .unzip();

        input.const_arguments = const_arguments;
        input.members = members;

        // Reconstruct the struct update base, if any.
        let base_stmts = match input.base.take() {
            Some(base) => {
                let (expr, stmts) = self.reconstruct_expression(*base, &Some(expected_composite_ty));
                input.base = Some(Box::new(expr));
                stmts
            }
            None => Vec::new(),
        };

        // Merge all side effect statements
        const_arg_stmts.append(&mut member_stmts);
        let mut all_stmts: Vec<_> = const_arg_stmts.into_iter().flatten().collect();
        all_stmts.extend(base_stmts);

        (input.into(), all_stmts)
    }

    fn reconstruct_ternary(
        &mut self,
        mut input: TernaryExpression,
        additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let type_ = self.state.type_table.get(&input.id()).map(|t| self.state.types.resolve(t));
        let (condition, mut stmts_condition) = self.reconstruct_expression(input.condition, &None);
        let additional = if let Some(expected) = additional { Some(expected.clone()) } else { type_ };

        let (if_true, mut stmts_if_true) = self.reconstruct_expression(input.if_true, &additional);
        let (if_false, mut stmts_if_false) = self.reconstruct_expression(input.if_false, &additional);

        input.condition = condition;
        input.if_true = if_true;
        input.if_false = if_false;

        // Merge all side effects
        stmts_condition.append(&mut stmts_if_true);
        stmts_condition.append(&mut stmts_if_false);

        // Keep the type table in sync with the lowered branch types without mutating
        // `legacy_storage_options` for dynamic storage optionals that are immediately unwrapped.
        if let Some(branch_ty) = self.state.type_table.get(&input.if_true.id()) {
            self.state.type_table.insert(input.id, branch_ty);
        }

        (input.into(), stmts_condition)
    }

    fn reconstruct_tuple(
        &mut self,
        mut input: TupleExpression,
        additional: &Option<TypeKind>,
    ) -> (Expression, Self::AdditionalOutput) {
        // Determine the expected tuple element types
        let expected_types = additional
            .clone()
            .or_else(|| self.state.type_table.get(&input.id).map(|t| self.state.types.resolve(t)))
            .and_then(|ty| match self.unwrap_optional_or_wrapper(ty) {
                TypeKind::Tuple(tuple_ty) => Some(tuple_ty.elements.clone()),
                _ => None,
            })
            .expect("guaranteed by type checking");

        let mut all_stmts = Vec::new();
        let mut new_elements = Vec::with_capacity(input.elements.len());

        // Zip elements with expected types and reconstruct with expected type
        for (element, expected_ty) in input.elements.into_iter().zip(expected_types) {
            let (expr, mut stmts) = self.reconstruct_expression(element, &Some(expected_ty));
            all_stmts.append(&mut stmts);
            new_elements.push(expr);
        }

        input.elements = new_elements;

        (input.into(), all_stmts)
    }

    fn reconstruct_unary(
        &mut self,
        mut input: UnaryExpression,
        _additional: &Self::AdditionalInput,
    ) -> (Expression, Self::AdditionalOutput) {
        let (receiver, stmts) = self.reconstruct_expression(input.receiver, &None);

        input.receiver = receiver;

        (input.into(), stmts)
    }

    /* Statements */
    fn reconstruct_assert(&mut self, mut input: AssertStatement) -> (Statement, Self::AdditionalOutput) {
        let mut all_stmts = Vec::new();

        input.variant =
            match input.variant {
                AssertVariant::Assert(expr) => {
                    let (expr, mut stmts) = self.reconstruct_expression(expr, &None);
                    all_stmts.append(&mut stmts);
                    AssertVariant::Assert(expr)
                }
                AssertVariant::AssertEq(left, right) => {
                    let (left, mut stmts_left) = self.reconstruct_expression(left, &None);
                    let right_expected =
                        self.state.type_table.get(&left.id()).map(|t| self.state.types.resolve(t)).filter(|ty| {
                            matches!(ty, TypeKind::Composite(_) | TypeKind::Array(_) | TypeKind::Tuple(_))
                        });
                    let (right, mut stmts_right) = self.reconstruct_expression(right, &right_expected);
                    all_stmts.append(&mut stmts_left);
                    all_stmts.append(&mut stmts_right);
                    AssertVariant::AssertEq(left, right)
                }
                AssertVariant::AssertNeq(left, right) => {
                    let (left, mut stmts_left) = self.reconstruct_expression(left, &None);
                    let right_expected =
                        self.state.type_table.get(&left.id()).map(|t| self.state.types.resolve(t)).filter(|ty| {
                            matches!(ty, TypeKind::Composite(_) | TypeKind::Array(_) | TypeKind::Tuple(_))
                        });
                    let (right, mut stmts_right) = self.reconstruct_expression(right, &right_expected);
                    all_stmts.append(&mut stmts_left);
                    all_stmts.append(&mut stmts_right);
                    AssertVariant::AssertNeq(left, right)
                }
            };

        (input.into(), all_stmts)
    }

    fn reconstruct_assign(&mut self, input: AssignStatement) -> (Statement, Self::AdditionalOutput) {
        let expected_ty = self.state.types.resolve(self.state.type_table.get(&input.place.id()).expect("type checked"));

        let (new_place, place_stmts) = self.reconstruct_expression(input.place, &None);
        let (new_value, value_stmts) = self.reconstruct_expression(input.value, &Some(expected_ty));

        (AssignStatement { place: new_place, value: new_value, ..input }.into(), [place_stmts, value_stmts].concat())
    }

    fn reconstruct_conditional(&mut self, mut input: ConditionalStatement) -> (Statement, Self::AdditionalOutput) {
        let (condition, mut stmts_condition) = self.reconstruct_expression(input.condition, &None);
        let (then_block, mut stmts_then) = self.reconstruct_block(input.then);
        stmts_condition.append(&mut stmts_then);

        let otherwise = match input.otherwise {
            Some(otherwise_stmt) => {
                let (stmt, mut stmts_otherwise) = self.reconstruct_statement(*otherwise_stmt);
                if stmts_otherwise.is_empty() {
                    Some(Box::new(stmt))
                } else {
                    // Else-if condition prologues must not run unless the outer else branch is taken.
                    let span = stmts_otherwise[0].span() + stmt.span();
                    stmts_otherwise.push(stmt);
                    Some(Box::new(
                        Block { statements: stmts_otherwise, span, id: self.state.node_builder.next_id() }.into(),
                    ))
                }
            }
            None => None,
        };

        input.condition = condition;
        input.then = then_block;
        input.otherwise = otherwise;

        (input.into(), stmts_condition)
    }

    fn reconstruct_const(&mut self, mut input: ConstDeclaration) -> (Statement, Self::AdditionalOutput) {
        let (type_, mut stmts_type) = self.reconstruct_type_node(input.type_.clone());
        let (value, mut stmts_value) = self.reconstruct_expression(input.value, &Some(input.type_.kind().clone()));

        input.type_ = type_;
        input.value = value;

        stmts_type.append(&mut stmts_value);

        (input.into(), stmts_type)
    }

    fn reconstruct_block(&mut self, mut block: Block) -> (Block, Self::AdditionalOutput) {
        let mut statements = Vec::with_capacity(block.statements.len());

        for statement in block.statements {
            let (reconstructed_statement, mut additional_stmts) = self.reconstruct_statement(statement);
            statements.append(&mut additional_stmts);
            statements.push(reconstructed_statement);
        }

        block.statements = statements;

        (block, Default::default())
    }

    fn reconstruct_definition(&mut self, mut input: DefinitionStatement) -> (Statement, Self::AdditionalOutput) {
        // Use the explicitly provided type if available, otherwise fall back to the type table
        // Note that we have to consult the type annotation first to handle cases like `let x: u32? = 1`
        // where the type annotation is a `u32?` while the RHS is a `u32`.
        let expected_ty = input
            .type_
            .clone()
            .map(|t| t.into_parts().0)
            .or_else(|| self.state.type_table.get(&input.value.id()).map(|t| self.state.types.resolve(t)))
            .expect("guaranteed by type checking");

        let (new_value, additional_stmts) = self.reconstruct_expression(input.value, &Some(expected_ty));

        input.type_ = input.type_.map(|ty| self.reconstruct_type_node(ty).0);
        input.value = new_value;

        (input.into(), additional_stmts)
    }

    fn reconstruct_expression_statement(
        &mut self,
        mut input: ExpressionStatement,
    ) -> (Statement, Self::AdditionalOutput) {
        let (expression, stmts) = self.reconstruct_expression(input.expression, &None);

        input.expression = expression;

        (input.into(), stmts)
    }

    fn reconstruct_iteration(&mut self, mut input: IterationStatement) -> (Statement, Self::AdditionalOutput) {
        let mut all_stmts = Vec::new();

        let type_ = match input.type_ {
            Some(ty) => {
                let (new_ty, mut stmts_ty) = self.reconstruct_type_node(ty);
                all_stmts.append(&mut stmts_ty);
                Some(new_ty)
            }
            None => None,
        };

        let (start, mut stmts_start) = self.reconstruct_expression(input.start, &None);
        let (stop, mut stmts_stop) = self.reconstruct_expression(input.stop, &None);
        let (block, mut stmts_block) = self.reconstruct_block(input.block);

        all_stmts.append(&mut stmts_start);
        all_stmts.append(&mut stmts_stop);
        all_stmts.append(&mut stmts_block);

        input.type_ = type_;
        input.start = start;
        input.stop = stop;
        input.block = block;

        (input.into(), all_stmts)
    }

    fn reconstruct_return(&mut self, mut input: ReturnStatement) -> (Statement, Self::AdditionalOutput) {
        let caller_name = self.function.expect("`self.function` is set every time a function is visited.");
        let caller_path = self.module.iter().cloned().chain(std::iter::once(caller_name)).collect::<Vec<Symbol>>();

        let func_symbol = self
            .state
            .symbol_table
            .lookup_function(self.program, &Location::new(self.program, caller_path))
            .expect("The symbol table creator should already have visited all functions.");

        let return_type = func_symbol.function.output_type.clone();

        let (expression, statements) = self.reconstruct_expression(input.expression, &Some(return_type));
        input.expression = expression;

        (input.into(), statements)
    }
}
