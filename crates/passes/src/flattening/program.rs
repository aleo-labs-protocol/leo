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

use super::{FlatteningVisitor, ReturnGuard};

use leo_ast::{
    ArrayExpression, ArrayType, AssertStatement, AssertVariant, AstReconstructor, BinaryExpression, BinaryOperation,
    Block, CompositeExpression, CompositeFieldInitializer, ConditionalStatement, Constructor, DefinitionPlace,
    DefinitionStatement, Expression, Function, Identifier, Intrinsic, IntrinsicExpression, Library, Literal, Node as _,
    Path, ProgramScope, RepeatExpression, ReturnStatement, Statement, Type, TypeKind, UnaryExpression, UnaryOperation,
    UnitReconstructor, Variant,
};
use leo_span::{Span, Symbol};
use std::collections::HashMap;

impl UnitReconstructor for FlatteningVisitor<'_> {
    fn reconstruct_library(&mut self, input: Library) -> Library {
        let prev_program = self.program;
        self.program = input.name;
        let library = Library {
            name: input.name,
            modules: input.modules.into_iter().map(|(id, m)| (id, self.reconstruct_module(m))).collect(),
            consts: input.consts,
            structs: input.structs,
            functions: input.functions.into_iter().map(|(i, f)| (i, self.reconstruct_function(f))).collect(),
            interfaces: input.interfaces,
            stubs: input.stubs,
        };
        self.program = prev_program;
        library
    }

    /// Flattens a program scope.
    fn reconstruct_program_scope(&mut self, input: ProgramScope) -> ProgramScope {
        self.program = input.program_id.as_symbol();
        ProgramScope {
            program_id: input.program_id,
            parents: input.parents.into_iter().map(|(s, t)| (s, self.reconstruct_type(t).0)).collect(),
            consts: input
                .consts
                .into_iter()
                .map(|(i, c)| match self.reconstruct_const(c) {
                    (Statement::Const(declaration), _) => (i, declaration),
                    _ => panic!("`reconstruct_const` can only return `Statement::Const`"),
                })
                .collect(),
            composites: input.composites.into_iter().map(|(i, c)| (i, self.reconstruct_composite(c))).collect(),
            mappings: input.mappings.into_iter().map(|(id, mapping)| (id, self.reconstruct_mapping(mapping))).collect(),
            storage_variables: input
                .storage_variables
                .into_iter()
                .map(|(id, storage_variable)| (id, self.reconstruct_storage_variable(storage_variable)))
                .collect(),
            functions: input.functions.into_iter().map(|(i, f)| (i, self.reconstruct_function(f))).collect(),
            interfaces: input.interfaces.into_iter().map(|(i, int)| (i, self.reconstruct_interface(int))).collect(),
            constructor: input.constructor.map(|c| self.reconstruct_constructor(c)),
            span: input.span,
        }
    }

    /// Flattens a function's body
    fn reconstruct_function(&mut self, function: Function) -> Function {
        // Set when the function is a finalize-context function (Finalize or FinalFn).
        self.is_finalize_context = function.variant.is_finalize_context();

        // For `view fn`, `Flattening` flattens conditionals into unconditional operations + ternaries
        // (snarkVM `view` registers are strictly SSA and `output` statements execute at the end of the
        // view, so branch-assigned return values cannot be merged via `branch` instructions).
        // Any `Mapping::get` / `_dynamic_get` that may be skipped on a conditional or early-return
        // path would otherwise execute unconditionally and abort on a missing key; lower guarded
        // reads to `get_or_use` (with an active-path `contains` assertion when the path guard does
        // not already imply presence).
        let block = if function.variant == Variant::View {
            lower_guarded_view_mapping_gets(self, function.block)
        } else {
            function.block
        };

        // Flatten the function body.
        let mut block = self.reconstruct_block(block).0;

        // Fold the return statements into the block.
        let returns = std::mem::take(&mut self.returns);
        let expression_returns: Vec<(Option<Expression>, ReturnStatement)> = returns
            .into_iter()
            .map(|(guard, statement)| match guard {
                ReturnGuard::None => (None, statement),
                ReturnGuard::Unconstructed(plain) | ReturnGuard::Constructed { plain, .. } => {
                    (Some(leo_ast::Path::from(plain).to_local().into()), statement)
                }
            })
            .collect();

        self.fold_returns(&mut block, expression_returns);

        Function {
            is_exported: function.is_exported,
            annotations: function.annotations,
            variant: function.variant,
            identifier: function.identifier,
            const_parameters: function.const_parameters,
            input: function.input,
            output: function.output,
            output_type: function.output_type,
            block,
            span: function.span,
            id: function.id,
        }
    }

    /// Flattens a constructor's body.
    fn reconstruct_constructor(&mut self, constructor: Constructor) -> Constructor {
        // A constructor is always run onchain.
        self.is_finalize_context = true;

        // Flatten the function body.
        let mut block = self.reconstruct_block(constructor.block).0;

        // Fold the return statements into the block.
        let returns = std::mem::take(&mut self.returns);
        let expression_returns: Vec<(Option<Expression>, ReturnStatement)> = returns
            .into_iter()
            .map(|(guard, statement)| match guard {
                ReturnGuard::None => (None, statement),
                ReturnGuard::Unconstructed(plain) | ReturnGuard::Constructed { plain, .. } => {
                    (Some(plain.into()), statement)
                }
            })
            .collect();

        self.fold_returns(&mut block, expression_returns);

        Constructor { annotations: constructor.annotations, block, span: constructor.span, id: constructor.id }
    }
}

