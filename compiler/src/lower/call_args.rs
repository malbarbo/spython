//! The arguments of a call, with the parameter that each one goes to. The
//! arguments stay in the order of the call, which is the one that they run
//! in.

use std::ops::Range;

use crate::ir::{Expr, FuncId, Rep, Site};

/// The arguments of a call of a function.
pub(super) struct CallArgs {
    /// The arguments, in the order of the call.
    args: Vec<Expr>,
    /// The place in `args` of the argument of each parameter, and `None`
    /// for a parameter that has none yet.
    places: Vec<Option<usize>>,
    /// The arguments of `*args`, while each one has a place of its own.
    rest: Option<Rest>,
}

/// The arguments of `*args`.
struct Rest {
    /// The parameter `*args`, whose place is the one of the first argument.
    param: usize,
    /// The places of the arguments.
    range: Range<usize>,
}

/// The rep of each argument of `*args`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RestItems {
    /// The rep of the argument, for a copy of the function with a parameter
    /// for each one.
    Own,
    /// The rep of the items of the tuple that the function takes.
    OfTuple,
}

impl CallArgs {
    /// The arguments of a call of a function with `params` parameters, none
    /// of which has an argument yet.
    pub(super) fn new(params: usize) -> Self {
        CallArgs {
            args: Vec::new(),
            places: vec![None; params],
            rest: None,
        }
    }

    /// Returns `true` if the function has the parameter `param` and it has
    /// no argument yet, `false` otherwise.
    pub(super) fn takes(&self, param: usize) -> bool {
        self.places.get(param).is_some_and(Option::is_none)
    }

    /// Returns `true` if each parameter has an argument, `false` otherwise.
    pub(super) fn is_complete(&self) -> bool {
        self.places.iter().all(Option::is_some)
    }

    /// Adds `value`, the argument of the parameter `param`, which takes one.
    pub(super) fn push(&mut self, param: usize, value: Expr) {
        self.set_place(param);
        self.args.push(value);
    }

    /// Adds `items`, the arguments of `*args`, the parameter `param`.
    pub(super) fn push_rest(&mut self, param: usize, items: Vec<Expr>) {
        self.set_place(param);
        let first = self.args.len();
        self.args.extend(items);
        self.rest = Some(Rest {
            param,
            range: first..self.args.len(),
        });
    }

    fn set_place(&mut self, param: usize) {
        assert!(self.takes(param), "a parameter without an argument");
        *self.places.get_mut(param).expect("a parameter") = Some(self.args.len());
    }

    /// Adds `value`, the argument of a parameter after the others.
    pub(super) fn push_last(&mut self, value: Expr) {
        self.places.push(None);
        self.push(self.places.len() - 1, value);
    }

    /// The arguments with `receiver` before them, for a parameter before the
    /// others.
    pub(super) fn with_receiver(mut self, receiver: Expr) -> Self {
        assert!(self.rest.is_none(), "the arguments of *args in a tuple");
        self.args.insert(0, receiver);
        for place in self.places.iter_mut().flatten() {
            *place += 1;
        }
        self.places.insert(0, Some(0));
        self
    }

    /// The number of arguments.
    pub(super) fn len(&self) -> usize {
        self.args.len()
    }

    /// The place in the call of the argument of `param`.
    pub(super) fn place(&self, param: usize) -> usize {
        (self.places.get(param).copied().flatten()).expect("an argument of each parameter")
    }

    /// The argument of `param`.
    pub(super) fn get_mut(&mut self, param: usize) -> &mut Expr {
        let place = self.place(param);
        self.args.get_mut(place).expect("an argument")
    }

    /// The rep of the argument of each parameter.
    pub(super) fn reps(&self) -> Vec<Rep> {
        (0..self.places.len())
            .map(|param| self.args.get(self.place(param)).expect("an argument").rep())
            .collect()
    }

    /// The arguments that `change` gives for each one, with its parameter,
    /// in the order of the call.
    pub(super) fn try_map<E>(
        mut self,
        mut change: impl FnMut(usize, Expr) -> Result<Expr, E>,
    ) -> Result<Self, E> {
        let mut params = vec![0; self.args.len()];
        for param in 0..self.places.len() {
            *params.get_mut(self.place(param)).expect("an argument") = param;
        }
        self.args = (params.into_iter().zip(self.args))
            .map(|(param, arg)| change(param, arg))
            .collect::<Result<_, _>>()?;
        Ok(self)
    }

    /// The arguments that `change` gives for all of them, which it takes and
    /// gives in the order of the parameters.
    pub(super) fn try_map_by_param<E>(
        mut self,
        change: impl FnOnce(Vec<Expr>) -> Result<Vec<Expr>, E>,
    ) -> Result<Self, E> {
        let params = 0..self.places.len();
        let by_param = (params.clone())
            .map(|param| std::mem::replace(self.get_mut(param), Expr::None))
            .collect();
        for (param, arg) in params.zip(change(by_param)?) {
            *self.get_mut(param) = arg;
        }
        Ok(self)
    }

    /// The arguments of `*args`.
    pub(super) fn rest_mut(&mut self) -> &mut [Expr] {
        let rest = self.rest.as_ref().expect("a function with *args");
        (self.args.get_mut(rest.range.clone())).expect("the arguments of *args")
    }

    /// Puts the arguments of `*args`, when each one has a place of its own,
    /// in one argument, which `tuple` makes of them.
    pub(super) fn collapse_rest(&mut self, tuple: impl FnOnce(Vec<Expr>) -> Expr) {
        let Some(Rest { param: rest, range }) = self.rest.take() else {
            return;
        };
        let (first, count) = (range.start, range.len());
        let items: Vec<Expr> = self.args.splice(range, []).collect();
        self.args.insert(first, tuple(items));
        for (param, place) in self.places.iter_mut().enumerate() {
            if let Some(place) = place
                && param != rest
                && *place >= first
            {
                *place = *place + 1 - count;
            }
        }
    }

    /// Gives a parameter to each argument of `*args`, in place of the one of
    /// `*args`, as the copy of the function for them has.
    pub(super) fn expand_rest(&mut self) {
        let Rest { param, range } = self.rest.take().expect("a function with *args");
        self.places.splice(param..=param, range.map(Some));
    }

    /// The call of `func`, whose result has `rep`, with the arguments.
    pub(super) fn call(self, func: FuncId, rep: Rep, site: Site) -> Expr {
        let (args, order) = self.finish();
        Expr::Call {
            func,
            args,
            order,
            rep,
            site,
            check: None,
        }
    }

    /// The arguments in the order of the call, and the place of the one of
    /// each parameter, or `None` when each parameter takes the argument in
    /// its place, as [`Expr::Call`] has them.
    pub(super) fn finish(self) -> (Vec<Expr>, Option<Vec<u32>>) {
        assert!(self.rest.is_none(), "the arguments of *args in a tuple");
        let order: Vec<usize> = (0..self.places.len())
            .map(|param| self.place(param))
            .collect();
        let in_place = order.iter().copied().eq(0..self.args.len());
        let order = (!in_place).then(|| {
            (order.into_iter())
                .map(|place| u32::try_from(place).expect("fewer than 2^32 arguments"))
                .collect()
        });
        (self.args, order)
    }
}
