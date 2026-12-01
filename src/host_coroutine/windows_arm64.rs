/* SPDX-License-Identifier: MPL-2.0 */

use std::marker::PhantomData;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::rc::Rc;
use wasmtime_fiber::{Fiber, FiberStack, Suspend};

struct Cancelled;

enum Resume<Input> {
    Input(Input),
    ParentFinished,
    Cancel,
}

impl<Input> Resume<Input> {
    fn input(self) -> Input {
        match self {
            Self::Input(input) => input,
            Self::Cancel => resume_unwind(Box::new(Cancelled)),
            Self::ParentFinished => unreachable!("parent call returned to a regular yield"),
        }
    }
}

struct ParentCall {
    state: *mut (),
    invoke: unsafe fn(*mut ()),
}

enum Yield<Output> {
    Output(Output),
    Parent(ParentCall),
}

pub enum CoroutineResult<Output, Return> {
    Yield(Output),
    Return(Return),
}

pub struct Coroutine<Input: 'static, Output: 'static, Return: 'static> {
    fiber: Fiber<'static, Resume<Input>, Yield<Output>, Return>,
    // The scheduler and SDL window stay on one host thread.
    _not_send: PhantomData<Rc<()>>,
}

impl<Input: 'static, Output: 'static, Return: 'static> Coroutine<Input, Output, Return> {
    pub fn new(body: impl FnOnce(&Yielder<Input, Output>, Input) -> Return + 'static) -> Self {
        let stack = FiberStack::new(1024 * 1024, false).expect("allocate a guest host stack");
        let fiber = Fiber::new(stack, move |initial: Resume<Input>, suspend| {
            let input = initial.input();
            let yielder = Yielder {
                suspend: std::ptr::from_mut(suspend).cast(),
                transfer: transfer::<Input, Output, Return>,
                _not_send: PhantomData,
            };
            body(&yielder, input)
        })
        .expect("create a Windows ARM64 fiber");
        Self {
            fiber,
            _not_send: PhantomData,
        }
    }

    fn switch(&self, mut input: Resume<Input>) -> CoroutineResult<Output, Return> {
        loop {
            match self.fiber.resume(input) {
                Ok(value) => return CoroutineResult::Return(value),
                Err(Yield::Output(value)) => return CoroutineResult::Yield(value),
                Err(Yield::Parent(call)) => {
                    // The caller of on_parent_stack is suspended with this live
                    // callback on its stack. Run it synchronously before resuming.
                    unsafe { (call.invoke)(call.state) };
                    input = Resume::ParentFinished;
                }
            }
        }
    }

    pub fn resume(&mut self, input: Input) -> CoroutineResult<Output, Return> {
        self.switch(Resume::Input(input))
    }
}

impl<Input: 'static, Output: 'static, Return: 'static> Drop for Coroutine<Input, Output, Return> {
    fn drop(&mut self) {
        if self.fiber.done() {
            return;
        }

        // As with corosensei, abandon a suspended stack by unwinding it so Rust
        // locals and closure captures are dropped before the stack is freed.
        match catch_unwind(AssertUnwindSafe(|| self.switch(Resume::Cancel))) {
            Ok(CoroutineResult::Return(_)) => (),
            Err(panic) if panic.is::<Cancelled>() => (),
            Err(panic) => resume_unwind(panic),
            Ok(CoroutineResult::Yield(_)) => std::process::abort(),
        }
    }
}

pub struct Yielder<Input, Output> {
    suspend: *mut (),
    transfer: unsafe fn(*mut (), Yield<Output>) -> Resume<Input>,
    _not_send: PhantomData<Rc<()>>,
}

unsafe fn transfer<Input, Output, Return>(
    suspend: *mut (),
    output: Yield<Output>,
) -> Resume<Input> {
    // The pointer was taken from the exclusive Suspend reference supplied to
    // this fiber's body. That body and its Yielder are live for this call.
    let suspend = unsafe { &mut *suspend.cast::<Suspend<Resume<Input>, Yield<Output>, Return>>() };
    suspend.suspend(output)
}

impl<Input, Output> Yielder<Input, Output> {
    pub fn suspend(&self, output: Output) -> Input {
        // This is a stack-local Yielder for the currently running fiber.
        unsafe { (self.transfer)(self.suspend, Yield::Output(output)) }.input()
    }

    pub fn on_parent_stack<F, T>(&self, callback: F) -> T
    where
        F: FnOnce() -> T + Send,
    {
        struct State<F, T> {
            callback: Option<F>,
            result: Option<std::thread::Result<T>>,
        }

        unsafe fn invoke<F: FnOnce() -> T, T>(state: *mut ()) {
            // The fiber is suspended until this call fills the result.
            let state = unsafe { &mut *state.cast::<State<F, T>>() };
            state.result = Some(catch_unwind(AssertUnwindSafe(
                state.callback.take().unwrap(),
            )));
        }

        let mut state = State {
            callback: Some(callback),
            result: None,
        };
        let call = ParentCall {
            state: std::ptr::from_mut(&mut state).cast(),
            invoke: invoke::<F, T>,
        };
        let result = unsafe { (self.transfer)(self.suspend, Yield::Parent(call)) };
        assert!(matches!(result, Resume::ParentFinished));
        match state.result.unwrap() {
            Ok(value) => value,
            Err(panic) => resume_unwind(panic),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn resumes_and_runs_a_parent_callback() {
        let mut coroutine = Coroutine::new(|yielder, input: u32| {
            let add = yielder.on_parent_stack(move || input + 1);
            yielder.suspend(add) + add
        });
        assert!(matches!(coroutine.resume(10), CoroutineResult::Yield(11)));
        assert!(matches!(coroutine.resume(20), CoroutineResult::Return(31)));
    }

    #[test]
    fn unwinds_suspended_stack_and_propagates_panics() {
        struct MarkDrop(Rc<Cell<bool>>);
        impl Drop for MarkDrop {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }

        let dropped = Rc::new(Cell::new(false));
        let marker = MarkDrop(dropped.clone());
        let mut coroutine = Coroutine::new(move |yielder, ()| {
            let _marker = marker;
            yielder.suspend(())
        });
        assert!(matches!(coroutine.resume(()), CoroutineResult::Yield(())));
        assert!(!dropped.get());
        drop(coroutine);
        assert!(dropped.get());

        let mut failing = Coroutine::<(), (), ()>::new(|yielder, ()| {
            yielder.on_parent_stack(|| panic!("parent callback"));
        });
        assert!(catch_unwind(AssertUnwindSafe(|| failing.resume(()))).is_err());
    }
}