/// Lowers `Mapping::get` / `_dynamic_get` expressions on conditionally executed paths inside a
/// `view fn` to `Mapping::get_or_use` / `_dynamic_get_or_use` before flattening, preserving
/// missing-key failure semantics whenever the active path guard does not already imply presence.
fn lower_guarded_view_mapping_gets(visitor: &mut FlatteningVisitor<'_>, block: Block) -> Block {
    let mut lowerer = ViewGuardLowerer {
        visitor,
        env: HashMap::new(),
        active_facts: Vec::new(),
        returned_guards: Vec::new(),
        early_return_facts: Vec::new(),
    };
    lowerer.rewrite_block(block)
}

#[derive(Clone)]
enum ContainsFact {
    Mapping { mapping: Expression, key: Expression },
    Dynamic { program: Expression, network: Expression, mapping: Box<Expression>, key: Box<Expression> },
}

#[derive(Clone)]
enum BoolFact {
    Contains(Box<ContainsFact>),
    Not(Box<BoolFact>),
    And(Box<BoolFact>, Box<BoolFact>),
    Or(Box<BoolFact>, Box<BoolFact>),
    Atom(Symbol),
    True,
    False,
}

struct ViewGuardLowerer<'a, 'b> {
    visitor: &'a mut FlatteningVisitor<'b>,
    env: HashMap<Symbol, BoolFact>,
    active_facts: Vec<BoolFact>,
    returned_guards: Vec<BoolFact>,
    /// Conditions under which a top-level early return has already occurred in the current block.
    early_return_facts: Vec<BoolFact>,
}

impl ViewGuardLowerer<'_, '_> {
    fn is_guarded(&self) -> bool {
        !self.active_facts.is_empty() || !self.returned_guards.is_empty()
    }

    fn has_early_return(&self) -> bool {
        !self.early_return_facts.is_empty()
    }

    fn current_path_facts(&self) -> Vec<BoolFact> {
        let mut facts = self.active_facts.clone();
        for rg in &self.returned_guards {
            facts.push(BoolFact::Not(Box::new(rg.clone())));
        }
        for erf in &self.early_return_facts {
            facts.push(BoolFact::Not(Box::new(erf.clone())));
        }
        facts
    }

    fn and_of(facts: &[BoolFact]) -> BoolFact {
        let mut iter = facts.iter().cloned();
        let Some(first) = iter.next() else {
            return BoolFact::True;
        };
        iter.fold(first, |acc, fact| BoolFact::And(Box::new(acc), Box::new(fact)))
    }

    fn rewrite_block(&mut self, block: Block) -> Block {
        let stmts = block.statements;
        let mut out = Vec::with_capacity(stmts.len());
        let mut iter = stmts.into_iter();

        while let Some(stmt) = iter.next() {
            match stmt {
                Statement::Definition(def) => {
                    if let Some((guard_stmts, rewritten_def)) = self.rewrite_definition(def, iter.as_slice()) {
                        out.extend(guard_stmts);
                        out.push(rewritten_def);
                    }
                }
                Statement::Conditional(cond) => {
                    let (_, stmts) = self.rewrite_conditional(cond);
                    out.extend(stmts);
                }
                Statement::Return(ret) => {
                    out.push(Statement::Return(ret));
                }
                Statement::Block(inner) => {
                    let saved_env = self.env.clone();
                    let inner = self.rewrite_block(inner);
                    self.env = saved_env;
                    out.push(Statement::Block(inner));
                }
                other => out.push(other),
            }
        }

        Block { statements: out, span: block.span, id: block.id }
    }

    fn rewrite_definition(
        &mut self,
        mut def: DefinitionStatement,
        rest: &[Statement],
    ) -> Option<(Vec<Statement>, Statement)> {
        let mut extra_stmts = Vec::new();

        // Track boolean facts bound by this definition so later conditional branches can recognize them.
        if let DefinitionPlace::Single(ref ident) = def.place {
            let fact = self.expr_to_bool_fact(&def.value);
            self.env.insert(ident.name, fact);
        }

        // Direct `let x = m.get(k);` or `_dynamic_get(...)` on a conditionally executed path
        // or exclusively consumed by a single branch of a subsequent ternary expression.
        if let Some((contains_fact, val_ty)) = self.match_mapping_get(&def.value) {
            let ternary_branch_guard = if !self.is_guarded()
                && !self.has_early_return()
                && let DefinitionPlace::Single(ref ident) = def.place
            {
                find_exclusive_ternary_branch(ident.name, rest)
            } else {
                None
            };

            if self.is_guarded() || self.has_early_return() || ternary_branch_guard.is_some() {
                if let Some((cond_expr, is_true_branch)) = ternary_branch_guard {
                    let cond_fact = self.expr_to_bool_fact(&cond_expr);
                    let branch_fact = if is_true_branch { cond_fact } else { BoolFact::Not(Box::new(cond_fact)) };
                    if !branch_fact.implies(&contains_fact, &self.env, &mut Vec::new()) {
                        extra_stmts.extend(self.emit_ternary_contains_assert(
                            &contains_fact,
                            &cond_expr,
                            is_true_branch,
                            def.span,
                        ));
                    }
                } else {
                    let path_facts = self.current_path_facts();
                    if !facts_imply(&path_facts, &contains_fact, &self.env) {
                        extra_stmts.extend(self.emit_contains_assert(&contains_fact, def.span));
                    }
                }
                def.value = self.build_get_or_use(&contains_fact, &val_ty, def.span);
            }
        } else {
            // Rewrite any `Mapping::get` / `_dynamic_get` nested inside a ternary expression
            // (e.g. `m.contains(k) ? m.get(k) : 77u8`).
            self.rewrite_expression(&mut def.value, &mut extra_stmts);
        }

        Some((extra_stmts, def.into()))
    }

