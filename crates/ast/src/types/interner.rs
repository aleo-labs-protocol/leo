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

//! Per-session arena assigning each canonical [`TypeKind`] a stable [`Type`] handle. Ground
//! variants are pre-interned at fixed ids ([`Type::ADDRESS`] etc.); id 0 is [`Type::ERR`], so
//! `Type::default()` is the error sentinel.

use crate::{Canonicalize, IntegerType, TypeKind};

use fxhash::FxBuildHasher;
use indexmap::IndexSet;
use std::cell::RefCell;

/// Canonical type identity. `Copy`, id-equality. Ground variants are pre-interned at fixed
/// positions so `Type::ADDRESS`, `Type::U32`, etc. are `const`. For the source-shaped view,
/// see [`crate::TypeNode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Type(u32);

impl Type {
    pub const ADDRESS: Type = Type(1);
    pub const BOOLEAN: Type = Type(2);
    pub const DYN_RECORD: Type = Type(11);
    // Every `TypeInterner::new()` pre-fills these in this exact order.
    pub const ERR: Type = Type(0);
    pub const FIELD: Type = Type(3);
    pub const GROUP: Type = Type(4);
    pub const I128: Type = Type(21);
    pub const I16: Type = Type(18);
    pub const I32: Type = Type(19);
    pub const I64: Type = Type(20);
    pub const I8: Type = Type(17);
    pub const IDENTIFIER: Type = Type(10);
    pub const NUMERIC: Type = Type(9);
    pub const NUM_PREINTERNED: u32 = 22;
    pub const SCALAR: Type = Type(5);
    pub const SIGNATURE: Type = Type(6);
    pub const STRING: Type = Type(7);
    pub const U128: Type = Type(16);
    pub const U16: Type = Type(13);
    pub const U32: Type = Type(14);
    pub const U64: Type = Type(15);
    pub const U8: Type = Type(12);
    pub const UNIT: Type = Type(8);

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Reconstructs a [`Type`] handle from its raw interned index.
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        Self(index)
    }
}

/// `IndexSet` of canonical [`TypeKind`] keys; the insertion index is the [`Type`].
pub struct TypeInterner {
    storage: RefCell<IndexSet<TypeKind, FxBuildHasher>>,
}

impl TypeInterner {
    /// The pre-intern order MUST match the `Type::*` consts; `assert_preintern_layout` guards it.
    pub fn new() -> Self {
        let preintern = [
            TypeKind::Err,
            TypeKind::Address,
            TypeKind::Boolean,
            TypeKind::Field,
            TypeKind::Group,
            TypeKind::Scalar,
            TypeKind::Signature,
            TypeKind::String,
            TypeKind::Unit,
            TypeKind::Numeric,
            TypeKind::Identifier,
            TypeKind::DynRecord,
            TypeKind::Integer(IntegerType::U8),
            TypeKind::Integer(IntegerType::U16),
            TypeKind::Integer(IntegerType::U32),
            TypeKind::Integer(IntegerType::U64),
            TypeKind::Integer(IntegerType::U128),
            TypeKind::Integer(IntegerType::I8),
            TypeKind::Integer(IntegerType::I16),
            TypeKind::Integer(IntegerType::I32),
            TypeKind::Integer(IntegerType::I64),
            TypeKind::Integer(IntegerType::I128),
        ];
        let mut storage: IndexSet<TypeKind, FxBuildHasher> =
            IndexSet::with_capacity_and_hasher(64, FxBuildHasher::default());
        for d in preintern {
            storage.insert(d);
        }
        assert_eq!(storage.len(), Type::NUM_PREINTERNED as usize);
        Self { storage: RefCell::new(storage) }
    }

