mod private {
    pub trait Sealed {}
}

pub trait BoolExt: private::Sealed {
    fn then_or_default<T: Default>(self, value: T) -> T;
}

impl private::Sealed for bool {}
impl BoolExt for bool {
    fn then_or_default<T: Default>(self, t: T) -> T {
        self.then_some(t).unwrap_or_default()
    }
}