    fn rewrite_conditional(&mut self, mut cond: ConditionalStatement) -> (bool, Vec<Statement>) {
        let mut extra_stmts = Vec::new();
        self.rewrite_expression(&mut cond.condition, &mut extra_stmts);

        let cond_fact = self.expr_to_bool_fact(&cond.condition);
        let was_guarded = self.is_guarded();

        // Rewrite `then` branch with `cond_fact` active.
        let saved_active_len = self.active_facts.len();
        let saved_returned_len = self.returned_guards.len();
        let saved_early_len = self.early_return_facts.len();
        self.active_facts.push(cond_fact.clone());
        let then_block = self.rewrite_block(cond.then);
        let then_returns = block_ends_with_return(&then_block);
        let then_return_guard = if then_returns && was_guarded { Some(Self::and_of(&self.active_facts)) } else { None };
        self.active_facts.truncate(saved_active_len);
        self.returned_guards.truncate(saved_returned_len);
        self.early_return_facts.truncate(saved_early_len);

        // Rewrite `otherwise` branch with `!cond_fact` active.
        let (otherwise, else_returns, else_return_guard) = match cond.otherwise {
            Some(stmt) => match *stmt {
                Statement::Block(block) => {
                    self.active_facts.push(BoolFact::Not(Box::new(cond_fact.clone())));
                    let else_block = self.rewrite_block(block);
                    let else_returns = block_ends_with_return(&else_block);
                    let else_guard =
                        if else_returns && was_guarded { Some(Self::and_of(&self.active_facts)) } else { None };
                    self.active_facts.truncate(saved_active_len);
                    self.returned_guards.truncate(saved_returned_len);
                    self.early_return_facts.truncate(saved_early_len);
                    (Some(Box::new(Statement::Block(else_block))), else_returns, else_guard)
                }
                other => (Some(Box::new(other)), false, None),
            },
            None => (None, false, None),
        };

        // Propagate early-return facts to subsequent statements in the enclosing block.
        if was_guarded {
            match (then_return_guard, else_return_guard) {
                (Some(_), Some(_)) => {
                    // Both branches return; the conditional itself unconditionally returns.
                }
                (Some(g), None) => self.returned_guards.push(g),
                (None, Some(g)) => self.returned_guards.push(g),
                (None, None) => {}
            }
        } else if self.active_facts.is_empty() {
            match (then_returns, else_returns) {
                (true, false) => self.early_return_facts.push(cond_fact),
                (false, true) => self.early_return_facts.push(BoolFact::Not(Box::new(cond_fact))),
                _ => {}
            }
        }

        cond.then = then_block;
        cond.otherwise = otherwise;
        extra_stmts.push(cond.into());
        (then_returns && else_returns, extra_stmts)
    }

    fn rewrite_expression(&mut self, expr: &mut Expression, extra_stmts: &mut Vec<Statement>) {
        match expr {
            Expression::Ternary(tern) => {
                let tern_span = tern.span;
                self.rewrite_expression(&mut tern.condition, extra_stmts);
                let cond_fact = self.expr_to_bool_fact(&tern.condition);

                let mut then_facts = self.active_facts.clone();
                then_facts.push(cond_fact.clone());
                self.rewrite_branch_expr(&mut tern.if_true, &then_facts, tern_span, extra_stmts);

                let mut else_facts = self.active_facts.clone();
                else_facts.push(BoolFact::Not(Box::new(cond_fact)));
                self.rewrite_branch_expr(&mut tern.if_false, &else_facts, tern_span, extra_stmts);
            }
            Expression::Unary(unary) => {
                self.rewrite_expression(&mut unary.receiver, extra_stmts);
            }
            Expression::Binary(bin) => {
                self.rewrite_expression(&mut bin.left, extra_stmts);
                self.rewrite_expression(&mut bin.right, extra_stmts);
            }
            Expression::Composite(comp) => {
                for member in &mut comp.members {
                    if let Some(ref mut field_expr) = member.expression {
                        self.rewrite_expression(field_expr, extra_stmts);
                    }
                }
            }
            Expression::Array(arr) => {
                for elem in &mut arr.elements {
                    self.rewrite_expression(elem, extra_stmts);
                }
            }
            Expression::Tuple(tup) => {
                for elem in &mut tup.elements {
                    self.rewrite_expression(elem, extra_stmts);
                }
            }
            _ => {}
        }
    }

