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

use crate::CompilerState;

use leo_ast::*;
use leo_span::{Span, Symbol};

use indexmap::IndexMap;

pub struct OptionLoweringVisitor<'a> {
    pub state: &'a mut CompilerState,
    // The name of the current program scope
    pub program: Symbol,
    // The path to the current module. This should be an empty vector for the root.
    pub module: Vec<Symbol>,
    // The name of the current function, if we're inside one.
    pub function: Option<Symbol>,
    // All composites visible to this pass, keyed by owning unit and path. Holds user-defined
    // composites (registered during phase 1) and generated Optional wrapper structs (inserted on
    // demand by `insert_optional_wrapper_struct`, always at path length 1).
    pub composites: IndexMap<Location, Composite>,
}

impl OptionLoweringVisitor<'_> {
    /// Enter module scope with path `module`, execute `func`, and then return to the parent module.
    pub fn in_module_scope<T>(&mut self, module: &[Symbol], func: impl FnOnce(&mut Self) -> T) -> T {
        let parent_module = self.module.clone();
        self.module = module.to_vec();
        let result = func(self);
        self.module = parent_module;
        result
    }

    /// Temporarily switch the active unit (`program` and `module`), execute `func`, and restore both.
    pub fn in_unit_scope<T>(&mut self, program: Symbol, module: &[Symbol], func: impl FnOnce(&mut Self) -> T) -> T {
        let prev_program = self.program;
        let prev_module = std::mem::take(&mut self.module);
        self.program = program;
        self.module = module.to_vec();
        let result = func(self);
        self.program = prev_program;
        self.module = prev_module;
        result
    }

    /// Wraps an expression of a given type in an `Optional<T>`-like struct representing `Some(value)`.
    ///
    /// This function creates a struct expression that encodes an optional value with `is_some = true`
    /// and the provided expression as the `val` field. It also ensures that the type is fully
    /// reconstructed, which guarantees that all necessary struct definitions are available and registered.
    ///
    /// # Parameters
    /// - `expr`: The expression to wrap as the value of the optional.
    /// - `ty`: The type of the expression.
    ///
    /// # Returns
    /// - An `Expression` representing the constructed `Optional<T>` struct instance.
    pub fn wrap_optional_value(&mut self, expr: Expression, ty: TypeKind) -> Expression {
        let is_some_expr = Expression::Literal(Literal {
            span: Span::default(),
            id: self.state.node_builder.next_id(),
            variant: LiteralVariant::Boolean(true),
        });

        // Fully lower the type before proceeding. This also ensures that all required structs
        // are actually registered.
        let lowered_inner_type = self.reconstruct_type(ty).0;

        // Create or get an optional wrapper struct for `lowered_inner_type`
        let struct_name = self.insert_optional_wrapper_struct(&lowered_inner_type, Some(expr.id()));

        let wrapper_path = Path::from(Identifier::new(struct_name, self.state.node_builder.next_id()))
            .to_global(Location::new(self.program, vec![struct_name]));
        let wrapper_ty_id = self
            .state
            .types
            .intern(&TypeKind::Composite(CompositeType { path: wrapper_path.clone(), const_arguments: vec![] }));

        let struct_expr = CompositeExpression {
            path: wrapper_path,
            const_arguments: vec![],
            members: vec![
                CompositeFieldInitializer {
                    identifier: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
                    expression: Some(is_some_expr),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                },
                CompositeFieldInitializer {
                    identifier: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                    expression: Some(expr),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                },
            ],
            base: None,
            span: Span::default(),
            id: self.state.node_builder.next_id(),
        };
        self.state.type_table.insert(struct_expr.id, wrapper_ty_id);

        struct_expr.into()
    }

    /// Constructs an `Optional<T>`-like struct representing `None` for a given inner type.
    ///
    /// The returned struct expression sets `is_some = false`, and provides a zero value for the `val`
    /// field, where "zero" is defined according to the type:
    /// numeric types use literal zero, structs are recursively zero-initialized, etc.
    ///
    /// This function assumes that all required struct types are already reconstructed and registered.
    ///
    /// # Parameters
    /// - `inner_ty`: The type `T` inside the `Optional<T>`.
    ///
    /// # Returns
    /// - An `Expression` representing the constructed `Optional<T>` struct instance with `None`.
    pub fn wrap_none(&mut self, inner_ty: &TypeKind, source: NodeID) -> Expression {
        let is_some_expr = Expression::Literal(Literal {
            span: Span::default(),
            id: self.state.node_builder.next_id(),
            variant: LiteralVariant::Boolean(false),
        });

        // Fully lower the type before proceeding. This also ensures that all required composites
        // are actually registered.
        let lowered_inner_type = self.reconstruct_type(inner_ty.clone()).0;

        // Even though the `val` field of the struct will not be used as long as `is_some` is
        // `false`, we still have to set it to something. We choose "zero", whatever "zero" means
        // for each type.

        // The symbol table is not updated during this pass, so resolve composite members through
        // the pass-local registry populated by phase 1.
        let composites = &self.composites;
        let struct_lookup = |loc: &Location| {
            composites
                .get(loc)
                .unwrap_or_else(|| {
                    panic!(
                        "no composite registered for {loc:?}; phase-1 collect_composites_* must register every referenced composite"
                    )
                })
                .members
                .iter()
                .map(|mem| (mem.identifier.name, mem.type_.kind().clone()))
                .collect()
        };

        let zero_val_expr =
            Expression::zero(&lowered_inner_type, Span::default(), &self.state.node_builder, &struct_lookup)
                .expect("this must work if type checking was successful");

        // Create or get an optional wrapper struct for `lowered_inner_type`
        let struct_name = self.insert_optional_wrapper_struct(&lowered_inner_type, Some(source));

        let wrapper_path = Path::from(Identifier::new(struct_name, self.state.node_builder.next_id()))
            .to_global(Location::new(self.program, vec![struct_name]));
        let wrapper_ty_id = self
            .state
            .types
            .intern(&TypeKind::Composite(CompositeType { path: wrapper_path.clone(), const_arguments: vec![] }));

        let struct_expr = CompositeExpression {
            path: wrapper_path,
            const_arguments: vec![],
            members: vec![
                CompositeFieldInitializer {
                    identifier: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
                    expression: Some(is_some_expr.clone()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                },
                CompositeFieldInitializer {
                    identifier: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                    expression: Some(zero_val_expr.clone()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                },
            ],
            base: None,
            span: Span::default(),
            id: self.state.node_builder.next_id(),
        };
        self.state.type_table.insert(struct_expr.id, wrapper_ty_id);

        struct_expr.into()
    }

    /// Binds `expr` to a fresh temporary and returns both the `let` statement and a
    /// `Path` expression that references the temporary.
    pub fn bind_optional_receiver(&mut self, expr: Expression) -> (Statement, Expression) {
        let name = self.state.assigner.unique_symbol("$opt", "$");
        let ident = Identifier::new(name, self.state.node_builder.next_id());
        let stmt = self.state.assigner.simple_definition(ident, expr, self.state.node_builder.next_id());
        (stmt, Path::from(ident).to_local().into())
    }

    /// Inserts (or reuses) a compiler-generated struct representing `Optional<T>`.
    ///
    /// The struct has two fields:
    /// - `is_some: bool` — indicates whether the value is present.
    /// - `val: T` — the wrapped value.
    ///
    /// If the struct for this type already exists, it’s reused; otherwise, a new one is created.
    /// Returns the `Symbol` for the struct name.
    pub fn insert_optional_wrapper_struct(&mut self, ty: &TypeKind, source: Option<NodeID>) -> Symbol {
        let struct_name = crate::make_optional_struct_symbol(ty);
        let location = Location::new(self.program, vec![struct_name]);
        if let Some((_, _, _, used_independently)) = self.state.legacy_storage_options.get_mut(&location)
            && source.is_none_or(|id| !self.state.dynamic_storage_values.contains(&id))
        {
            *used_independently = true;
        }

        self.composites.entry(location).or_insert_with(|| Composite {
            is_exported: None,
            identifier: Identifier::new(struct_name, self.state.node_builder.next_id()),
            const_parameters: vec![], // this is not a generic struct
            members: vec![
                Member {
                    mode: Mode::None,
                    identifier: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
                    type_: TypeNode::new(&self.state.types, TypeKind::Boolean, Span::default()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                },
                Member {
                    mode: Mode::None,
                    identifier: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                    type_: TypeNode::new(&self.state.types, ty.clone(), Span::default()),
                    span: Span::default(),
                    id: self.state.node_builder.next_id(),
                },
            ],
            is_record: false,
            span: Span::default(),
            id: self.state.node_builder.next_id(),
        });

        struct_name
    }

    /// Returns `true` if `loc` refers to a compiler-generated `Optional<T>` wrapper struct.
    pub fn is_optional_wrapper_location(&self, loc: &Location) -> bool {
        loc.path.len() == 1
            && loc.path[0].to_string().ends_with('?')
            && self.composites.get(loc).is_some_and(|c| {
                c.members.len() == 2
                    && c.members[0].identifier.name == Symbol::intern("is_some")
                    && c.members[1].identifier.name == Symbol::intern("val")
            })
    }

    /// If `loc` is a compiler-generated `Optional<T>` wrapper struct, returns its lowered `val` field type.
    pub fn optional_wrapper_val_ty(&self, loc: &Location) -> Option<&TypeKind> {
        if !self.is_optional_wrapper_location(loc) {
            return None;
        }
        self.composites.get(loc).map(|c| c.members[1].type_.kind())
    }

    /// Returns `true` when `actual` and `expected` are lowered types that differ only in which
    /// compilation unit owns their `Optional<T>` wrapper structs.
    pub fn needs_optional_coercion(&self, actual: &TypeKind, expected: &TypeKind) -> bool {
        if actual.types_equivalent(expected) {
            return false;
        }
        self.types_match_ignoring_optional_owner(actual, expected)
    }

    /// Extracts the inner `T` from a `TypeKind::Optional(T)` or a lowered optional wrapper struct.
    pub fn extract_optional_inner_ty(&self, expr_id: NodeID) -> TypeKind {
        let Some(ty) = self.state.type_table.get(&expr_id).map(|t| self.state.types.resolve(t)) else {
            panic!("guaranteed by type checking");
        };
        match ty {
            TypeKind::Optional(OptionalType { inner }) => *inner,
            TypeKind::Composite(comp) => {
                let loc = comp.path.expect_global_location();
                self.optional_wrapper_val_ty(loc).cloned().expect("guaranteed by type checking")
            }
            _ => panic!("guaranteed by type checking"),
        }
    }

    /// Reconstructs the unlowered `TypeKind::Optional` view of a lowered type (converting any
    /// optional wrapper struct back into `TypeKind::Optional`), so `can_coerce_to` can check
    /// implicit optional wrapping even when the target type was already lowered in another unit.
    pub fn unlower_optional_type(&self, ty: &TypeKind) -> TypeKind {
        match ty {
            TypeKind::Composite(comp) => {
                let loc = comp.path.expect_global_location();
                if let Some(val_ty) = self.optional_wrapper_val_ty(loc) {
                    return TypeKind::Optional(OptionalType { inner: Box::new(self.unlower_optional_type(val_ty)) });
                }
                ty.clone()
            }
            TypeKind::Array(arr) => TypeKind::Array(ArrayType {
                element_type: Box::new(self.unlower_optional_type(&arr.element_type)),
                length: arr.length.clone(),
            }),
            TypeKind::Tuple(tup) => TypeKind::Tuple(leo_ast::TupleType::new(
                tup.elements().iter().map(|e| self.unlower_optional_type(e)).collect(),
            )),
            _ => ty.clone(),
        }
    }

    /// Unwraps a single `TypeKind::Optional` or lowered optional wrapper struct around its inner type.
    pub fn unwrap_optional_or_wrapper(&self, ty: TypeKind) -> TypeKind {
        match ty {
            TypeKind::Optional(opt) => *opt.inner,
            TypeKind::Composite(ref comp) => {
                let loc = comp.path.expect_global_location();
                if let Some(val_ty) = self.optional_wrapper_val_ty(loc).cloned() {
                    match val_ty {
                        TypeKind::Optional(opt) => *opt.inner,
                        other => other,
                    }
                } else {
                    ty
                }
            }
            other => other,
        }
    }

    fn other_unit_has_optional_wrapper(&self, loc: &Location) -> bool {
        let Some(loc_val_ty) = self.optional_wrapper_val_ty(loc) else {
            return false;
        };
        self.composites.iter().any(|(other, comp)| {
            other != loc
                && other.path == loc.path
                && comp.members.len() == 2
                && comp.members[0].identifier.name == Symbol::intern("is_some")
                && comp.members[1].identifier.name == Symbol::intern("val")
                && comp.members[1].type_.kind().types_equivalent(loc_val_ty)
        })
    }

    fn types_match_ignoring_optional_owner(&self, actual: &TypeKind, expected: &TypeKind) -> bool {
        match (actual, expected) {
            (TypeKind::Composite(a), TypeKind::Composite(b)) => {
                let loc_a = a.path.expect_global_location();
                let loc_b = b.path.expect_global_location();
                if loc_a == loc_b {
                    return a.const_arguments.len() == b.const_arguments.len();
                }
                if let (Some(val_a), Some(val_b)) =
                    (self.optional_wrapper_val_ty(loc_a), self.optional_wrapper_val_ty(loc_b))
                {
                    return loc_a.path == loc_b.path && self.types_match_ignoring_optional_owner(val_a, val_b);
                }
                false
            }
            (TypeKind::Optional(opt), TypeKind::Composite(comp)) => {
                let loc = comp.path.expect_global_location();
                if loc.program == self.program && loc.path.len() == 1 && !self.other_unit_has_optional_wrapper(loc) {
                    return false;
                }
                self.optional_wrapper_val_ty(loc)
                    .is_some_and(|val_ty| self.types_match_ignoring_optional_owner(&opt.inner, val_ty))
            }
            (TypeKind::Optional(opt), other) => self.types_match_ignoring_optional_owner(&opt.inner, other),
            (TypeKind::Array(a), TypeKind::Array(b)) => {
                a.length.as_u32() == b.length.as_u32()
                    && self.types_match_ignoring_optional_owner(&a.element_type, &b.element_type)
            }
            (TypeKind::Tuple(a), TypeKind::Tuple(b)) => {
                a.elements().len() == b.elements().len()
                    && a.elements()
                        .iter()
                        .zip(b.elements())
                        .all(|(x, y)| self.types_match_ignoring_optional_owner(x, y))
            }
            (TypeKind::Future(a), TypeKind::Future(b)) => {
                a.location == b.location
                    && a.is_explicit == b.is_explicit
                    && a.inputs.len() == b.inputs.len()
                    && a.inputs.iter().zip(b.inputs.iter()).all(|(x, y)| self.types_match_ignoring_optional_owner(x, y))
            }
            _ => actual.types_equivalent(expected),
        }
    }

    /// Converts `expr` from `actual_ty` to `expected_ty` when both are lowered types that differ
    /// only in which compilation unit owns their `Optional<T>` wrapper structs.
    pub fn coerce_expression_to_type(
        &mut self,
        expr: Expression,
        actual_ty: &TypeKind,
        expected_ty: &TypeKind,
        stmts: &mut Vec<Statement>,
    ) -> Expression {
        // Never introduce intermediate bindings for `Future` values; `TypeChecking` requires
        // futures to be bound directly or returned directly.
        if matches!(actual_ty, TypeKind::Future(_)) || matches!(expected_ty, TypeKind::Future(_)) {
            return expr;
        }
        if !self.needs_optional_coercion(actual_ty, expected_ty) {
            return expr;
        }

        let span = expr.span();
        let (bind_stmt, receiver) = self.bind_optional_receiver(expr);
        stmts.push(bind_stmt);

        self.coerce_receiver(receiver, actual_ty, expected_ty, span)
    }

    fn coerce_receiver(
        &mut self,
        receiver: Expression,
        actual_ty: &TypeKind,
        expected_ty: &TypeKind,
        span: Span,
    ) -> Expression {
        match (actual_ty, expected_ty) {
            (TypeKind::Composite(act), TypeKind::Composite(exp)) => {
                let loc_a = act.path.expect_global_location();
                let loc_b = exp.path.expect_global_location();
                if loc_a != loc_b
                    && let (Some(val_a), Some(val_b)) =
                        (self.optional_wrapper_val_ty(loc_a).cloned(), self.optional_wrapper_val_ty(loc_b).cloned())
                {
                    return self.rebuild_optional_wrapper(receiver, exp, &val_a, &val_b, span);
                }
                receiver
            }
            (TypeKind::Optional(opt), TypeKind::Composite(exp)) => {
                let loc_b = exp.path.expect_global_location();
                if let Some(val_b) = self.optional_wrapper_val_ty(loc_b).cloned() {
                    return self.rebuild_optional_wrapper(receiver, exp, &opt.inner, &val_b, span);
                }
                receiver
            }
            (TypeKind::Optional(opt), other) => self.coerce_receiver(receiver, &opt.inner, other, span),
            (other, TypeKind::Composite(exp)) => {
                let loc_b = exp.path.expect_global_location();
                if let Some(val_b) = self.optional_wrapper_val_ty(loc_b).cloned() {
                    let coerced_val = self.coerce_receiver(receiver, other, &val_b, span);
                    let comp_id = self.state.node_builder.next_id();
                    let expected_ty_id = self.state.types.intern(&TypeKind::Composite(exp.clone()));
                    self.state.type_table.insert(comp_id, expected_ty_id);
                    let is_some: Expression =
                        Literal { span, id: self.state.node_builder.next_id(), variant: LiteralVariant::Boolean(true) }
                            .into();
                    return CompositeExpression {
                        path: exp.path.clone(),
                        const_arguments: exp.const_arguments.clone(),
                        members: vec![
                            CompositeFieldInitializer {
                                identifier: Identifier::new(
                                    Symbol::intern("is_some"),
                                    self.state.node_builder.next_id(),
                                ),
                                expression: Some(is_some),
                                span,
                                id: self.state.node_builder.next_id(),
                            },
                            CompositeFieldInitializer {
                                identifier: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                                expression: Some(coerced_val),
                                span,
                                id: self.state.node_builder.next_id(),
                            },
                        ],
                        base: None,
                        span,
                        id: comp_id,
                    }
                    .into();
                }
                receiver
            }
            (TypeKind::Array(act), TypeKind::Array(exp)) => {
                let len = act.length.as_u32().expect("array length should be concrete") as usize;
                let elem_actual_id = self.state.types.intern(&act.element_type);
                let mut elements = Vec::with_capacity(len);
                for i in 0..len {
                    let idx_id = self.state.node_builder.next_id();
                    self.state.type_table.insert(idx_id, Type::U32);
                    let idx = Literal::integer(IntegerType::U32, i.to_string(), span, idx_id).into();
                    let access_id = self.state.node_builder.next_id();
                    self.state.type_table.insert(access_id, elem_actual_id);
                    let elem_access = ArrayAccess { array: receiver.clone(), index: idx, span, id: access_id }.into();
                    elements.push(self.coerce_receiver(elem_access, &act.element_type, &exp.element_type, span));
                }
                let arr_id = self.state.node_builder.next_id();
                let expected_ty_id = self.state.types.intern(expected_ty);
                self.state.type_table.insert(arr_id, expected_ty_id);
                ArrayExpression { elements, span, id: arr_id }.into()
            }
            (TypeKind::Tuple(act), TypeKind::Tuple(exp)) => {
                let mut elements = Vec::with_capacity(act.elements().len());
                for (i, (a_elem, e_elem)) in act.elements().iter().zip(exp.elements()).enumerate() {
                    let access_id = self.state.node_builder.next_id();
                    let a_ty_id = self.state.types.intern(a_elem);
                    self.state.type_table.insert(access_id, a_ty_id);
                    let elem_access =
                        TupleAccess { tuple: receiver.clone(), index: NonNegativeNumber::from(i), span, id: access_id }
                            .into();
                    elements.push(self.coerce_receiver(elem_access, a_elem, e_elem, span));
                }
                let tup_id = self.state.node_builder.next_id();
                let expected_ty_id = self.state.types.intern(expected_ty);
                self.state.type_table.insert(tup_id, expected_ty_id);
                TupleExpression { elements, span, id: tup_id }.into()
            }
            _ => receiver,
        }
    }

    fn rebuild_optional_wrapper(
        &mut self,
        receiver: Expression,
        exp: &CompositeType,
        val_a: &TypeKind,
        val_b: &TypeKind,
        span: Span,
    ) -> Expression {
        let is_some_id = self.state.node_builder.next_id();
        self.state.type_table.insert(is_some_id, Type::BOOLEAN);
        let is_some_access = MemberAccess {
            inner: receiver.clone(),
            name: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
            span,
            id: is_some_id,
        }
        .into();

        let val_id = self.state.node_builder.next_id();
        let val_ty_id = self.state.types.intern(val_a);
        self.state.type_table.insert(val_id, val_ty_id);
        let val_access: Expression = MemberAccess {
            inner: receiver,
            name: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
            span,
            id: val_id,
        }
        .into();

        let coerced_val = self.coerce_receiver(val_access, val_a, val_b, span);

        let comp_id = self.state.node_builder.next_id();
        let expected_ty_id = self.state.types.intern(&TypeKind::Composite(exp.clone()));
        self.state.type_table.insert(comp_id, expected_ty_id);

        CompositeExpression {
            path: exp.path.clone(),
            const_arguments: exp.const_arguments.clone(),
            members: vec![
                CompositeFieldInitializer {
                    identifier: Identifier::new(Symbol::intern("is_some"), self.state.node_builder.next_id()),
                    expression: Some(is_some_access),
                    span,
                    id: self.state.node_builder.next_id(),
                },
                CompositeFieldInitializer {
                    identifier: Identifier::new(Symbol::intern("val"), self.state.node_builder.next_id()),
                    expression: Some(coerced_val),
                    span,
                    id: self.state.node_builder.next_id(),
                },
            ],
            base: None,
            span,
            id: comp_id,
        }
        .into()
    }
}
