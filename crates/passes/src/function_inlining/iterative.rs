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

//! Lowering for *iterative inlines*: inlined `final fn` bodies whose `return`s sit under live
//! control flow.
//!
//! `final fn` bodies execute iteratively on-chain: their effects cannot be executed
//! speculatively, so flattening leaves their conditionals as real branches instead of collapsing
//! them into ternaries the way it does off-chain. AVM finalize registers are write-once with no
//! merge mechanism, which rules out every lowering that funnels the per-path return values into
//! one place after a join (a single trailing return, a shared result variable, a branch to an
//! exit label). The only sound lowering is tail duplication: each return path binds the value it
//! returns and carries its own copy of what follows the call.
//!
//! Only values are barred from crossing a join — control may rejoin freely. So the duplication
//! is bounded to the continuation's value-dependent prefix, and the independent remainder
//! executes once after the woven region.
//!
//! The lowering spans three hand-offs in the surrounding [`TransformVisitor`]:
//! 1. `reconstruct_call` detects a qualifying body ([`PendingIterativeInline::try_from_body`])
//!    and stashes it, since no single value can replace the call expression.
//! 2. The statement holding the call claims the result ([`PendingIterativeInline::bind_to`] for
//!    a definition; discarded otherwise) and dissolves into a dummy.
//! 3. The enclosing block hands the rest of itself over as the continuation
//!    ([`TransformVisitor::lower_iterative_inline`]).

use crate::{SsaFormingInput, common::SymbolAccessCollector, static_single_assignment::visitor::SsaFormingVisitor};

use super::transform::TransformVisitor;

use indexmap::IndexSet;
use leo_ast::*;
use leo_span::Symbol;

/// How the value of an inlined call is consumed at the callsite.
pub enum InlineBinder {
    /// The call result is bound by a definition: `let x = f(…);`.
    Definition(DefinitionPlace),
    /// The call result is discarded: `f(…);`.
    Discard,
}

/// An inlined callee body awaiting the lowering described in the module docs.
pub struct PendingIterativeInline {
    statements: Vec<Statement>,
    binder: InlineBinder,
}

impl PendingIterativeInline {
    /// A freshly inlined body qualifies when some `return` sits under live control flow — i.e.
    /// anywhere but as the trailing statement. Plain bodies are handed back to the caller, whose
    /// simple value substitution remains correct for them.
    pub fn try_from_body(statements: Vec<Statement>) -> Result<Self, Vec<Statement>> {
        let under_live_control_flow = match statements.last() {
            Some(Statement::Return(_)) => &statements[..statements.len() - 1],
            _ => &statements[..],
        };
        if statements_contain_return(under_live_control_flow) {
            Ok(Self { statements, binder: InlineBinder::Discard })
        } else {
            Err(statements)
        }
    }

    /// Claims the call result for a definition place; the lowering binds it at every return site.
    pub fn bind_to(&mut self, place: DefinitionPlace) {
        self.binder = InlineBinder::Definition(place);
    }
}

