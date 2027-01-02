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

use leo_ast::{NodeID, Type};

use std::cell::RefCell;
use std::collections::HashMap;

/// Sentinel marking an unoccupied slot in the dense array. Interned [`Type`] handles are assigned
/// sequentially from `0`, so `u32::MAX` is never a valid handle.
const EMPTY: u32 = u32::MAX;

/// Maximum gap between the dense array's length and an inserted [`NodeID`] before falling back to
/// the sparse map. Keeps normal sequential AST IDs densely packed while preventing synthetic large
/// IDs from over-allocating the dense vector.
const SPARSE_GAP_THRESHOLD: usize = 1024;

/// A mapping between node IDs and their canonical [`Type`] handles.
#[derive(Debug, Default, Clone)]
pub struct TypeTable {
    /// The inner table.
    /// `RefCell` is used here to avoid `&mut` all over the compiler.
    inner: RefCell<TypeTableInner>,
}

#[derive(Debug, Default, Clone)]
struct TypeTableInner {
    /// Direct-indexed dense storage for sequential AST [`NodeID`]s (`4` bytes per slot).
    dense: Vec<u32>,
    /// Lazily populated fallback for non-sequential or out-of-range [`NodeID`]s.
    sparse: HashMap<NodeID, Type>,
}

impl TypeTable {
    /// Gets an entry from the table.
    #[inline]
    pub fn get(&self, index: &NodeID) -> Option<Type> {
        let idx = *index;
        let inner = self.inner.borrow();
        if let Ok(i) = u32::try_from(idx)
            && let Some(&raw) = inner.dense.get(i as usize)
        {
            if raw != EMPTY {
                return Some(Type::from_index(raw));
            }
            return if inner.sparse.is_empty() { None } else { inner.sparse.get(&idx).copied() };
        }
        if inner.sparse.is_empty() { None } else { inner.sparse.get(&idx).copied() }
    }

    /// Inserts an entry into the table.
    #[inline]
    pub fn insert(&self, index: NodeID, value: Type) {
        let raw = value.index() as u32;
        debug_assert_ne!(raw, EMPTY);
        let mut inner = self.inner.borrow_mut();
        if let Ok(i) = u32::try_from(index) {
            let slot = i as usize;
            if slot <= inner.dense.len().saturating_add(SPARSE_GAP_THRESHOLD) {
                if slot >= inner.dense.len() {
                    let new_len = (slot + 1).max(inner.dense.len().saturating_mul(2)).max(256);
                    inner.dense.resize(new_len, EMPTY);
                }
                inner.dense[slot] = raw;
                return;
            }
        }
        inner.sparse.insert(index, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_insert_get_and_overwrite() {
        let table = TypeTable::default();
        assert_eq!(table.get(&0), None);
        table.insert(0, Type::U8);
        table.insert(1, Type::BOOLEAN);
        table.insert(5, Type::FIELD);
        assert_eq!(table.get(&0), Some(Type::U8));
        assert_eq!(table.get(&1), Some(Type::BOOLEAN));
        assert_eq!(table.get(&2), None);
        assert_eq!(table.get(&5), Some(Type::FIELD));

        table.insert(1, Type::U128);
        assert_eq!(table.get(&1), Some(Type::U128));
    }

    #[test]
    fn sparse_fallback_and_dense_growth() {
        let table = TypeTable::default();
        table.insert(0, Type::U32);
        let far_id: NodeID = 1_000_000;
        table.insert(far_id, Type::ADDRESS);
        assert_eq!(table.get(&0), Some(Type::U32));
        assert_eq!(table.get(&500), None);
        assert_eq!(table.get(&far_id), Some(Type::ADDRESS));

        table.insert(far_id, Type::SIGNATURE);
        assert_eq!(table.get(&far_id), Some(Type::SIGNATURE));

        let huge_id: NodeID = (u32::MAX as usize) + 42;
        table.insert(huge_id, Type::GROUP);
        assert_eq!(table.get(&huge_id), Some(Type::GROUP));
        assert_eq!(table.get(&(huge_id + 1)), None);
    }

    #[test]
    fn clone_is_independent() {
        let table = TypeTable::default();
        table.insert(10, Type::U64);
        let copy = table.clone();
        table.insert(10, Type::I64);
        assert_eq!(table.get(&10), Some(Type::I64));
        assert_eq!(copy.get(&10), Some(Type::U64));
    }
}