    /// Fast path mapping the 22 pre-interned ground variants directly to their `const` [`Type`]
    /// handles without cloning, canonicalizing, borrowing `RefCell`, or hashing.
    #[inline]
    const fn preinterned(data: &TypeKind) -> Option<Type> {
        const INTEGERS: [Type; 10] = [
            Type::U8,
            Type::U16,
            Type::U32,
            Type::U64,
            Type::U128,
            Type::I8,
            Type::I16,
            Type::I32,
            Type::I64,
            Type::I128,
        ];
        match data {
            TypeKind::Err => Some(Type::ERR),
            TypeKind::Address => Some(Type::ADDRESS),
            TypeKind::Boolean => Some(Type::BOOLEAN),
            TypeKind::Field => Some(Type::FIELD),
            TypeKind::Group => Some(Type::GROUP),
            TypeKind::Scalar => Some(Type::SCALAR),
            TypeKind::Signature => Some(Type::SIGNATURE),
            TypeKind::String => Some(Type::STRING),
            TypeKind::Unit => Some(Type::UNIT),
            TypeKind::Numeric => Some(Type::NUMERIC),
            TypeKind::Identifier => Some(Type::IDENTIFIER),
            TypeKind::DynRecord => Some(Type::DYN_RECORD),
            TypeKind::Integer(int_ty) => {
                let idx = *int_ty as u8 as usize;
                if idx < INTEGERS.len() { Some(INTEGERS[idx]) } else { None }
            }
            _ => None,
        }
    }

    /// Fast conservative check for whether `data` is already in canonical form (zero spans/IDs
    /// and canonical children), allowing cache misses to skip redundant `canonicalize()` reallocations.
    fn is_already_canonical(data: &TypeKind) -> bool {
        match data {
            TypeKind::Err
            | TypeKind::Address
            | TypeKind::Boolean
            | TypeKind::Field
            | TypeKind::Group
            | TypeKind::Integer(_)
            | TypeKind::Identifier
            | TypeKind::DynRecord
            | TypeKind::Scalar
            | TypeKind::Signature
            | TypeKind::String
            | TypeKind::Numeric
            | TypeKind::Unit => true,
            TypeKind::Optional(opt) => Self::is_already_canonical(&opt.inner),
            TypeKind::Vector(vec_ty) => Self::is_already_canonical(&vec_ty.element_type),
            TypeKind::Array(arr) => {
                Self::is_already_canonical(&arr.element_type)
                    && matches!(
                        arr.length.as_ref(),
                        crate::Expression::Literal(lit)
                            if lit.span == leo_span::Span::default() && lit.id == crate::NodeID::default()
                    )
            }
            TypeKind::Tuple(tup) => tup.elements().iter().all(Self::is_already_canonical),
            TypeKind::Composite(comp) => {
                comp.path.user_program().is_none()
                    && comp.path.qualifier().is_empty()
                    && comp.path.identifier().span == leo_span::Span::default()
                    && comp.path.identifier().id == crate::NodeID::default()
                    && comp.path.span == leo_span::Span::default()
                    && comp.path.id == crate::NodeID::default()
                    && comp.const_arguments.is_empty()
            }
            _ => false,
        }
    }

    /// `&self`, not `&mut`, so callers can intern mid-expression without restructuring borrows.
    #[inline]
    pub fn intern(&self, data: &TypeKind) -> Type {
        if let Some(ty) = Self::preinterned(data) {
            return ty;
        }
        // Fast path for already-interned non-ground types: avoids cloning, canonicalizing, and
        // dropping heap-allocated `Box`/`Vec` children on cache hits.
        if let Some(idx) = self.storage.borrow().get_index_of(data) {
            return Type(idx as u32);
        }
        let canonical = if Self::is_already_canonical(data) { data.clone() } else { data.clone().canonicalize() };
        let mut s = self.storage.borrow_mut();
        let (idx, _) = s.insert_full(canonical);
        Type(idx as u32)
    }

    /// Resolve a canonical [`Type`] handle back to a cloned [`TypeKind`]. Panics if `ty`
    /// is not a valid handle for this interner (shouldn't happen in practice — see
    /// [`Type::default`] which uses the pre-interned `Type::ERR`).
    #[inline]
    pub fn resolve(&self, ty: Type) -> TypeKind {
        let storage = self.storage.borrow();
        storage.get_index(ty.index()).expect("Invalid Type handle").clone()
    }
}