impl TransformVisitor<'_> {
    /// Entry point of the lowering: replaces the callsite statement and everything after it in
    /// the enclosing block.
    pub(super) fn lower_iterative_inline(
        &mut self,
        inline: PendingIterativeInline,
        continuation: Vec<Statement>,
    ) -> Vec<Statement> {
        let (prefix, suffix) = self.split_continuation(&inline.binder, continuation);
        let mut out = self.weave(inline.statements, &inline.binder, &prefix);
        // Control rejoins here: the suffix references nothing defined past the callsite.
        out.extend(suffix);
        out
    }

    /// Tail duplication itself: after this rewrite, every path through the callee body ends by
    /// binding the value it returns and running its own copy of `continuation`.
    fn weave(
        &mut self,
        statements: Vec<Statement>,
        binder: &InlineBinder,
        continuation: &[Statement],
    ) -> Vec<Statement> {
        let mut out = Vec::new();
        let mut iter = statements.into_iter();
        while let Some(statement) = iter.next() {
            match statement {
                Statement::Return(ret) => {
                    // Anything after a `return` in the same block is unreachable.
                    out.extend(self.bind_and_continue(ret.expression, binder, continuation));
                    return out;
                }
                Statement::Block(block) if statements_contain_return(&block.statements) => {
                    // Post-SSA, names are unique across the function, so block scopes carry no
                    // meaning and the nested block can take over the rest of this one.
                    let mut merged = block.statements;
                    merged.extend(iter);
                    out.extend(self.weave(merged, binder, continuation));
                    return out;
                }
                Statement::Conditional(conditional) if conditional_contains_return(&conditional) => {
                    let cond_stmt = Statement::Conditional(conditional);
                    if let Some(first_arms) = self.should_collapse_guard_prefix(&cond_stmt, iter.as_slice()) {
                        let (mut arms, mut prior_false) = self.take_guard_chain(cond_stmt, first_arms);

                        // Merge any immediately following pure early-return guards into the same
                        // dispatch so the trailing body is emitted once instead of once per guard.
                        while iter.as_slice().first().is_some_and(|s| self.pure_guard_chain_shape(s).is_some()) {
                            let next_stmt = iter.next().expect("peeked element");
                            let next_count = self.pure_guard_chain_shape(&next_stmt).expect("verified by peek").0;
                            let (next_arms, next_prior_false) = self.take_guard_chain(next_stmt, next_count);
                            for (cond_expr, ret_stmts) in next_arms {
                                let arm_cond = match prior_false.take() {
                                    Some(prev) => self.combine_and(prev.clone(), cond_expr.clone()),
                                    None => cond_expr.clone(),
                                };
                                arms.push((arm_cond, ret_stmts));
                            }
                            prior_false = match (prior_false, next_prior_false) {
                                (Some(prev), Some(next_neg)) => Some(self.combine_and(prev, next_neg)),
                                (Some(prev), None) => Some(prev),
                                (None, Some(next_neg)) => Some(next_neg),
                                (None, None) => None,
                            };
                        }

                        let rest: Vec<Statement> = iter.collect();
                        out.push(self.emit_guard_dispatch(arms, rest, binder, continuation));
                        return out;
                    }

                    let Statement::Conditional(conditional) = cond_stmt else {
                        unreachable!();
                    };
                    // Control may not rejoin after a conditional that returns, so each branch
                    // takes over the rest of the block.
                    let rest: Vec<Statement> = iter.collect();

                    let mut then_statements = conditional.then.statements;
                    then_statements.extend(self.fresh_clone(rest.clone()));

                    let mut else_statements = match conditional.otherwise.map(|s| *s) {
                        Some(Statement::Block(block)) => block.statements,
                        Some(other) => vec![other],
                        None => Vec::new(),
                    };
                    else_statements.extend(rest);

                    let then = Block {
                        statements: self.weave(then_statements, binder, continuation),
                        span: conditional.then.span,
                        id: conditional.then.id,
                    };
                    let otherwise = Block {
                        statements: self.weave(else_statements, binder, continuation),
                        span: Default::default(),
                        id: self.state.node_builder.next_id(),
                    };
                    out.push(
                        ConditionalStatement {
                            condition: conditional.condition,
                            then,
                            otherwise: Some(Box::new(otherwise.into())),
                            span: conditional.span,
                            id: conditional.id,
                        }
                        .into(),
                    );
                    return out;
                }
                other => out.push(other),
            }
        }
        // A body that falls through its end returns unit implicitly.
        let id = self.state.node_builder.next_id();
        self.state.type_table.insert(id, Type::UNIT);
        out.extend(self.bind_and_continue(
            UnitExpression { span: Default::default(), id }.into(),
            binder,
            continuation,
        ));
        out
    }

    /// Materializes one return site: the binding of the returned value, then the caller's
    /// continuation. The whole fragment is cloned fresh because sibling sites live in disjoint
    /// branches, yet downstream passes assume definition names are unique per function.
    fn bind_and_continue(
        &mut self,
        value: Expression,
        binder: &InlineBinder,
        continuation: &[Statement],
    ) -> Vec<Statement> {
        let mut fragment = Vec::with_capacity(continuation.len() + 1);
        match binder {
            InlineBinder::Discard => {}
            InlineBinder::Definition(place) => match (place, value) {
                // Tuple literals bound to multiple places are segmented into per-element
                // definitions, like any other inlined definition.
                (DefinitionPlace::Multiple(left), Expression::Tuple(right)) => {
                    assert_eq!(left.len(), right.elements.len());
                    for (identifier, rhs_value) in left.iter().zip(right.elements) {
                        fragment.push(
                            DefinitionStatement {
                                place: DefinitionPlace::Single(*identifier),
                                type_: None,
                                value: rhs_value,
                                span: Default::default(),
                                id: self.state.node_builder.next_id(),
                            }
                            .into(),
                        );
                    }
                }
                (place, value) => fragment.push(
                    DefinitionStatement {
                        place: place.clone(),
                        type_: None,
                        value,
                        span: Default::default(),
                        id: self.state.node_builder.next_id(),
                    }
                    .into(),
                ),
            },
        }
        fragment.extend(continuation.to_vec());
        self.fresh_clone(fragment)
    }

    /// Splits a continuation into the prefix that must be duplicated into every return path and
    /// the suffix that may execute once after the woven region.
    ///
    /// Duplication is forced for statements that transitively depend on the bound return value.
    /// It then extends by def-closure: every name defined inside the prefix is branch-local (and
    /// freshly renamed) after cloning, so a later statement reading one cannot be shared either —
    /// at the AVM level that read would target a register the taken path never wrote. The suffix
    /// that remains references only names defined before the callsite, which is exactly what
    /// makes rejoining control after the weave sound.
    fn split_continuation(
        &mut self,
        binder: &InlineBinder,
        continuation: Vec<Statement>,
    ) -> (Vec<Statement>, Vec<Statement>) {
        let mut dup_names: IndexSet<Symbol> = match binder {
            InlineBinder::Discard => IndexSet::new(),
            InlineBinder::Definition(DefinitionPlace::Single(identifier)) => IndexSet::from([identifier.name]),
            InlineBinder::Definition(DefinitionPlace::Multiple(identifiers)) => {
                identifiers.iter().map(|i| i.name).collect()
            }
        };

        let uses: Vec<IndexSet<Symbol>> = continuation.iter().map(|s| self.local_uses(s)).collect();
        let defs: Vec<Vec<Symbol>> = continuation.iter().map(defs_of).collect();

        // Forward scan suffices for transitive dependence: post-SSA, definitions precede uses.
        let mut cut: Option<usize> = None;
        for (i, statement_uses) in uses.iter().enumerate() {
            if !statement_uses.is_disjoint(&dup_names) {
                cut = Some(i);
                dup_names.extend(defs[i].iter().copied());
            }
        }

        // Def-closure fixpoint; each round extends the cut by at least one statement.
        while let Some(c) = cut {
            let prefix_defs: IndexSet<Symbol> = defs[..=c].iter().flatten().copied().collect();
            match uses.iter().enumerate().skip(c + 1).find(|(_, u)| !u.is_disjoint(&prefix_defs)) {
                Some((i, _)) => cut = Some(i),
                None => break,
            }
        }

        match cut {
            None => (Vec::new(), continuation),
            Some(c) => {
                let mut prefix = continuation;
                let suffix = prefix.split_off(c + 1);
                (prefix, suffix)
            }
        }
    }

    /// Collects the local variable names a statement reads, recursively.
    fn local_uses(&mut self, statement: &Statement) -> IndexSet<Symbol> {
        let mut collector = SymbolAccessCollector::new(self.state);
        collector.visit_statement(statement);
        collector
            .symbol_accesses
            .iter()
            .filter(|(path, _)| path.try_global_location().is_none())
            .map(|(path, _)| path.identifier().name)
            .collect()
    }

    /// Clones a sequence of statements, renaming its definitions so the clone can live alongside
    /// sibling copies in disjoint branches without colliding in downstream SSA-based passes.
    fn fresh_clone(&mut self, statements: Vec<Statement>) -> Vec<Statement> {
        if statements.is_empty() {
            return Vec::new();
        }
        let block = Block { statements, span: Default::default(), id: self.state.node_builder.next_id() };
        SsaFormingVisitor::new(self.state, SsaFormingInput { rename_defs: true }, self.program).consume_block(block)
    }

    /// Combines two boolean expressions with a logical `And` node and records its boolean type.
    fn combine_and(&mut self, left: Expression, right: Expression) -> Expression {
        let span = left.span();
        let id = self.state.node_builder.next_id();
        self.state.type_table.insert(id, Type::BOOLEAN);
        BinaryExpression { op: BinaryOperation::And, left, right, span, id }.into()
    }

    /// Negates a boolean expression with a `Not` node and records its boolean type.
    fn negate_bool(&mut self, receiver: Expression) -> Expression {
        let span = receiver.span();
        let id = self.state.node_builder.next_id();
        self.state.type_table.insert(id, Type::BOOLEAN);
        UnaryExpression { op: UnaryOperation::Not, receiver, span, id }.into()
    }

    /// Returns the number of arms in the leading guard statement when collapsing it (together with
    /// any immediately following pure early-return guards) eliminates tail duplication.
    ///
    /// Single-level `if c { return e; }` guards with no following pure guard are left untouched so
    /// simple conditional returns keep their minimal bytecode shape.
    fn should_collapse_guard_prefix(&mut self, stmt: &Statement, rest: &[Statement]) -> Option<usize> {
        let (arm_count, max_depth) = self.pure_guard_chain_shape(stmt)?;
        if max_depth >= 2 || arm_count >= 2 || rest.first().is_some_and(|s| self.pure_guard_chain_shape(s).is_some()) {
            Some(arm_count)
        } else {
            None
        }
    }

    /// Extracts `arm_count` consecutive `if / else if` pure early-return guards from `stmt`,
    /// returning each arm's `(guard_condition, return_statements)` (where `return_statements`
    /// holds any leading local bindings from the innermost `then` block followed by its `Return`)
    /// along with the conjunction of the negated arm conditions (`!c_0 && !c_1 && ...`).
    fn take_guard_chain(
        &mut self,
        stmt: Statement,
        arm_count: usize,
    ) -> (Vec<(Expression, Vec<Statement>)>, Option<Expression>) {
        let mut arms = Vec::with_capacity(arm_count);
        let mut prior_false: Option<Expression> = None;
        let mut next = Some(stmt);

        for _ in 0..arm_count {
            let current = next.expect("verified by pure_guard_chain_shape");
            let (tail, otherwise) = self.take_pure_guard_step(current);
            let (cond_expr, ret_stmts) = match tail {
                GuardTail::Condition(cond_expr, ret_stmts) => (*cond_expr, ret_stmts),
                GuardTail::ReturnBlock(_) => unreachable!("head of pure_guard_chain_shape is always Conditional"),
            };
            let arm_cond = match prior_false.take() {
                Some(prev) => self.combine_and(prev.clone(), cond_expr.clone()),
                None => cond_expr.clone(),
            };
            let neg = self.negate_bool(cond_expr);
            prior_false = match prior_false {
                Some(prev) => Some(self.combine_and(prev, neg)),
                None => Some(neg),
            };
            arms.push((arm_cond, ret_stmts));
            next = otherwise;
        }

        (arms, prior_false)
    }

    /// Extracts one pure early-return guard statement into `(GuardTail, otherwise)`.
    fn take_pure_guard_step(&mut self, stmt: Statement) -> (GuardTail, Option<Statement>) {
        let Statement::Conditional(cond) = unwrap_single_statement_owned(stmt) else {
            unreachable!("verified by pure_guard_chain_shape");
        };
        self.take_pure_guard_parts(Some(cond.condition), cond.then.statements, cond.otherwise.map(|o| *o))
    }

    /// Core recursive extractor for a guard block. When `head_cond` is `None`, the outer guard's
    /// condition was already folded from hoisted `DefinitionStatement`s in the enclosing block.
    fn take_pure_guard_parts(
        &mut self,
        head_cond: Option<Expression>,
        mut statements: Vec<Statement>,
        otherwise: Option<Statement>,
    ) -> (GuardTail, Option<Statement>) {
        let tail_stmt = statements.pop().expect("verified by pure_guard_chain_shape");
        match unwrap_single_statement_owned(tail_stmt) {
            Statement::Return(ret) => {
                statements.push(Statement::Return(ret));
                match head_cond {
                    Some(cond) => (GuardTail::Condition(Box::new(cond), statements), otherwise),
                    None => (GuardTail::ReturnBlock(statements), otherwise),
                }
            }
            inner_cond_stmt @ Statement::Conditional(_) => {
                let Statement::Conditional(mut inner_cond) = inner_cond_stmt else {
                    unreachable!();
                };
                // Inline any hoisted total `DefinitionStatement`s in reverse definition order.
                let mut defs: Vec<(Symbol, Expression)> = Vec::new();
                for stmt in statements {
                    let Statement::Definition(def) = stmt else {
                        unreachable!("verified by pure_guard_chain_shape");
                    };
                    let DefinitionPlace::Single(ident) = def.place else {
                        unreachable!("verified by pure_guard_chain_shape");
                    };
                    defs.push((ident.name, def.value));
                }
                for (sym, val) in defs.iter().rev() {
                    substitute_expr(&mut inner_cond.condition, *sym, val);
                }
                self.refresh_expr_ids(&mut inner_cond.condition);
                let inner_cond_expr = inner_cond.condition;

                let (inner_tail, _) =
                    self.take_pure_guard_parts(None, inner_cond.then.statements, inner_cond.otherwise.map(|o| *o));
                let tail = match (head_cond, inner_tail) {
                    (Some(head), GuardTail::ReturnBlock(ret_stmts)) => {
                        GuardTail::Condition(Box::new(self.combine_and(head, inner_cond_expr)), ret_stmts)
                    }
                    (Some(head), GuardTail::Condition(tail_cond, ret_stmts)) => {
                        let combined = self.combine_and(head, inner_cond_expr);
                        GuardTail::Condition(Box::new(self.combine_and(combined, *tail_cond)), ret_stmts)
                    }
                    (None, GuardTail::ReturnBlock(ret_stmts)) => {
                        GuardTail::Condition(Box::new(inner_cond_expr), ret_stmts)
                    }
                    (None, GuardTail::Condition(tail_cond, ret_stmts)) => {
                        GuardTail::Condition(Box::new(self.combine_and(inner_cond_expr, *tail_cond)), ret_stmts)
                    }
                };
                (tail, otherwise)
            }
            _ => unreachable!("verified by pure_guard_chain_shape"),
        }
    }

    /// Refreshes all `NodeID`s in `expr` while preserving every `type_table` entry so moved or
    /// substituted expressions never share `NodeID`s with other AST nodes.
    fn refresh_expr_ids(&mut self, expr: &mut Expression) {
        let new_id = self.state.node_builder.next_id();
        if let Some(ty) = self.state.type_table.get(&expr.id()) {
            self.state.type_table.insert(new_id, ty);
        }
        expr.set_id(new_id);
        match expr {
            Expression::Array(array) => array.elements.iter_mut().for_each(|e| self.refresh_expr_ids(e)),
            Expression::Repeat(repeat) => {
                self.refresh_expr_ids(&mut repeat.expr);
                self.refresh_expr_ids(&mut repeat.count);
            }
            Expression::Tuple(tuple) => tuple.elements.iter_mut().for_each(|e| self.refresh_expr_ids(e)),
            Expression::TupleAccess(access) => self.refresh_expr_ids(&mut access.tuple),
            Expression::MemberAccess(access) => self.refresh_expr_ids(&mut access.inner),
            Expression::Unary(unary) => self.refresh_expr_ids(&mut unary.receiver),
            Expression::Binary(binary) => {
                self.refresh_expr_ids(&mut binary.left);
                self.refresh_expr_ids(&mut binary.right);
            }
            Expression::Ternary(ternary) => {
                self.refresh_expr_ids(&mut ternary.condition);
                self.refresh_expr_ids(&mut ternary.if_true);
                self.refresh_expr_ids(&mut ternary.if_false);
            }
            _ => {}
        }
    }

    /// Emits a single `if / else if / ... / else` dispatch for the extracted early-return guards,
    /// weaving `rest` once in the final fallthrough branch.
    fn emit_guard_dispatch(
        &mut self,
        arms: Vec<(Expression, Vec<Statement>)>,
        rest: Vec<Statement>,
        binder: &InlineBinder,
        continuation: &[Statement],
    ) -> Statement {
        let mut fallback: Statement = Block {
            statements: self.weave(rest, binder, continuation),
            span: Default::default(),
            id: self.state.node_builder.next_id(),
        }
        .into();

        for (condition, ret_stmts) in arms.into_iter().rev() {
            let span = condition.span();
            let mut leading = ret_stmts;
            let ret_stmt = leading.pop().expect("verified by pure_guard_chain_shape");
            let Statement::Return(ret) = ret_stmt else {
                unreachable!("verified by pure_guard_chain_shape");
            };
            let mut then_stmts = leading;
            then_stmts.extend(self.bind_and_continue(ret.expression, binder, continuation));
            let then = Block { statements: then_stmts, span, id: self.state.node_builder.next_id() };
            fallback = ConditionalStatement {
                condition,
                then,
                otherwise: Some(Box::new(fallback)),
                span,
                id: self.state.node_builder.next_id(),
            }
            .into();
        }

        fallback
    }

    /// Returns the nesting depth (`>= 1`) when `stmt` is a pure early-return guard (`if c { return e; }`
    /// or nested `if c1 { if c2 { ... { return e; } } }`) with no `otherwise` (or an empty `else {}`)
    /// and no side-effecting statements preceding the inner guard/return. Any conditionally-evaluated
    /// condition (including total `DefinitionStatement`s hoisted out of the inner condition by
    /// flattening/const-propagation, plus the outermost condition itself when `require_total_head`
    /// is true) must satisfy [`is_total_expr`].
    fn pure_guard_depth(&mut self, stmt: &Statement, require_total_head: bool) -> Option<usize> {
        let Statement::Conditional(cond) = unwrap_single_statement(stmt) else {
            return None;
        };
        if !is_empty_otherwise(&cond.otherwise) {
            return None;
        }
        if require_total_head && !is_total_expr(&cond.condition) {
            return None;
        }
        self.pure_guard_depth_block(&cond.then.statements).map(|d| d + 1)
    }

    /// Inspects the statements inside a guard's `then` block (which may contain leading pure
    /// `DefinitionStatement`s hoisted by flattening/const-propagation) and returns the nesting
    /// depth of the guard rooted at the block's trailing statement (`1` for a trailing `Return`,
    /// `1 + inner` for a nested `Conditional`).
    fn pure_guard_depth_block(&mut self, statements: &[Statement]) -> Option<usize> {
        if statements.is_empty() {
            return None;
        }
        let (defs, tail) = statements.split_at(statements.len() - 1);
        match unwrap_single_statement(&tail[0]) {
            Statement::Return(_) => Some(1),
            Statement::Conditional(inner) => {
                let mut def_syms = Vec::with_capacity(defs.len());
                for stmt in defs {
                    let Statement::Definition(def) = stmt else {
                        return None;
                    };
                    let DefinitionPlace::Single(ident) = &def.place else {
                        return None;
                    };
                    if !is_total_expr(&def.value) {
                        return None;
                    }
                    def_syms.push(ident.name);
                }
                if !def_syms.is_empty() && self.block_uses_any_symbol(&inner.then.statements, &def_syms) {
                    return None;
                }
                self.pure_guard_depth_block(&inner.then.statements).map(|d| d + 1)
            }
            _ => None,
        }
    }

    /// If `stmt` is a pure `if / else if / ...` chain terminating in a fallthrough (`otherwise == None`
    /// or empty `else {}`), where every arm is a pure early-return guard and every
    /// conditionally-evaluated condition is total, returns `(arm_count, max_depth)`.
    fn pure_guard_chain_shape(&mut self, stmt: &Statement) -> Option<(usize, usize)> {
        let mut cur = unwrap_single_statement(stmt);
        let mut count = 0usize;
        let mut max_depth = 0usize;
        loop {
            let depth = self.pure_guard_depth(cur, count > 0)?;
            count += 1;
            max_depth = max_depth.max(depth);
            let Statement::Conditional(cond) = cur else {
                unreachable!("pure_guard_depth verified Conditional");
            };
            match cond.otherwise.as_deref().map(unwrap_single_statement) {
                None => return Some((count, max_depth)),
                Some(Statement::Block(block)) if block.statements.is_empty() => return Some((count, max_depth)),
                Some(other) => cur = other,
            }
        }
    }

    fn block_uses_any_symbol(&mut self, statements: &[Statement], symbols: &[Symbol]) -> bool {
        statements.iter().any(|s| {
            let uses = self.local_uses(s);
            symbols.iter().any(|sym| uses.contains(sym))
        })
    }
}

