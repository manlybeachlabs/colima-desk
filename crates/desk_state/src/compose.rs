//! Composition: reducers as values and the ways to combine them (TCA `Reducer`, `Reduce`, `Scope`, `ifLet`, `forEach`, `@Presents`).
//!
//! A [`Reducer`] changes a state for an action and returns an [`Effect`]. A page reducer written as
//! `fn reduce(&mut State, Action) -> Vec<Effect<Action>>` is a reducer too: wrap it with [`Reduce::new`].
//!
//! ```ignore
//! let body = Scope::new(|s: &mut Page| &mut s.filter, case_path!(Action::Filter), FilterReducer)   // child first
//!     .then(Reduce::new(page_logic))                                                                // then the page
//!     .if_let(|s| &mut s.detail, case_path!(Action::Detail), DetailReducer)                         // optional child
//!     .for_each(|s| &mut s.rows, case_path!(Action::Row), RowReducer)                               // identified children
//!     .presents(|s| &mut s.sheet, case_path!(Action::Sheet), SheetReducer);                         // a sheet
//! ```
//!
//! **Order.** `then` runs the left reducer, then the right. `if_let`, `for_each` and `presents` wrap the reducer they are called on: the
//! child runs first, then the parent (which sees the child's `Delegate` actions and the state the child left), then the cancellation of
//! child effects whose state is gone. Composed reducers clone the action once per step, so actions are `Clone`.
//!
//! **Delegate actions.** A child talks up with an `Action::Delegate(Delegate)` variant of its own (`Effect::send(Action::Delegate(..))`);
//! the parent matches `Action::Child(ChildAction::Delegate(d))`. A child never reaches into its parent.

use crate::effect::{CancelId, Effect};
use std::any::TypeId;
use std::collections::HashSet;
use std::fmt::{self, Debug};
use std::hash::Hash;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

// ---------------------------------------------------------------------------------------------------------------------------------
// Issues (TCA `reportIssue`): things that are wrong but not worth a panic in the app; a test store fails on them.
// ---------------------------------------------------------------------------------------------------------------------------------