    fn rewrite_branch_expr(
        &mut self,
        expr: &mut Expression,
        branch_facts: &[BoolFact],
        span: Span,
        extra_stmts: &mut Vec<Statement>,
    ) {
        if let Some((contains_fact, val_ty)) = self.match_mapping_get(expr) {
            let mut combined = self.current_path_facts();
            combined.extend(branch_facts.iter().cloned());
            let get_or_use = self.build_get_or_use(&contains_fact, &val_ty, span);
            let ty_id = self.state_type_id(&val_ty);
            let temp = Identifier {
                name: self.visitor.state.assigner.unique_symbol("get_or_use", "$"),
                span,
                id: self.visitor.state.node_builder.next_id(),
            };
            self.visitor.state.type_table.insert(temp.id, ty_id);
            if !facts_imply(&combined, &contains_fact, &self.env) {
                let contains_expr = self.build_contains_expr(&contains_fact, span);
                let bool_ty = self.visitor.state.types.intern(&TypeKind::Boolean);
                let guard_id = Identifier {
                    name: self.visitor.state.assigner.unique_symbol("get_guard", "$"),
                    span,
                    id: self.visitor.state.node_builder.next_id(),
                };
                self.visitor.state.type_table.insert(guard_id.id, bool_ty);
                extra_stmts.push(
                    DefinitionStatement {
                        place: DefinitionPlace::Single(guard_id),
                        type_: None,
                        value: contains_expr,
                        span,
                        id: self.visitor.state.node_builder.next_id(),
                    }
                    .into(),
                );
                let branch_guard = Self::and_of(branch_facts);
                if let Some(guard_expr) = self.fact_to_expr(&branch_guard, span) {
                    let not_guard_id = self.visitor.state.node_builder.next_id();
                    self.visitor.state.type_table.insert(not_guard_id, bool_ty);
                    let not_guard =
                        UnaryExpression { op: UnaryOperation::Not, receiver: guard_expr, span, id: not_guard_id }
                            .into();
                    let or_id = self.visitor.state.node_builder.next_id();
                    self.visitor.state.type_table.insert(or_id, bool_ty);
                    let guarded_cond = BinaryExpression {
                        op: BinaryOperation::Or,
                        left: Path::from(guard_id).to_local().into(),
                        right: not_guard,
                        span,
                        id: or_id,
                    }
                    .into();
                    extra_stmts
                        .push(AssertStatement { variant: AssertVariant::Assert(guarded_cond), span, id: or_id }.into());
                }
            }
            extra_stmts.push(
                DefinitionStatement {
                    place: DefinitionPlace::Single(temp),
                    type_: None,
                    value: get_or_use,
                    span,
                    id: self.visitor.state.node_builder.next_id(),
                }
                .into(),
            );
            *expr = Path::from(temp).to_local().into();
        } else {
            let saved = std::mem::replace(&mut self.active_facts, branch_facts.to_vec());
            self.rewrite_expression(expr, extra_stmts);
            self.active_facts = saved;
        }
    }

    fn fact_to_expr(&mut self, fact: &BoolFact, span: Span) -> Option<Expression> {
        let bool_ty = self.visitor.state.types.intern(&TypeKind::Boolean);
        match fact {
            BoolFact::Atom(sym) => {
                let id = self.visitor.state.node_builder.next_id();
                self.visitor.state.type_table.insert(id, bool_ty);
                Some(Path::from(Identifier::new(*sym, id)).to_local().into())
            }
            BoolFact::Not(inner) => {
                let inner_expr = self.fact_to_expr(inner, span)?;
                let id = self.visitor.state.node_builder.next_id();
                self.visitor.state.type_table.insert(id, bool_ty);
                Some(UnaryExpression { op: UnaryOperation::Not, receiver: inner_expr, span, id }.into())
            }
            BoolFact::And(a, b) => {
                let left = self.fact_to_expr(a, span)?;
                let right = self.fact_to_expr(b, span)?;
                let id = self.visitor.state.node_builder.next_id();
                self.visitor.state.type_table.insert(id, bool_ty);
                Some(BinaryExpression { op: BinaryOperation::And, left, right, span, id }.into())
            }
            BoolFact::Or(a, b) => {
                let left = self.fact_to_expr(a, span)?;
                let right = self.fact_to_expr(b, span)?;
                let id = self.visitor.state.node_builder.next_id();
                self.visitor.state.type_table.insert(id, bool_ty);
                Some(BinaryExpression { op: BinaryOperation::Or, left, right, span, id }.into())
            }
            BoolFact::Contains(f) => Some(self.build_contains_expr(f, span)),
            BoolFact::True | BoolFact::False => None,
        }
    }

    fn match_mapping_get(&self, expr: &Expression) -> Option<(ContainsFact, TypeKind)> {
        let Expression::Intrinsic(intr) = expr else {
            return None;
        };
        match Intrinsic::from_symbol(intr.name, &intr.type_parameters)? {
            Intrinsic::MappingGet if intr.arguments.len() == 2 => {
                let mapping = intr.arguments[0].clone();
                let key = intr.arguments[1].clone();
                let val_ty = self.mapping_value_type(&mapping, intr)?;
                Some((ContainsFact::Mapping { mapping, key }, val_ty))
            }
            Intrinsic::DynamicGet if intr.arguments.len() == 4 => {
                let program = intr.arguments[0].clone();
                let network = intr.arguments[1].clone();
                let mapping = Box::new(intr.arguments[2].clone());
                let key = Box::new(intr.arguments[3].clone());
                let val_ty = intr.type_parameters.first().map(|(t, _)| t.clone()).or_else(|| {
                    self.visitor.state.type_table.get(&intr.id).map(|t| self.visitor.state.types.resolve(t))
                })?;
                Some((ContainsFact::Dynamic { program, network, mapping, key }, val_ty))
            }
            _ => None,
        }
    }

    fn mapping_value_type(&self, mapping: &Expression, intr: &IntrinsicExpression) -> Option<TypeKind> {
        if let Some(ty) = self.visitor.state.type_table.get(&intr.id) {
            let resolved = self.visitor.state.types.resolve(ty);
            if !matches!(resolved, TypeKind::Err) {
                return Some(resolved);
            }
        }
        let ty = self.visitor.state.type_table.get(&mapping.id())?;
        match self.visitor.state.types.resolve(ty) {
            TypeKind::Mapping(mapping_ty) => Some(*mapping_ty.value),
            _ => None,
        }
    }