/// Returns `true` when `expr` is guaranteed side-effect-free and total (cannot halt on any
/// well-typed runtime inputs) in an on-chain finalize context.
fn is_total_expr(expr: &Expression) -> bool {
    match expr {
        Expression::Literal(_) | Expression::Path(_) | Expression::Unit(_) | Expression::Err(_) => true,
        Expression::Array(array) => array.elements.iter().all(is_total_expr),
        Expression::Repeat(repeat) => is_total_expr(&repeat.expr) && is_total_expr(&repeat.count),
        Expression::Tuple(tuple) => tuple.elements.iter().all(is_total_expr),
        Expression::TupleAccess(access) => is_total_expr(&access.tuple),
        Expression::MemberAccess(access) => is_total_expr(&access.inner),
        Expression::Unary(unary) => {
            matches!(
                unary.op,
                UnaryOperation::Not
                    | UnaryOperation::AbsWrapped
                    | UnaryOperation::Double
                    | UnaryOperation::Square
                    | UnaryOperation::ToXCoordinate
                    | UnaryOperation::ToYCoordinate
            ) && is_total_expr(&unary.receiver)
        }
        Expression::Binary(binary) => {
            matches!(
                binary.op,
                BinaryOperation::Eq
                    | BinaryOperation::Neq
                    | BinaryOperation::Lt
                    | BinaryOperation::Lte
                    | BinaryOperation::Gt
                    | BinaryOperation::Gte
                    | BinaryOperation::And
                    | BinaryOperation::Or
                    | BinaryOperation::BitwiseAnd
                    | BinaryOperation::BitwiseOr
                    | BinaryOperation::Xor
                    | BinaryOperation::Nand
                    | BinaryOperation::Nor
                    | BinaryOperation::AddWrapped
                    | BinaryOperation::SubWrapped
                    | BinaryOperation::MulWrapped
            ) && is_total_expr(&binary.left)
                && is_total_expr(&binary.right)
        }
        Expression::Ternary(ternary) => {
            is_total_expr(&ternary.condition) && is_total_expr(&ternary.if_true) && is_total_expr(&ternary.if_false)
        }
        // Checked arithmetic, division/remainder (even wrapped), shifts, casts, runtime array
        // indexing, calls, and intrinsics may halt or have side effects, so they must not be
        // hoisted across an enclosing guard.
        Expression::ArrayAccess(_)
        | Expression::Async(_)
        | Expression::Call(_)
        | Expression::Cast(_)
        | Expression::Composite(_)
        | Expression::DynamicOp(_)
        | Expression::Intrinsic(_) => false,
    }
}