impl Default for TypeInterner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn err_is_pre_interned_at_id_zero() {
        let i = TypeInterner::new();
        assert_eq!(i.intern(&TypeKind::Err), Type::ERR);
        assert_eq!(Type::ERR.index(), 0);
    }

    /// If this fails, the pre-intern order in `TypeInterner::new` and the `Type::*` consts
    /// have fallen out of sync.
    #[test]
    fn assert_preintern_layout() {
        let i = TypeInterner::new();
        assert_eq!(i.intern(&TypeKind::Err), Type::ERR);
        assert_eq!(i.intern(&TypeKind::Address), Type::ADDRESS);
        assert_eq!(i.intern(&TypeKind::Boolean), Type::BOOLEAN);
        assert_eq!(i.intern(&TypeKind::Field), Type::FIELD);
        assert_eq!(i.intern(&TypeKind::Group), Type::GROUP);
        assert_eq!(i.intern(&TypeKind::Scalar), Type::SCALAR);
        assert_eq!(i.intern(&TypeKind::Signature), Type::SIGNATURE);
        assert_eq!(i.intern(&TypeKind::String), Type::STRING);
        assert_eq!(i.intern(&TypeKind::Unit), Type::UNIT);
        assert_eq!(i.intern(&TypeKind::Numeric), Type::NUMERIC);
        assert_eq!(i.intern(&TypeKind::Identifier), Type::IDENTIFIER);
        assert_eq!(i.intern(&TypeKind::DynRecord), Type::DYN_RECORD);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::U8)), Type::U8);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::U16)), Type::U16);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::U32)), Type::U32);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::U64)), Type::U64);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::U128)), Type::U128);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::I8)), Type::I8);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::I16)), Type::I16);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::I32)), Type::I32);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::I64)), Type::I64);
        assert_eq!(i.intern(&TypeKind::Integer(IntegerType::I128)), Type::I128);
        assert_eq!(i.storage.borrow().len() as u32, Type::NUM_PREINTERNED);
    }

    #[test]
    fn intern_is_idempotent() {
        let i = TypeInterner::new();
        let a = i.intern(&TypeKind::Field);
        let b = i.intern(&TypeKind::Field);
        assert_eq!(a, b);
    }

    #[test]
    fn distinct_data_gets_distinct_ids() {
        let i = TypeInterner::new();
        let a = i.intern(&TypeKind::Field);
        let b = i.intern(&TypeKind::Boolean);
        assert_ne!(a, b);
    }

    #[test]
    fn default_id_is_err() {
        assert_eq!(Type::default(), Type::ERR);
    }

    #[test]
    fn preinterned_matches_storage() {
        let i = TypeInterner::new();
        for raw in 0..Type::NUM_PREINTERNED {
            let handle = Type::from_index(raw);
            let resolved = i.resolve(handle);
            assert_eq!(TypeInterner::preinterned(&resolved), Some(handle));
            assert_eq!(resolved, i.storage.borrow().get_index(raw as usize).unwrap().clone());
        }
        let opt = TypeKind::Optional(crate::OptionalType { inner: Box::new(TypeKind::Boolean) });
        assert_eq!(TypeInterner::preinterned(&opt), None);
        let handle = i.intern(&opt);
        assert_eq!(handle.index() as u32, Type::NUM_PREINTERNED);
        assert_eq!(TypeInterner::preinterned(&i.resolve(handle)), None);
    }

    #[test]
    fn non_ground_canonical_and_non_canonical_deduplicate() {
        let i = TypeInterner::new();
        let canonical_arr = TypeKind::Array(crate::ArrayType {
            element_type: Box::new(TypeKind::Integer(IntegerType::U32)),
            length: Box::new(crate::Expression::Literal(crate::Literal {
                variant: crate::LiteralVariant::Integer(IntegerType::U32, "4".into()),
                span: leo_span::Span::default(),
                id: crate::NodeID::default(),
            })),
        });
        let non_canonical_arr = TypeKind::Array(crate::ArrayType {
            element_type: Box::new(TypeKind::Integer(IntegerType::U32)),
            length: Box::new(crate::Expression::Literal(crate::Literal {
                variant: crate::LiteralVariant::Integer(IntegerType::U32, "4".into()),
                span: leo_span::Span::dummy(),
                id: 42,
            })),
        });
        assert!(TypeInterner::is_already_canonical(&canonical_arr));
        assert!(!TypeInterner::is_already_canonical(&non_canonical_arr));

        let h1 = i.intern(&non_canonical_arr);
        let h2 = i.intern(&canonical_arr);
        let h3 = i.intern(&canonical_arr);
        assert_eq!(h1, h2);
        assert_eq!(h2, h3);
        assert_eq!(i.resolve(h1), canonical_arr);
    }
}