    fn emit_contains_assert(&mut self, contains_fact: &ContainsFact, span: Span) -> Vec<Statement> {
        let contains_expr = self.build_contains_expr(contains_fact, span);
        let bool_ty = self.visitor.state.types.intern(&TypeKind::Boolean);
        let temp = Identifier {
            name: self.visitor.state.assigner.unique_symbol("get_guard", "$"),
            span,
            id: self.visitor.state.node_builder.next_id(),
        };
        self.visitor.state.type_table.insert(temp.id, bool_ty);

        let def_stmt: Statement = DefinitionStatement {
            place: DefinitionPlace::Single(temp),
            type_: None,
            value: contains_expr,
            span,
            id: self.visitor.state.node_builder.next_id(),
        }
        .into();

        // Flattening wraps `AssertStatement` inside conditional / post-early-return contexts
        // with `!guard || expr`, so `assert($get_guard$N)` fails iff this path is live AND the key
        // is absent.
        let assert_stmt: Statement = AssertStatement {
            variant: AssertVariant::Assert(Path::from(temp).to_local().into()),
            span,
            id: self.visitor.state.node_builder.next_id(),
        }
        .into();

        vec![def_stmt, assert_stmt]
    }

    fn emit_ternary_contains_assert(
        &mut self,
        contains_fact: &ContainsFact,
        cond_expr: &Expression,
        is_true_branch: bool,
        span: Span,
    ) -> Vec<Statement> {
        let contains_expr = self.build_contains_expr(contains_fact, span);
        let bool_ty = self.visitor.state.types.intern(&TypeKind::Boolean);
        let guard_id = Identifier {
            name: self.visitor.state.assigner.unique_symbol("get_guard", "$"),
            span,
            id: self.visitor.state.node_builder.next_id(),
        };
        self.visitor.state.type_table.insert(guard_id.id, bool_ty);

        let def_stmt: Statement = DefinitionStatement {
            place: DefinitionPlace::Single(guard_id),
            type_: None,
            value: contains_expr,
            span,
            id: self.visitor.state.node_builder.next_id(),
        }
        .into();

        // When `is_true_branch` is true, the read's result is only selected when `cond_expr` is true,
        // so we assert `contains || !cond_expr`. When false, we assert `contains || cond_expr`.
        let branch_not_taken: Expression = if is_true_branch {
            let id = self.visitor.state.node_builder.next_id();
            self.visitor.state.type_table.insert(id, bool_ty);
            UnaryExpression { op: UnaryOperation::Not, receiver: cond_expr.clone(), span, id }.into()
        } else {
            cond_expr.clone()
        };

        let assert_stmt: Statement = AssertStatement {
            variant: AssertVariant::Assert(
                BinaryExpression {
                    op: BinaryOperation::Or,
                    left: Path::from(guard_id).to_local().into(),
                    right: branch_not_taken,
                    span,
                    id: self.visitor.state.node_builder.next_id(),
                }
                .into(),
            ),
            span,
            id: self.visitor.state.node_builder.next_id(),
        }
        .into();

        vec![def_stmt, assert_stmt]
    }

    fn build_contains_expr(&self, contains_fact: &ContainsFact, span: Span) -> Expression {
        let id = self.visitor.state.node_builder.next_id();
        let bool_ty = self.visitor.state.types.intern(&TypeKind::Boolean);
        self.visitor.state.type_table.insert(id, bool_ty);
        match contains_fact {
            ContainsFact::Mapping { mapping, key } => IntrinsicExpression {
                name: leo_span::sym::_mapping_contains,
                type_parameters: Vec::new(),
                input_types: Vec::new(),
                return_types: Vec::new(),
                arguments: vec![mapping.clone(), key.clone()],
                span,
                id,
            }
            .into(),
            ContainsFact::Dynamic { program, network, mapping, key } => IntrinsicExpression {
                name: leo_span::sym::_dynamic_contains,
                type_parameters: Vec::new(),
                input_types: Vec::new(),
                return_types: Vec::new(),
                arguments: vec![program.clone(), network.clone(), mapping.as_ref().clone(), key.as_ref().clone()],
                span,
                id,
            }
            .into(),
        }
    }

    fn build_get_or_use(&mut self, contains_fact: &ContainsFact, val_ty: &TypeKind, span: Span) -> Expression {
        let zero_expr = self.zero_typed_expr(val_ty, span);
        let id = self.visitor.state.node_builder.next_id();
        let ty_id = self.state_type_id(val_ty);
        self.visitor.state.type_table.insert(id, ty_id);
        match contains_fact {
            ContainsFact::Mapping { mapping, key } => IntrinsicExpression {
                name: leo_span::sym::_mapping_get_or_use,
                type_parameters: Vec::new(),
                input_types: Vec::new(),
                return_types: Vec::new(),
                arguments: vec![mapping.clone(), key.clone(), zero_expr],
                span,
                id,
            }
            .into(),
            ContainsFact::Dynamic { program, network, mapping, key } => IntrinsicExpression {
                name: leo_span::sym::_dynamic_get_or_use,
                type_parameters: vec![(val_ty.clone(), span)],
                input_types: Vec::new(),
                return_types: Vec::new(),
                arguments: vec![
                    program.clone(),
                    network.clone(),
                    mapping.as_ref().clone(),
                    key.as_ref().clone(),
                    zero_expr,
                ],
                span,
                id,
            }
            .into(),
        }
    }

    fn state_type_id(&mut self, ty: &TypeKind) -> Type {
        self.visitor.state.types.intern(ty)
    }