thread_local! {
    static ISSUES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Reports a problem found while reducing (a child action for a child that is not there). Printed in debug builds; the test store
/// fails the test on it.
pub fn report_issue(message: String) {
    if cfg!(debug_assertions) {
        eprintln!("desk_state issue: {message}");
    }
    ISSUES.with(|i| {
        let mut i = i.borrow_mut();
        if i.len() < 64 {
            i.push(message);
        }
    });
}

pub(crate) fn take_issues() -> Vec<String> {
    ISSUES.with(|i| std::mem::take(&mut *i.borrow_mut()))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Reducer
// ---------------------------------------------------------------------------------------------------------------------------------

/// Changes a state for an action and says what to do next. Pure: no clock, no I/O, no random (those go through `Deps` in effects).
pub trait Reducer: Send + Sync + 'static {
    type State: 'static;
    type Action: Send + 'static;
    fn reduce(&self, state: &mut Self::State, action: Self::Action) -> Effect<Self::Action>;
}

type ReduceFn<S, A> = Box<dyn Fn(&mut S, A) -> Effect<A> + Send + Sync>;

/// A reducer from a function or closure (TCA `Reduce { state, action in ... }`). The function may return `Effect<A>` or
/// `Vec<Effect<A>>`.
pub struct Reduce<S, A> {
    f: ReduceFn<S, A>,
}

impl<S: 'static, A: Send + 'static> Reduce<S, A> {
    pub fn new<R: Into<Effect<A>>>(f: impl Fn(&mut S, A) -> R + Send + Sync + 'static) -> Self {
        Reduce {
            f: Box::new(move |s, a| f(s, a).into()),
        }
    }
}
impl<S: 'static, A: Send + 'static> Reducer for Reduce<S, A> {
    type State = S;
    type Action = A;
    fn reduce(&self, state: &mut S, action: A) -> Effect<A> {
        (self.f)(state, action)
    }
}

/// A reducer that does nothing (the child of an alert).
pub struct Empty<S, A>(PhantomData<fn(S, A)>);
impl<S, A> Empty<S, A> {
    pub fn new() -> Self {
        Empty(PhantomData)
    }
}
impl<S, A> Default for Empty<S, A> {
    fn default() -> Self {
        Self::new()
    }
}
impl<S: 'static, A: Send + 'static> Reducer for Empty<S, A> {
    type State = S;
    type Action = A;
    fn reduce(&self, _: &mut S, _: A) -> Effect<A> {
        Effect::None
    }
}

/// Two reducers in a row over the same state and action ([`ReducerExt::then`]).
pub struct Then<R1, R2>(R1, R2);
impl<R1, R2> Reducer for Then<R1, R2>
where
    R1: Reducer,
    R2: Reducer<State = R1::State, Action = R1::Action>,
    R1::Action: Clone,
{
    type State = R1::State;
    type Action = R1::Action;
    fn reduce(&self, state: &mut R1::State, action: R1::Action) -> Effect<R1::Action> {
        let a = self.0.reduce(state, action.clone());
        let b = self.1.reduce(state, action);
        Effect::merge([a, b])
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Case paths
// ---------------------------------------------------------------------------------------------------------------------------------

/// How a child action lives inside a parent action enum (TCA `CasePath`, `\.child`): put it in, look at it. Make one with
/// [`case_path!`](crate::case_path).
pub struct CasePath<P, C> {
    pub embed: fn(C) -> P,
    pub peek: fn(&P) -> Option<&C>,
}
impl<P, C> Clone for CasePath<P, C> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<P, C> Copy for CasePath<P, C> {}

impl<P, C> CasePath<P, C> {
    pub fn new(embed: fn(C) -> P, peek: fn(&P) -> Option<&C>) -> Self {
        CasePath { embed, peek }
    }
}

/// `case_path!(Action::Child)` for a variant `Child(ChildAction)`: a [`CasePath`] with `embed` and `peek`.
#[macro_export]
macro_rules! case_path {
    ($($path:ident)::+) => {
        $crate::compose::CasePath::new(
            |c| $($path)::+(c),
            |p| match p {
                $($path)::+(c) => Some(c),
                #[allow(unreachable_patterns)]
                _ => None,
            },
        )
    };
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Scope
// ---------------------------------------------------------------------------------------------------------------------------------

/// Runs a child reducer on a part of the parent state for the child's own actions (TCA `Scope(state:action:)`).
/// The parent's actions that are not the child's are ignored here; put the parent's own `Reduce` after it with `then`.
pub struct Scope<S, A, C: Reducer> {
    lens: fn(&mut S) -> &mut C::State,
    path: CasePath<A, C::Action>,
    child: C,
}
impl<S, A, C: Reducer> Scope<S, A, C> {
    pub fn new(lens: fn(&mut S) -> &mut C::State, path: CasePath<A, C::Action>, child: C) -> Self {
        Scope { lens, path, child }
    }
}
impl<S, A, C> Reducer for Scope<S, A, C>
where
    S: 'static,
    A: Send + 'static,
    C: Reducer,
    C::Action: Clone,
{
    type State = S;
    type Action = A;
    fn reduce(&self, state: &mut S, action: A) -> Effect<A> {
        match (self.path.peek)(&action) {
            Some(child_action) => self
                .child
                .reduce((self.lens)(state), child_action.clone())
                .map(self.path.embed),
            None => Effect::None,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// ifLet, forEach, presents: wrap a parent reducer
// ---------------------------------------------------------------------------------------------------------------------------------

/// Combinators on every reducer.
pub trait ReducerExt: Reducer + Sized {
    /// `self` then `other`.
    fn then<R: Reducer<State = Self::State, Action = Self::Action>>(
        self,
        other: R,
    ) -> Then<Self, R> {
        Then(self, other)
    }

    /// An optional child (the detail pane). Child actions reach the child while its state is `Some` (else an issue is reported),
    /// its effects are cancelled when the state becomes `None`.
    fn if_let<C>(
        self,
        lens: fn(&mut Self::State) -> &mut Option<C::State>,
        path: CasePath<Self::Action, C::Action>,
        child: C,
    ) -> IfLet<Self, C>
    where
        C: Reducer,
    {
        IfLet {
            parent: self,
            lens,
            path,
            child,
            tag: CancelId::new(IfLetTag(TypeId::of::<C>())),
        }
    }

    /// Identified children (rows). Child actions travel as [`IdAction`]; effects of a row are cancelled when the row goes.
    fn for_each<C>(
        self,
        lens: fn(&mut Self::State) -> &mut Vec<C::State>,
        path: CasePath<Self::Action, IdChildAction<C>>,
        child: C,
    ) -> ForEach<Self, C>
    where
        C: Reducer,
        C::State: Identified,
    {
        ForEach {
            parent: self,
            lens,
            path,
            child,
        }
    }

    /// A sheet or popover (TCA `ifLet(\.$child, action: \.child)` over `@Presents`). Child effects are cancelled when it is dismissed
    /// or replaced.
    fn presents<C>(
        self,
        lens: fn(&mut Self::State) -> &mut Presents<C::State>,
        path: CasePath<Self::Action, PresentationAction<C::Action>>,
        child: C,
    ) -> PresentsReducer<Self, C>
    where
        C: Reducer,
    {
        PresentsReducer {
            parent: self,
            lens,
            path,
            child,
            dismiss_after_action: false,
        }
    }

    /// An alert or confirmation dialog: like [`ReducerExt::presents`] with no child reducer, and the alert closes after the parent
    /// has seen the button's action (as in TCA).
    fn presents_alert<B>(
        self,
        lens: fn(&mut Self::State) -> &mut Presents<AlertState<B>>,
        path: CasePath<Self::Action, PresentationAction<B>>,
    ) -> PresentsReducer<Self, Empty<AlertState<B>, B>>
    where
        B: Clone + Send + Sync + 'static,
    {
        PresentsReducer {
            parent: self,
            lens,
            path,
            child: Empty::new(),
            dismiss_after_action: true,
        }
    }
}
impl<R: Reducer> ReducerExt for R {}

#[derive(Hash, PartialEq, Eq, Debug)]
struct IfLetTag(TypeId);
#[derive(Hash, PartialEq, Eq, Debug)]
struct ForEachTag(TypeId, CancelId);
#[derive(Hash, PartialEq, Eq, Debug)]
struct PresentationTag(u64);

/// See [`ReducerExt::if_let`].
pub struct IfLet<P: Reducer, C: Reducer> {
    parent: P,
    lens: fn(&mut P::State) -> &mut Option<C::State>,
    path: CasePath<P::Action, C::Action>,
    child: C,
    tag: CancelId,
}
impl<P, C> Reducer for IfLet<P, C>
where
    P: Reducer,
    C: Reducer,
    C::Action: Clone + Debug + Send,
{
    type State = P::State;
    type Action = P::Action;
    fn reduce(&self, state: &mut P::State, action: P::Action) -> Effect<P::Action> {
        let mut child_effect = Effect::None;
        if let Some(ca) = (self.path.peek)(&action).cloned() {
            match (self.lens)(state) {
                Some(cs) => {
                    child_effect = self.child.reduce(cs, ca).map(self.path.embed).tagged(&self.tag)
                }
                None => report_issue(format!(
                    "a child action reached an `if_let` whose child state is None (it was dismissed, or the action came too late): {ca:?}"
                )),
            }
        }
        let was_some = (self.lens)(state).is_some();
        let base = self.parent.reduce(state, action);
        let cancel = if was_some && (self.lens)(state).is_none() {
            Effect::CancelId(self.tag.clone())
        } else {
            Effect::None
        };
        Effect::merge([child_effect, base, cancel])
    }
}

/// A state that has an id inside a list (TCA `Identifiable`).
pub trait Identified {
    type Id: Clone + Eq + Hash + Debug + Send + Sync + 'static;
    fn id(&self) -> Self::Id;
}

/// The child action of a row, with its id (the type of `for_each`'s case path).
pub type IdChildAction<C> =
    IdAction<<<C as Reducer>::State as Identified>::Id, <C as Reducer>::Action>;

/// A child action with the id of the row it is for (TCA `IdentifiedAction`).
#[derive(Clone, Debug, PartialEq)]
pub struct IdAction<Id, A> {
    pub id: Id,
    pub action: A,
}

/// See [`ReducerExt::for_each`].
pub struct ForEach<P: Reducer, C: Reducer>
where
    C::State: Identified,
{
    parent: P,
    lens: fn(&mut P::State) -> &mut Vec<C::State>,
    path: CasePath<P::Action, IdChildAction<C>>,
    child: C,
}
impl<P, C> Reducer for ForEach<P, C>
where
    P: Reducer,
    C: Reducer,
    C::State: Identified,
    C::Action: Clone + Debug + Send,
{
    type State = P::State;
    type Action = P::Action;
    fn reduce(&self, state: &mut P::State, action: P::Action) -> Effect<P::Action> {
        let mut child_effect = Effect::None;
        if let Some(IdAction { id, action: ca }) = (self.path.peek)(&action).cloned() {
            let tag = CancelId::new(ForEachTag(TypeId::of::<C>(), CancelId::new(id.clone())));
            match (self.lens)(state).iter_mut().find(|r| r.id() == id) {
                Some(row) => {
                    let embed = self.path.embed;
                    child_effect = self
                        .child
                        .reduce(row, ca)
                        .map(move |a| embed(IdAction { id: id.clone(), action: a }))
                        .tagged(&tag);
                }
                None => report_issue(format!(
                    "a child action reached a `for_each` for a row that is not there ({id:?}): {ca:?}"
                )),
            }
        }
        let before: HashSet<<C::State as Identified>::Id> =
            (self.lens)(state).iter().map(Identified::id).collect();
        let base = self.parent.reduce(state, action);
        let after: HashSet<_> = (self.lens)(state).iter().map(Identified::id).collect();
        let mut effects = vec![child_effect, base];
        for gone in before.difference(&after) {
            effects.push(Effect::CancelId(CancelId::new(ForEachTag(
                TypeId::of::<C>(),
                CancelId::new(gone.clone()),
            ))));
        }
        Effect::merge(effects)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Presents
// ---------------------------------------------------------------------------------------------------------------------------------

static GENERATION: AtomicU64 = AtomicU64::new(1);

/// An optional child that is *presented*: a sheet, a popover, an alert (TCA `@Presents`). Equal when the contents are equal.
#[derive(Clone)]
pub struct Presents<S> {
    state: Option<S>,
    /// Which presentation this is; a new one gets a new number. Not part of equality.
    generation: u64,
}
impl<S> Default for Presents<S> {
    fn default() -> Self {
        Presents {
            state: None,
            generation: 0,
        }
    }
}
impl<S: PartialEq> PartialEq for Presents<S> {
    fn eq(&self, other: &Self) -> bool {
        self.state == other.state
    }
}
impl<S: Debug> Debug for Presents<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.state, f)
    }
}
impl<S> Presents<S> {
    pub fn none() -> Self {
        Self::default()
    }
    pub fn some(state: S) -> Self {
        Presents {
            state: Some(state),
            generation: GENERATION.fetch_add(1, Ordering::SeqCst),
        }
    }
    /// Presents `state` (a new presentation: effects of the previous one are cancelled).
    pub fn present(&mut self, state: S) {
        *self = Self::some(state);
    }
    pub fn dismiss(&mut self) {
        self.state = None;
    }
    pub fn is_presented(&self) -> bool {
        self.state.is_some()
    }
    pub fn as_ref(&self) -> Option<&S> {
        self.state.as_ref()
    }
    pub fn as_mut(&mut self) -> Option<&mut S> {
        self.state.as_mut()
    }
    fn generation(&self) -> Option<u64> {
        self.state.as_ref().map(|_| self.generation)
    }
}

/// The action of a presented child (TCA `PresentationAction`): the child's own, or "it was dismissed".
#[derive(Clone, Debug, PartialEq)]
pub enum PresentationAction<A> {
    Dismiss,
    Presented(A),
}

/// What an alert shows (TCA `AlertState`): a title, a message and buttons that each carry the action they send.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertState<A> {
    pub title: String,
    pub message: Option<String>,
    pub buttons: Vec<AlertButton<A>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRole {
    Default,
    Cancel,
    Destructive,
}
#[derive(Clone, Debug, PartialEq)]
pub struct AlertButton<A> {
    pub label: String,
    pub role: ButtonRole,
    /// What the button sends as `PresentationAction::Presented(action)`; none for a plain Cancel.
    pub action: Option<A>,
}
impl<A> AlertState<A> {
    pub fn new(title: impl Into<String>) -> Self {
        AlertState {
            title: title.into(),
            message: None,
            buttons: vec![],
        }
    }
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
    pub fn button(mut self, label: impl Into<String>, role: ButtonRole, action: Option<A>) -> Self {
        self.buttons.push(AlertButton {
            label: label.into(),
            role,
            action,
        });
        self
    }
}

/// See [`ReducerExt::presents`].
pub struct PresentsReducer<P: Reducer, C: Reducer> {
    parent: P,
    lens: fn(&mut P::State) -> &mut Presents<C::State>,
    path: CasePath<P::Action, PresentationAction<C::Action>>,
    child: C,
    dismiss_after_action: bool,
}
impl<P, C> Reducer for PresentsReducer<P, C>
where
    P: Reducer,
    C: Reducer,
    C::Action: Clone + Debug + Send,
{
    type State = P::State;
    type Action = P::Action;
    fn reduce(&self, state: &mut P::State, action: P::Action) -> Effect<P::Action> {
        let before = (self.lens)(state).generation();
        let mut child_effect = Effect::None;
        let mut dismiss = false;
        match (self.path.peek)(&action).cloned() {
            Some(PresentationAction::Presented(ca)) => match (self.lens)(state).as_mut() {
                Some(cs) => {
                    let embed = self.path.embed;
                    child_effect = self
                        .child
                        .reduce(cs, ca)
                        .map(move |a| embed(PresentationAction::Presented(a)))
                        .tagged(&CancelId::new(PresentationTag(before.unwrap_or(0))));
                    dismiss = self.dismiss_after_action;
                }
                None => report_issue(format!(
                    "a presented action arrived but nothing is presented (dismissed already?): {ca:?}"
                )),
            },
            Some(PresentationAction::Dismiss) => dismiss = true,
            None => {}
        }
        let base = self.parent.reduce(state, action);
        if dismiss {
            (self.lens)(state).dismiss();
        }
        let after = (self.lens)(state).generation();
        let cancel = match before {
            Some(g) if after != Some(g) => Effect::CancelId(CancelId::new(PresentationTag(g))),
            _ => Effect::None,
        };
        Effect::merge([child_effect, base, cancel])
    }
}