fn unwrap_single_statement(mut stmt: &Statement) -> &Statement {
    while let Statement::Block(block) = stmt
        && block.statements.len() == 1
    {
        stmt = &block.statements[0];
    }
    stmt
}

fn is_empty_otherwise(otherwise: &Option<Box<Statement>>) -> bool {
    match otherwise.as_deref().map(unwrap_single_statement) {
        None => true,
        Some(Statement::Block(block)) => block.statements.is_empty(),
        _ => false,
    }
}

fn unwrap_single_statement_owned(mut stmt: Statement) -> Statement {
    loop {
        stmt = match stmt {
            Statement::Block(mut block) if block.statements.len() == 1 => {
                block.statements.pop().expect("length checked")
            }
            other => return other,
        };
    }
}

enum GuardTail {
    ReturnBlock(Vec<Statement>),
    Condition(Box<Expression>, Vec<Statement>),
}

fn substitute_expr(expr: &mut Expression, sym: Symbol, replacement: &Expression) {
    match expr {
        Expression::Path(path) if path.try_global_location().is_none() && path.identifier().name == sym => {
            *expr = replacement.clone();
        }
        Expression::Array(array) => {
            for elem in &mut array.elements {
                substitute_expr(elem, sym, replacement);
            }
        }
        Expression::Repeat(repeat) => {
            substitute_expr(&mut repeat.expr, sym, replacement);
            substitute_expr(&mut repeat.count, sym, replacement);
        }
        Expression::Tuple(tuple) => {
            for elem in &mut tuple.elements {
                substitute_expr(elem, sym, replacement);
            }
        }
        Expression::TupleAccess(access) => substitute_expr(&mut access.tuple, sym, replacement),
        Expression::MemberAccess(access) => substitute_expr(&mut access.inner, sym, replacement),
        Expression::Unary(unary) => substitute_expr(&mut unary.receiver, sym, replacement),
        Expression::Binary(binary) => {
            substitute_expr(&mut binary.left, sym, replacement);
            substitute_expr(&mut binary.right, sym, replacement);
        }
        Expression::Ternary(ternary) => {
            substitute_expr(&mut ternary.condition, sym, replacement);
            substitute_expr(&mut ternary.if_true, sym, replacement);
            substitute_expr(&mut ternary.if_false, sym, replacement);
        }
        _ => {}
    }
}