    fn zero_typed_expr(&mut self, ty: &TypeKind, span: Span) -> Expression {
        let id = self.visitor.state.node_builder.next_id();
        let ty_id = self.state_type_id(ty);
        self.visitor.state.type_table.insert(id, ty_id);

        match ty {
            TypeKind::Integer(int_ty) => Literal::integer(*int_ty, "0".to_string(), span, id).into(),
            TypeKind::Boolean => Literal::boolean(false, span, id).into(),
            TypeKind::Address => Literal::address(
                "aleo1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq3ljyzc".to_string(),
                span,
                id,
            )
            .into(),
            TypeKind::Field => Literal::field("0".to_string(), span, id).into(),
            TypeKind::Group => Literal::group("0".to_string(), span, id).into(),
            TypeKind::Scalar => Literal::scalar("0".to_string(), span, id).into(),
            TypeKind::Signature => Literal::signature(
                "sign195m229jvzr0wmnshj6f8gwplhkrkhjumgjmad553r997u7pjfgpfz4j2w0c9lp53mcqqdsmut2g3a2zuvgst85w38hv273mwjec3sqjsv9w6uglcy58gjh7x3l55z68zsf24kx7a73ctp8x8klhuw7l2p4s3aq8um5jp304js7qcnwdqj56q5r5088tyvxsgektun0rnmvtsuxpe6sj".to_string(),
                span,
                id,
            )
            .into(),
            TypeKind::Identifier => Literal::identifier("zero".to_string(), span, id).into(),
            TypeKind::Composite(composite_type) => {
                let loc = composite_type.path.expect_global_location();
                let members = self
                    .visitor
                    .state
                    .symbol_table
                    .lookup_struct(self.visitor.program, loc)
                    .expect("struct definition should exist")
                    .members
                    .iter()
                    .map(|mem| (mem.identifier.name, mem.type_.kind().clone()))
                    .collect::<Vec<_>>();

                let composite_members = members
                    .into_iter()
                    .map(|(symbol, member_type)| {
                        let zero_expr = self.zero_typed_expr(&member_type, span);
                        CompositeFieldInitializer {
                            span,
                            id: self.visitor.state.node_builder.next_id(),
                            identifier: Identifier::new(symbol, self.visitor.state.node_builder.next_id()),
                            expression: Some(zero_expr),
                        }
                    })
                    .collect();

                CompositeExpression {
                    span,
                    id,
                    path: composite_type.path.clone(),
                    const_arguments: composite_type.const_arguments.clone(),
                    members: composite_members,
                    base: None,
                }
                .into()
            }
            TypeKind::Array(ArrayType { element_type, length }) => {
                if length.as_u32() == Some(0) {
                    ArrayExpression { elements: Vec::new(), span, id }.into()
                } else {
                    let zero_elem = self.zero_typed_expr(element_type, span);
                    RepeatExpression { span, id, expr: zero_elem, count: *length.clone() }.into()
                }
            }
            other => unreachable!("unsupported mapping value type for zero default: {other:?}"),
        }
    }

    fn expr_to_bool_fact(&self, expr: &Expression) -> BoolFact {
        if let Some(contains) = self.match_mapping_contains(expr) {
            return BoolFact::Contains(Box::new(contains));
        }
        match expr {
            Expression::Path(path) if path.is_local() => BoolFact::Atom(path.identifier().name),
            Expression::Literal(Literal { variant: leo_ast::LiteralVariant::Boolean(val), .. }) => {
                if *val {
                    BoolFact::True
                } else {
                    BoolFact::False
                }
            }
            Expression::Unary(unary) if unary.op == UnaryOperation::Not => {
                BoolFact::Not(Box::new(self.expr_to_bool_fact(&unary.receiver)))
            }
            Expression::Binary(bin) if bin.op == BinaryOperation::And => {
                BoolFact::And(Box::new(self.expr_to_bool_fact(&bin.left)), Box::new(self.expr_to_bool_fact(&bin.right)))
            }
            Expression::Binary(bin) if bin.op == BinaryOperation::Or => {
                BoolFact::Or(Box::new(self.expr_to_bool_fact(&bin.left)), Box::new(self.expr_to_bool_fact(&bin.right)))
            }
            Expression::Binary(bin) if bin.op == BinaryOperation::Eq => {
                match (is_bool_literal(&bin.left), is_bool_literal(&bin.right)) {
                    (Some(true), None) => self.expr_to_bool_fact(&bin.right),
                    (None, Some(true)) => self.expr_to_bool_fact(&bin.left),
                    (Some(false), None) => BoolFact::Not(Box::new(self.expr_to_bool_fact(&bin.right))),
                    (None, Some(false)) => BoolFact::Not(Box::new(self.expr_to_bool_fact(&bin.left))),
                    _ => BoolFact::True,
                }
            }
            Expression::Binary(bin) if bin.op == BinaryOperation::Neq => {
                match (is_bool_literal(&bin.left), is_bool_literal(&bin.right)) {
                    (Some(true), None) => BoolFact::Not(Box::new(self.expr_to_bool_fact(&bin.right))),
                    (None, Some(true)) => BoolFact::Not(Box::new(self.expr_to_bool_fact(&bin.left))),
                    (Some(false), None) => self.expr_to_bool_fact(&bin.right),
                    (None, Some(false)) => self.expr_to_bool_fact(&bin.left),
                    _ => BoolFact::True,
                }
            }
            _ => BoolFact::True,
        }
    }

    fn match_mapping_contains(&self, expr: &Expression) -> Option<ContainsFact> {
        let Expression::Intrinsic(intr) = expr else {
            return None;
        };
        match Intrinsic::from_symbol(intr.name, &intr.type_parameters)? {
            Intrinsic::MappingContains if intr.arguments.len() == 2 => {
                Some(ContainsFact::Mapping { mapping: intr.arguments[0].clone(), key: intr.arguments[1].clone() })
            }
            Intrinsic::DynamicContains if intr.arguments.len() == 4 => Some(ContainsFact::Dynamic {
                program: intr.arguments[0].clone(),
                network: intr.arguments[1].clone(),
                mapping: Box::new(intr.arguments[2].clone()),
                key: Box::new(intr.arguments[3].clone()),
            }),
            _ => None,
        }
    }
}

fn is_bool_literal(expr: &Expression) -> Option<bool> {
    match expr {
        Expression::Literal(lit) => match lit.variant {
            leo_ast::LiteralVariant::Boolean(val) => Some(val),
            _ => None,
        },
        _ => None,
    }
}

