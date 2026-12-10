use std::fmt::{self, Debug};

use crate::DebugWith;

pub struct DebugList<T>(pub T);

impl<T: Clone + IntoIterator> fmt::Debug for DebugList<T>
where
    T::Item: Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.clone()).finish()
    }
}

impl<Ctx, T: Clone + IntoIterator> DebugWith<Ctx> for DebugList<T>
where
    T::Item: DebugWith<Ctx>,
{
    fn fmt(&self, ctx: &Ctx, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        for item in self.0.clone() {
            list.entry(&item.debug(ctx));
        }
        list.finish()
    }
}
