//! Bindings: one action for every form field (TCA `BindingAction` and `BindingReducer`), so a sheet with ten fields has one action
//! variant, not ten.
//!
//! ```ignore
//! enum Action { Binding(BindingAction<State>), Create, .. }
//! // in the view, when the name field changes:
//! store.send(Action::Binding(binding!(State, name, text)));
//! // in the reducer:
//! let reducer = BindingReducer::new(|a: &Action| match a { Action::Binding(b) => Some(b), _ => None })
//!     .then(Reduce::new(|state, action| { .. }));
//! // in a test:
//! store.send(Action::Binding(binding!(State, name, "web".into())), |s| s.name = "web".into());
//! ```

use crate::compose::Reducer;
use crate::effect::Effect;
use std::any::Any;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

trait DynValue: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn eq_dyn(&self, other: &dyn DynValue) -> bool;
    fn debug_dyn(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}
impl<V: PartialEq + fmt::Debug + Send + Sync + 'static> DynValue for V {
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn eq_dyn(&self, other: &dyn DynValue) -> bool {
        other
            .as_any()
            .downcast_ref::<V>()
            .is_some_and(|o| o == self)
    }
    fn debug_dyn(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// "Set this field of the state to this value". Equal when the field name and the value are equal.
pub struct BindingAction<S> {
    field: &'static str,
    value: Arc<dyn DynValue>,
    apply: Arc<dyn Fn(&mut S) + Send + Sync>,
}

impl<S> Clone for BindingAction<S> {
    fn clone(&self) -> Self {
        BindingAction {
            field: self.field,
            value: self.value.clone(),
            apply: self.apply.clone(),
        }
    }
}
impl<S> PartialEq for BindingAction<S> {
    fn eq(&self, other: &Self) -> bool {
        self.field == other.field && self.value.eq_dyn(&*other.value)
    }
}
impl<S> fmt::Debug for BindingAction<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BindingAction({} = ", self.field)?;
        self.value.debug_dyn(f)?;
        write!(f, ")")
    }
}

impl<S: 'static> BindingAction<S> {
    /// Usually through [`binding!`](crate::binding!).
    pub fn set<V: Clone + PartialEq + fmt::Debug + Send + Sync + 'static>(
        field: &'static str,
        value: V,
        set: fn(&mut S, V),
    ) -> Self {
        let v = value.clone();
        BindingAction {
            field,
            value: Arc::new(value),
            apply: Arc::new(move |s| set(s, v.clone())),
        }
    }

    pub fn field(&self) -> &'static str {
        self.field
    }

    /// Writes the value into the state.
    pub fn apply(&self, state: &mut S) {
        (self.apply)(state)
    }
}

/// `binding!(State, field, value)`: a [`BindingAction`] that sets `state.field = value`.
#[macro_export]
macro_rules! binding {
    ($state:ty, $field:ident, $value:expr) => {
        $crate::binding::BindingAction::<$state>::set(
            stringify!($field),
            $value,
            |s: &mut $state, v| s.$field = v,
        )
    };
}

/// Applies binding actions to the state, before the rest of the reducer sees the action (TCA `BindingReducer`).
pub struct BindingReducer<S, A> {
    peek: fn(&A) -> Option<&BindingAction<S>>,
    _marker: PhantomData<fn(S, A)>,
}

impl<S, A> BindingReducer<S, A> {
    pub fn new(peek: fn(&A) -> Option<&BindingAction<S>>) -> Self {
        BindingReducer {
            peek,
            _marker: PhantomData,
        }
    }
}

impl<S: 'static, A: Send + 'static> Reducer for BindingReducer<S, A> {
    type State = S;
    type Action = A;
    fn reduce(&self, state: &mut S, action: A) -> Effect<A> {
        if let Some(b) = (self.peek)(&action) {
            b.apply(state);
        }
        Effect::None
    }
}