fn block_ends_with_return(block: &Block) -> bool {
    for stmt in block.statements.iter().rev() {
        match stmt {
            Statement::Return(_) => return true,
            Statement::Conditional(cond) => {
                let then_ret = block_ends_with_return(&cond.then);
                let else_ret = match cond.otherwise.as_deref() {
                    Some(Statement::Block(b)) => block_ends_with_return(b),
                    _ => false,
                };
                if then_ret && else_ret {
                    return true;
                }
            }
            Statement::Block(inner) if block_ends_with_return(inner) => return true,
            _ => return false,
        }
    }
    false
}

fn facts_imply(facts: &[BoolFact], target: &ContainsFact, env: &HashMap<Symbol, BoolFact>) -> bool {
    let mut worklist: Vec<BoolFact> = facts.to_vec();
    let mut i = 0;
    while i < worklist.len() {
        let fact = worklist[i].clone();
        i += 1;
        if fact.implies(target, env, &mut Vec::new()) {
            return true;
        }
        // Decompose `!(a && b)` into `!a` and `!b`, and `!(a || b)` into `!a` and `!b` (De Morgan).
        if let BoolFact::Not(inner) = fact {
            match *inner {
                BoolFact::And(a, b) | BoolFact::Or(a, b) => {
                    worklist.push(BoolFact::Not(a));
                    worklist.push(BoolFact::Not(b));
                }
                _ => {}
            }
        }
    }
    false
}

impl BoolFact {
    fn implies(&self, target: &ContainsFact, env: &HashMap<Symbol, BoolFact>, visited: &mut Vec<Symbol>) -> bool {
        match self {
            BoolFact::Contains(fact) => contains_facts_equal(fact, target),
            BoolFact::False => true,
            BoolFact::True | BoolFact::Or(..) => false,
            BoolFact::And(a, b) => a.implies(target, env, visited) || b.implies(target, env, visited),
            BoolFact::Not(inner) => match inner.as_ref() {
                BoolFact::Not(x) => x.implies(target, env, visited),
                BoolFact::Or(a, b) => {
                    BoolFact::Not(a.clone()).implies(target, env, visited)
                        || BoolFact::Not(b.clone()).implies(target, env, visited)
                }
                BoolFact::False => true,
                BoolFact::Atom(sym) => {
                    if visited.contains(sym) {
                        return false;
                    }
                    if let Some(bound) = env.get(sym) {
                        visited.push(*sym);
                        let res = match bound {
                            BoolFact::Not(x) => x.implies(target, env, visited),
                            _ => false,
                        };
                        visited.pop();
                        return res;
                    }
                    false
                }
                _ => false,
            },
            BoolFact::Atom(sym) => {
                if visited.contains(sym) {
                    return false;
                }
                if let Some(bound) = env.get(sym) {
                    visited.push(*sym);
                    let res = bound.implies(target, env, visited);
                    visited.pop();
                    return res;
                }
                false
            }
        }
    }
}

fn contains_facts_equal(a: &ContainsFact, b: &ContainsFact) -> bool {
    match (a, b) {
        (ContainsFact::Mapping { mapping: m1, key: k1 }, ContainsFact::Mapping { mapping: m2, key: k2 }) => {
            exprs_equal(m1, m2) && exprs_equal(k1, k2)
        }
        (
            ContainsFact::Dynamic { program: p1, network: n1, mapping: m1, key: k1 },
            ContainsFact::Dynamic { program: p2, network: n2, mapping: m2, key: k2 },
        ) => exprs_equal(p1, p2) && exprs_equal(n1, n2) && exprs_equal(m1, m2) && exprs_equal(k1, k2),
        _ => false,
    }
}

fn exprs_equal(a: &Expression, b: &Expression) -> bool {
    match (a, b) {
        (Expression::Path(p1), Expression::Path(p2)) => {
            if p1.is_local() != p2.is_local() {
                return false;
            }
            if p1.is_local() {
                p1.identifier().name == p2.identifier().name
            } else {
                p1.expect_global_location() == p2.expect_global_location()
            }
        }
        (Expression::Literal(l1), Expression::Literal(l2)) => l1.variant == l2.variant,
        (Expression::Unit(_), Expression::Unit(_)) => true,
        (Expression::Composite(c1), Expression::Composite(c2)) => {
            c1.path.expect_global_location() == c2.path.expect_global_location()
                && c1.const_arguments.len() == c2.const_arguments.len()
                && c1.const_arguments.iter().zip(&c2.const_arguments).all(|(x, y)| exprs_equal(x, y))
                && c1.members.len() == c2.members.len()
                && c1.members.iter().zip(&c2.members).all(|(x, y)| {
                    x.identifier.name == y.identifier.name
                        && match (&x.expression, &y.expression) {
                            (Some(e1), Some(e2)) => exprs_equal(e1, e2),
                            (None, None) => true,
                            _ => false,
                        }
                })
        }
        (Expression::Array(a1), Expression::Array(a2)) => {
            a1.elements.len() == a2.elements.len()
                && a1.elements.iter().zip(&a2.elements).all(|(x, y)| exprs_equal(x, y))
        }
        (Expression::Repeat(r1), Expression::Repeat(r2)) => {
            r1.count.as_u32() == r2.count.as_u32() && exprs_equal(&r1.expr, &r2.expr)
        }
        (Expression::Tuple(t1), Expression::Tuple(t2)) => {
            t1.elements.len() == t2.elements.len()
                && t1.elements.iter().zip(&t2.elements).all(|(x, y)| exprs_equal(x, y))
        }
        (Expression::MemberAccess(m1), Expression::MemberAccess(m2)) => {
            m1.name.name == m2.name.name && exprs_equal(&m1.inner, &m2.inner)
        }
        (Expression::ArrayAccess(a1), Expression::ArrayAccess(a2)) => {
            exprs_equal(&a1.array, &a2.array) && exprs_equal(&a1.index, &a2.index)
        }
        (Expression::TupleAccess(t1), Expression::TupleAccess(t2)) => {
            t1.index.value() == t2.index.value() && exprs_equal(&t1.tuple, &t2.tuple)
        }
        (Expression::Unary(u1), Expression::Unary(u2)) => u1.op == u2.op && exprs_equal(&u1.receiver, &u2.receiver),
        (Expression::Binary(b1), Expression::Binary(b2)) => {
            b1.op == b2.op && exprs_equal(&b1.left, &b2.left) && exprs_equal(&b1.right, &b2.right)
        }
        _ => false,
    }
}

