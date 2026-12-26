//! Tree normalization for the block child rules.
//!
//! Normalization runs on the parts of the tree marked dirty by a transaction.
//! Each pass enforces `ChildrenRule::{None, Any, Single}` bottom-up and marks
//! the parent of a changed block so the following pass can react to children
//! that were created or moved.

use std::mem;

use crate::model::{Block, BlockId, ChildrenRule, Document, Path, Schema};

use super::transaction::DirtySet;

/// Maximum number of normalization passes before the loop stops in debug builds.
const MAX_PASSES: usize = 32;

/// Normalize the whole document, returning whether the tree changed.
pub(super) fn normalize_all(doc: &mut Document, schema: &Schema) -> bool {
    let mut dirty = DirtySet::default();
    dirty.root = true;
    normalize_dirty(doc, schema, dirty)
}

/// Normalize the blocks in `dirty`, returning whether the tree changed.
pub(super) fn normalize_dirty(doc: &mut Document, schema: &Schema, mut dirty: DirtySet) -> bool {
    let mut changed_any = false;

    for pass in 0..MAX_PASSES {
        let mut next = DirtySet::default();
        let mut changed = false;

        if dirty.root {
            changed |= normalize_roots(doc, schema, &mut next);
            dirty.blocks.clear();
        }

        for id in mem::take(&mut dirty.blocks) {
            changed |= normalize_block_at(doc, schema, id, &mut next);
        }

        changed_any |= changed;
        if next.is_empty() {
            return changed_any;
        }
        if pass + 1 == MAX_PASSES {
            debug_assert!(false, "normalize_dirty did not settle");
            return changed_any;
        }
        dirty = next;
    }

    changed_any
}

/// Normalize every top-level block.
fn normalize_roots(doc: &mut Document, schema: &Schema, next: &mut DirtySet) -> bool {
    let mut changed = false;
    let mut normalized = Vec::new();

    for mut block in mem::take(&mut doc.blocks) {
        let detached = normalize_block(&mut block, schema, &mut changed);
        normalized.push(block);
        normalized.extend(detached);
    }

    if normalized.is_empty() {
        normalized.push(Block::new(BlockId::new(), schema.default_kind()));
        changed = true;
    }

    doc.blocks = normalized;
    if changed {
        next.root = true;
    }
    changed
}

/// Normalize the subtree of one block, leaving its parent marked when the block
/// changed.
fn normalize_block_at(
    doc: &mut Document,
    schema: &Schema,
    id: BlockId,
    next: &mut DirtySet,
) -> bool {
    let Some(path) = doc.path_of(id) else {
        return false;
    };
    let parent = doc.parent_of(id);
    let Some(mut block) = take_block_at(&mut doc.blocks, &path) else {
        return false;
    };

    let mut changed = false;
    let detached = normalize_block(&mut block, schema, &mut changed);
    insert_block_at(&mut doc.blocks, &path, block, detached);

    if changed {
        match parent {
            Some(parent) => {
                next.blocks.insert(parent);
            }
            None => {
                next.root = true;
            }
        }
    }

    changed
}

/// Enforce the child rule on `block` and all its descendants, returning the
/// children detached from a `Single` slot or a `None` block.
fn normalize_block(block: &mut Block, schema: &Schema, changed: &mut bool) -> Vec<Block> {
    let mut kept = Vec::new();
    for mut child in mem::take(&mut block.children) {
        let detached = normalize_block(&mut child, schema, changed);
        kept.push(child);
        kept.extend(detached);
    }

    match schema.children_rule(block.kind()) {
        ChildrenRule::None => {
            if !kept.is_empty() {
                *changed = true;
            }
            kept
        }
        ChildrenRule::Any => {
            block.children = kept;
            Vec::new()
        }
        ChildrenRule::Single(required) => {
            let mut accepted = None;
            let mut rejected = Vec::new();

            for child in kept {
                if accepted.is_none() && child.kind() == required {
                    accepted = Some(child);
                } else {
                    rejected.push(child);
                }
            }

            let child = match accepted {
                Some(child) => child,
                None => {
                    *changed = true;
                    Block::new(BlockId::new(), required)
                }
            };

            if !rejected.is_empty() {
                *changed = true;
            }

            block.children = vec![child];
            rejected
        }
    }
}

/// The block at `path`, mutably.
fn block_at_path_mut<'a>(blocks: &'a mut [Block], path: &[usize]) -> Option<&'a mut Block> {
    let (first, rest) = path.split_first()?;
    let mut block = blocks.get_mut(*first)?;
    for index in rest {
        block = block.children.get_mut(*index)?;
    }
    Some(block)
}

/// The mutable child list named by `parent_path`; an empty path is the root list.
fn siblings_at_path_mut<'a>(
    blocks: &'a mut Vec<Block>,
    parent_path: &[usize],
) -> Option<&'a mut Vec<Block>> {
    if parent_path.is_empty() {
        return Some(blocks);
    }
    let parent = block_at_path_mut(blocks, parent_path)?;
    Some(&mut parent.children)
}

/// Remove the block at `path` from the tree.
fn take_block_at(blocks: &mut Vec<Block>, path: &Path) -> Option<Block> {
    let (index, parent_path) = path.split_last()?;
    let siblings = siblings_at_path_mut(blocks, parent_path)?;
    (index < &siblings.len()).then(|| siblings.remove(*index))
}

/// Put `block` back at `path` and insert its detached children right after it.
fn insert_block_at(blocks: &mut Vec<Block>, path: &Path, block: Block, detached: Vec<Block>) {
    let Some((index, parent_path)) = path.split_last() else {
        return;
    };
    let Some(siblings) = siblings_at_path_mut(blocks, parent_path) else {
        return;
    };
    let at = (*index).min(siblings.len());
    siblings.insert(at, block);
    for (offset, child) in detached.into_iter().enumerate() {
        siblings.insert(at + 1 + offset, child);
    }
}
