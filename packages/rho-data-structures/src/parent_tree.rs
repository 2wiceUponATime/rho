use std::{
    marker::PhantomData,
    mem,
    ops::{Index, IndexMut},
};

use derive_where::derive_where;
use nonmax::NonMaxU32;
use rho_macros::ConstDefault;

#[derive_where(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key<T>(NonMaxU32, PhantomData<fn() -> T>);

impl<T> Key<T> {
    pub const fn new(value: u32) -> Option<Self> {
        match NonMaxU32::new(value) {
            Some(x) => Some(Self(x, PhantomData)),
            None => None,
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        index.try_into().ok().and_then(Self::new)
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

#[derive(Default, ConstDefault)]
#[const_default(new)]
pub struct ParentTree<T> {
    items: Vec<(T, Option<Key<T>>)>,
}

impl<T> ParentTree<T> {
    pub fn push(&mut self, item: T, parent: Option<Key<T>>) -> Key<T> {
        let idx = self.items.len();
        self.items.push((item, parent));
        idx.try_into()
            .ok()
            .and_then(Key::new)
            .expect("ParentTree overflow")
    }

    pub fn parent_of(&self, key: Key<T>) -> Option<Key<T>> {
        self.items[key.get() as usize].1
    }

    pub fn nodes_from(&self, start: Option<Key<T>>) -> impl Iterator<Item = &T> {
        NodesFrom {
            tree: self,
            position: start,
        }
    }

    pub fn entries_from(&self, start: Option<Key<T>>) -> impl Iterator<Item = (Key<T>, &T)> {
        EntriesFrom {
            tree: self,
            position: start,
        }
    }

    pub fn nodes(&self) -> usize {
        self.items.len()
    }

    pub fn last(&self) -> Option<Key<T>> {
        self.items.len().checked_sub(1).and_then(Key::from_index)
    }

    pub fn compact(&mut self, roots: impl IntoIterator<Item = Key<T>>) -> Remap<T> {
        let mut remap = Remap(vec![None; self.items.len()]);
        let mut chain = vec![];
        let mut old = OldItems::new(mem::take(&mut self.items));

        for root in roots {
            chain.clear();
            let mut current = Some(root);
            while let Some(key) = current {
                if remap[key].is_some() {
                    break;
                }
                chain.push(key);
                current = old.parent_of(key);
            }
            for &key in chain.iter().rev() {
                let parent = old.parent_of(key).and_then(|p| remap[p]);
                let new_key = Key::from_index(self.items.len()).unwrap();
                self.items.push((old.take(key), parent));
                *remap.index_mut(key) = Some(new_key);
            }
        }

        remap
    }
}

struct OldItems<T>(Vec<(Option<T>, Option<Key<T>>)>);

impl<T> OldItems<T> {
    pub fn new(items: Vec<(T, Option<Key<T>>)>) -> Self {
        Self(items.into_iter().map(|(k, p)| (Some(k), p)).collect())
    }

    pub fn parent_of(&self, key: Key<T>) -> Option<Key<T>> {
        self.0[key.get() as usize].1
    }

    pub fn take(&mut self, key: Key<T>) -> T {
        self.0[key.get() as usize]
            .0
            .take()
            .expect("item moved twice")
    }
}

impl<T> Index<Key<T>> for ParentTree<T> {
    type Output = T;

    fn index(&self, index: Key<T>) -> &Self::Output {
        &self.items[index.get() as usize].0
    }
}
impl<T> IndexMut<Key<T>> for ParentTree<T> {
    fn index_mut(&mut self, index: Key<T>) -> &mut Self::Output {
        &mut self.items[index.get() as usize].0
    }
}

pub struct NodesFrom<'a, T> {
    tree: &'a ParentTree<T>,
    position: Option<Key<T>>,
}

impl<'a, T> Iterator for NodesFrom<'a, T> {
    type Item = &'a T;

    fn next(&mut self) -> Option<Self::Item> {
        let key = self.position?;
        self.position = self.tree.parent_of(key);
        Some(&self.tree[key])
    }
}

pub struct EntriesFrom<'a, T> {
    tree: &'a ParentTree<T>,
    position: Option<Key<T>>,
}

impl<'a, T> Iterator for EntriesFrom<'a, T> {
    type Item = (Key<T>, &'a T);

    fn next(&mut self) -> Option<Self::Item> {
        let key = self.position?;
        self.position = self.tree.parent_of(key);
        Some((key, &self.tree[key]))
    }
}

pub struct Remap<T>(Vec<Option<Key<T>>>);

impl<T> Remap<T> {
    fn index_mut(&mut self, index: Key<T>) -> &mut Option<Key<T>> {
        &mut self.0[index.get() as usize]
    }
}

impl<T> Index<Key<T>> for Remap<T> {
    type Output = Option<Key<T>>;

    fn index(&self, index: Key<T>) -> &Self::Output {
        &self.0[index.get() as usize]
    }
}