/// If `sym` is referenced exclusively as either the `if_true` or `if_false` operand of a
/// subsequent `TernaryExpression` in `stmts`, returns `Some((condition, is_true_branch))`.
fn find_exclusive_ternary_branch(sym: Symbol, stmts: &[Statement]) -> Option<(Expression, bool)> {
    let mut found: Option<(Expression, bool)> = None;
    let mut total_uses = 0usize;

    for stmt in stmts {
        match stmt {
            Statement::Definition(DefinitionStatement {
                place: DefinitionPlace::Single(_),
                value: Expression::Ternary(tern),
                ..
            })
            | Statement::Return(ReturnStatement { expression: Expression::Ternary(tern), .. }) => {
                total_uses += count_sym_in_expr(sym, &tern.condition);
                if is_local_sym(sym, &tern.if_true) {
                    total_uses += 1;
                    found = Some((tern.condition.clone(), true));
                } else {
                    total_uses += count_sym_in_expr(sym, &tern.if_true);
                }
                if is_local_sym(sym, &tern.if_false) {
                    total_uses += 1;
                    if found.is_some() {
                        return None;
                    }
                    found = Some((tern.condition.clone(), false));
                } else {
                    total_uses += count_sym_in_expr(sym, &tern.if_false);
                }
            }
            _ => {
                total_uses += count_sym_in_stmt(sym, stmt);
            }
        }
        if total_uses > 1 {
            return None;
        }
    }

    if total_uses == 1 { found } else { None }
}

fn is_local_sym(sym: Symbol, expr: &Expression) -> bool {
    matches!(expr, Expression::Path(path) if path.is_local() && path.identifier().name == sym)
}

fn count_sym_in_stmt(sym: Symbol, stmt: &Statement) -> usize {
    match stmt {
        Statement::Definition(def) => count_sym_in_expr(sym, &def.value),
        Statement::Conditional(cond) => {
            count_sym_in_expr(sym, &cond.condition)
                + cond.then.statements.iter().map(|s| count_sym_in_stmt(sym, s)).sum::<usize>()
                + cond.otherwise.as_deref().map_or(0, |s| count_sym_in_stmt(sym, s))
        }
        Statement::Assert(assert) => match &assert.variant {
            AssertVariant::Assert(e) => count_sym_in_expr(sym, e),
            AssertVariant::AssertEq(l, r) | AssertVariant::AssertNeq(l, r) => {
                count_sym_in_expr(sym, l) + count_sym_in_expr(sym, r)
            }
        },
        Statement::Return(ret) => count_sym_in_expr(sym, &ret.expression),
        Statement::Expression(expr) => count_sym_in_expr(sym, &expr.expression),
        Statement::Block(block) => block.statements.iter().map(|s| count_sym_in_stmt(sym, s)).sum(),
        Statement::Const(_) | Statement::Assign(_) | Statement::Iteration(_) => 0,
    }
}

fn count_sym_in_expr(sym: Symbol, expr: &Expression) -> usize {
    match expr {
        Expression::Path(path) => usize::from(path.is_local() && path.identifier().name == sym),
        Expression::Ternary(tern) => {
            count_sym_in_expr(sym, &tern.condition)
                + count_sym_in_expr(sym, &tern.if_true)
                + count_sym_in_expr(sym, &tern.if_false)
        }
        Expression::Unary(u) => count_sym_in_expr(sym, &u.receiver),
        Expression::Binary(b) => count_sym_in_expr(sym, &b.left) + count_sym_in_expr(sym, &b.right),
        Expression::Composite(c) => {
            c.members.iter().filter_map(|m| m.expression.as_ref()).map(|e| count_sym_in_expr(sym, e)).sum()
        }
        Expression::Array(a) => a.elements.iter().map(|e| count_sym_in_expr(sym, e)).sum(),
        Expression::Tuple(t) => t.elements.iter().map(|e| count_sym_in_expr(sym, e)).sum(),
        Expression::Repeat(r) => count_sym_in_expr(sym, &r.expr),
        Expression::MemberAccess(m) => count_sym_in_expr(sym, &m.inner),
        Expression::ArrayAccess(a) => count_sym_in_expr(sym, &a.array) + count_sym_in_expr(sym, &a.index),
        Expression::TupleAccess(t) => count_sym_in_expr(sym, &t.tuple),
        Expression::Intrinsic(i) => i.arguments.iter().map(|e| count_sym_in_expr(sym, e)).sum(),
        Expression::Call(c) => {
            c.const_arguments.iter().map(|e| count_sym_in_expr(sym, e)).sum::<usize>()
                + c.arguments.iter().map(|e| count_sym_in_expr(sym, e)).sum::<usize>()
        }
        Expression::Cast(c) => count_sym_in_expr(sym, &c.expression),
        _ => 0,
    }
}