/// Collects the names a statement defines, recursively. Definitions are the only def sites at
/// this stage — assignments no longer exist post-SSA.
fn defs_of(statement: &Statement) -> Vec<Symbol> {
    match statement {
        Statement::Definition(def) => match &def.place {
            DefinitionPlace::Single(identifier) => vec![identifier.name],
            DefinitionPlace::Multiple(identifiers) => identifiers.iter().map(|i| i.name).collect(),
        },
        Statement::Block(block) => block.statements.iter().flat_map(defs_of).collect(),
        Statement::Conditional(conditional) => {
            let mut defs: Vec<Symbol> = conditional.then.statements.iter().flat_map(defs_of).collect();
            if let Some(otherwise) = &conditional.otherwise {
                defs.extend(defs_of(otherwise));
            }
            defs
        }
        _ => Vec::new(),
    }
}

/// Returns `true` if any of the statements is or contains a `ReturnStatement`.
fn statements_contain_return(statements: &[Statement]) -> bool {
    statements.iter().any(statement_contains_return)
}

fn statement_contains_return(statement: &Statement) -> bool {
    match statement {
        Statement::Return(_) => true,
        Statement::Block(block) => statements_contain_return(&block.statements),
        Statement::Conditional(conditional) => conditional_contains_return(conditional),
        _ => false,
    }
}

fn conditional_contains_return(conditional: &ConditionalStatement) -> bool {
    statements_contain_return(&conditional.then.statements)
        || conditional.otherwise.as_ref().is_some_and(|s| statement_contains_return(s))
}
