use easy_ext::ext;

mod private {
    pub trait Sealed {}
    impl Sealed for bool {}
}

#[ext(BoolExt)]
pub impl bool
where
    Self: private::Sealed,
{
    fn then_some_or_default<T: Default>(self, t: T) -> T {
        if self { t } else { T::default() }
    }
}
