//! What a module of compiled code needs inside of CPython.
//!
//! Nothing here is linked with CPython: the addresses of its functions are looked up when the
//! module is imported. Other programs contain none of this.
//!
//! A [`Handle`] is the address of an object of Python, or 0. Compiled code gets it as an int. The
//! interpreter lock is held whenever something here runs.

use crate::addresses::Addresses;
use crate::context::Host;
use crate::errors::{self, Exception, Told, parts_of};
use crate::lists::{self, List};
use crate::objects::{self, Ref};
use crate::places::{Entries, Text as Place};
use crate::text::{self, Text};
use crate::{Context, bytes, os, standalone};
use alloc::{boxed::Box, string::String, vec, vec::Vec};
use core::arch::naked_asm;
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr::{null, null_mut};
use typhon_abi::python::{Act, Kind};
use typhon_abi::{Failure, Layout, Type};

type Handle = usize;

/// Declares functions of CPython, and finds their addresses. Calling one is safe here, because every
/// handle in this file is an object that exists, and every address comes with its size.
macro_rules! api {
    ($($name:ident($($param:ident: $ty:ty),*) $(-> $returns:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Api {
            $($name: unsafe extern "C" fn($($ty),*) $(-> $returns)?,)*
        }

        impl Api {
            fn find() -> Option<Api> {
                Some(Api {$(
                    // SAFETY: CPython promises these types in its stable ABI.
                    $name: unsafe {
                        core::mem::transmute::<usize, unsafe extern "C" fn($($ty),*) $(-> $returns)?>(
                            address(concat!(stringify!($name), "\0"))?
                        )
                    },
                )*})
            }
        }

        $(
            #[allow(non_snake_case)]
            fn $name($($param: $ty),*) $(-> $returns)? {
                // SAFETY: see above.
                unsafe { (python().api.$name)($($param),*) }
            }
        )*
    };
}

api! {
    PyBytes_AsStringAndSize(a: Handle, b: *mut *const u8, c: *mut isize) -> c_int;
    PyBytes_FromStringAndSize(a: *const u8, b: isize) -> Handle;
    PyByteArray_AsString(a: Handle) -> *const u8;
    PyByteArray_FromStringAndSize(a: *const u8, b: isize) -> Handle;
    PyByteArray_Resize(a: Handle, b: isize) -> c_int;
    PyByteArray_Size(a: Handle) -> isize;
    PyCFunction_NewEx(a: *const Method, b: Handle, c: Handle) -> Handle;
    PyDescr_NewClassMethod(a: Handle, b: *const Method) -> Handle;
    PyDescr_NewGetSet(a: Handle, b: *const Attribute) -> Handle;
    PyDescr_NewMethod(a: Handle, b: *const Method) -> Handle;
    PyDict_Clear(a: Handle);
    PyDict_GetItemString(a: Handle, b: *const u8) -> Handle;
    PyDict_New() -> Handle;
    PyDict_Next(a: Handle, b: *mut isize, c: *mut Handle, d: *mut Handle) -> c_int;
    PyDict_SetItem(a: Handle, b: Handle, c: Handle) -> c_int;
    PyDict_SetItemString(a: Handle, b: *const u8, c: Handle) -> c_int;
    PyBuffer_Release(a: *mut View);
    PyErr_Clear();
    PyErr_GetRaisedException() -> Handle;
    PyErr_SetRaisedException(a: Handle);
    PyErr_SetString(a: Handle, b: *const u8);
    PyErr_WriteUnraisable(a: Handle);
    PyEval_EvalCode(a: Handle, b: Handle, c: Handle) -> Handle;
    PyFloat_AsDouble(a: Handle) -> f64;
    PyFloat_FromDouble(a: f64) -> Handle;
    PyFrozenSet_New(a: Handle) -> Handle;
    PyList_Append(a: Handle, b: Handle) -> c_int;
    PyList_GetItem(a: Handle, b: isize) -> Handle;
    PyList_New(a: isize) -> Handle;
    PyList_SetItem(a: Handle, b: isize, c: Handle) -> c_int;
    PyList_SetSlice(a: Handle, b: isize, c: isize, d: Handle) -> c_int;
    PyList_Size(a: Handle) -> isize;
    PyLong_AsLongLongAndOverflow(a: Handle, b: *mut c_int) -> i64;
    PyLong_FromLongLong(a: i64) -> Handle;
    PyLong_FromString(a: *const u8, b: *mut *mut c_char, c: c_int) -> Handle;
    PyObject_GetAttrString(a: Handle, b: *const u8) -> Handle;
    PyObject_GetBuffer(a: Handle, b: *mut View, c: c_int) -> c_int;
    PyObject_GetTypeData(a: Handle, b: Handle) -> *mut usize;
    PyObject_SetAttrString(a: Handle, b: *const u8, c: Handle) -> c_int;
    PyObject_Vectorcall(a: Handle, b: *const Handle, c: usize, d: Handle) -> Handle;
    PySequence_List(a: Handle) -> Handle;
    PySet_Add(a: Handle, b: Handle) -> c_int;
    PySet_Clear(a: Handle) -> c_int;
    PySet_New(a: Handle) -> Handle;
    PyTuple_GetItem(a: Handle, b: isize) -> Handle;
    PyTuple_New(a: isize) -> Handle;
    PyTuple_SetItem(a: Handle, b: isize, c: Handle) -> c_int;
    PyTuple_Size(a: Handle) -> isize;
    PyType_Freeze(a: Handle) -> c_int;
    PyType_FromMetaclass(a: Handle, b: Handle, c: *const Spec, d: Handle) -> Handle;
    PyType_GenericAlloc(a: Handle, b: isize) -> Handle;
    PyType_GetSlot(a: Handle, b: c_int) -> *const c_void;
    PyType_IsSubtype(a: Handle, b: Handle) -> c_int;
    PyUnicode_AsUTF8AndSize(a: Handle, b: *mut isize) -> *const u8;
    PyUnicode_DecodeUTF8Stateful(a: *const u8, b: isize, c: *const u8, d: *mut isize) -> Handle;
    PyUnicode_FromStringAndSize(a: *const u8, b: isize) -> Handle;
    Py_CompileString(a: *const u8, b: *const u8, c: c_int) -> Handle;
    Py_DecRef(a: Handle);
    Py_GetConstantBorrowed(a: u32) -> Handle;
    Py_IncRef(a: Handle);
    Py_REFCNT(a: Handle) -> isize;
    Py_TYPE(a: Handle) -> Handle;
}

/// The address of a function or a variable of CPython. The name ends with a zero.
fn address(name: &str) -> Option<usize> {
    let name = CStr::from_bytes_with_nul(name.as_bytes()).ok()?;
    Some(os::symbol(name)).filter(|&address| address != 0)
}

/// `PyMethodDef`
#[repr(C)]
struct Method {
    name: *const u8,
    function: usize,
    flags: c_int,
    doc: *const u8,
}

const FAST: c_int = 0x80;
const KEYWORDS: c_int = 0x2;

/// `PyGetSetDef`
#[repr(C)]
struct Attribute {
    name: *const u8,
    get: unsafe extern "C" fn(Handle, usize) -> Handle,
    set: unsafe extern "C" fn(Handle, Handle, usize) -> c_int,
    doc: *const u8,
    /// Which exports it calls.
    closure: usize,
}

/// `PyType_Spec`
#[repr(C)]
struct Spec {
    name: *const u8,
    /// Below zero, it is what the type needs in addition to its base.
    size: c_int,
    item_size: c_int,
    flags: u32,
    slots: *const Slot,
}

/// `PyType_Slot`
#[repr(C)]
struct Slot {
    number: c_int,
    value: usize,
}

const DEALLOC: c_int = 52;
const FREE: c_int = 74;
const CALL: c_int = 82;
/// The default flags.
const FLAGS: u32 = 1 << 18;
/// Python's own classes can be based on it.
const IS_BASE: u32 = 1 << 10;
/// The bit in a number of arguments that isn't a part of it.
const OFFSET: usize = 1 << (usize::BITS - 1);

/// The types of the first [`Kind`]s.
const TYPES: [&str; 11] = [
    "PyLong_Type\0",
    "PyBool_Type\0",
    "PyFloat_Type\0",
    "PyUnicode_Type\0",
    "PyBytes_Type\0",
    "PyList_Type\0",
    "PyTuple_Type\0",
    "PyDict_Type\0",
    "PySet_Type\0",
    "PyFrozenSet_Type\0",
    "PyByteArray_Type\0",
];

/// A function that compiled code offers to Python.
type Export = unsafe extern "C" fn(Handle, *const Handle, isize, Handle) -> Handle;

/// What the compiler knows about the modules in this library.
#[repr(C)]
pub struct Library {
    /// The start of the program, which runs all of them.
    entry: Inner,
    layouts: *const u8,
    layouts_size: usize,
    /// Code for `python.py` that says what there is.
    code: *const u8,
    code_size: usize,
    exports: *const Export,
    /// The name of each module, and the table that Python wants to have for it.
    names: *const (*const u8, usize),
    names_count: usize,
    /// Brings lists and the like in Python up to date after a call.
    back: Inner,
}

/// The part of an export that is compiled code. It gets the object or class that it is called on,
/// and its arguments.
type Inner = extern "C" fn(Handle, *const Handle) -> Handle;

/// The half of all this that is easier to say in Python.
const HALF: &str = include_str!("python.py");

/// A list, a dictionary, a set or a `bytearray` of Python that compiled code has a copy of until the
/// call is over.
struct Note {
    value: Handle,
    object: Ref,
    /// The number of its type.
    kind: usize,
    /// The note about what this is in, or below zero the argument that it belongs to.
    above: i64,
    /// Whether something else can have it since.
    is_moved: bool,
}

impl Note {
    /// The value, if it is only a part of an argument. Then this owns it too, because it can be
    /// taken out of there.
    fn part(&self) -> Option<Handle> {
        (self.above >= 0).then_some(self.value)
    }
}

/// The `Py_buffer` of Python: a piece of memory in an object.
#[repr(C)]
struct View {
    bytes: *mut u8,
    object: Handle,
    size: isize,
    item_size: isize,
    is_fixed: c_int,
    dimensions: c_int,
    format: *const c_char,
    more: [usize; 4],
}

impl View {
    /// What the items are, as `struct` writes it.
    fn format(&self) -> &[u8] {
        // SAFETY: it is a text of C, which stays until the view is released.
        if self.format.is_null() { b"B" } else { unsafe { CStr::from_ptr(self.format) }.to_bytes() }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        PyBuffer_Release(self);
    }
}

/// An object of compiled code that only borrows the memory of one in Python.
struct Loan {
    object: Ref,
    /// What a `memoryview` was made of. The others are only `bytes`.
    view: Option<Box<View>>,
    above: i64,
}

/// What only counts for one call.
#[derive(Default)]
struct Call {
    notes: Vec<Note>,
    loans: Vec<Loan>,
    by_value: Addresses<usize>,
    by_object: Addresses<usize>,
    /// Objects of Python that have to stay until its end.
    kept: Vec<Handle>,
}

struct Python {
    api: Api,
    types: [Handle; TYPES.len()],
    none: Handle,
    missing: Handle,
    /// The base of all classes here. Its objects have the address of an object of compiled code.
    object: Handle,
    /// The types by their numbers, and 0 for those that have no class here.
    classes: Vec<Handle>,
    /// The exports that make an object, by the class.
    makers: Addresses<usize>,
    /// The members of each enum in order, and their places.
    members: Vec<Vec<Handle>>,
    places: Addresses<usize>,
    /// The objects of Python by the addresses of those that they stand for. They own nothing here.
    known: Addresses<Handle>,
    library: &'static Library,
    /// The functions that sort arguments, for the exports where somebody needed that.
    binders: Vec<Handle>,
    call: Call,
    /// The key and the value that a search in a dictionary came to.
    entry: (Handle, Handle),
    /// The value that has a wrong type.
    wrong: Handle,
    /// The exception that ended a call, and which argument it was about.
    error: Option<(Exception, i64)>,
    /// What Python raised in the middle of a call.
    raised: Handle,
    /// Printed bytes that are only a part of a letter.
    rest: Vec<u8>,
    /// Where to go on when compiled code has to stop.
    home: usize,
    has_stopped: bool,
    /// What the first import raised.
    failure: Handle,
    // Functions from `python.py`.
    fail: Handle,
    bind: Handle,
    write: Handle,
    fill: Handle,
    arguments: Handle,
    refuse: Handle,
}

static mut PYTHON: Option<Python> = None;

/// The state of this library, once somebody has imported it.
fn python() -> &'static mut Python {
    let all = &raw mut PYTHON;
    // SAFETY: whoever has the interpreter lock is alone here, and nobody keeps a part of this
    // while other code runs that changes it.
    unsafe { (*all).as_mut().expect("the module was imported") }
}

fn context() -> &'static mut Context {
    // SAFETY: the same.
    unsafe { &mut *standalone::context() }
}

/// Fills in one more module of the library, and runs all of them before the first one. An index
/// below zero stands for the module that only has the tables of the others. Returns -1 after a
/// failure, for which an exception is set then.
///
/// # Safety
/// Only the functions that the compiler writes for this may call it, with their own constants.
#[unsafe(export_name = "typhon_python_import")]
pub unsafe extern "C" fn import(module: Handle, index: i64, library: &'static Library) -> c_int {
    let all = &raw const PYTHON;
    // SAFETY: nobody else looks at it.
    if unsafe { (*all).is_none() } {
        let Some(api) = Api::find() else { return -1 };
        // SAFETY: the same.
        unsafe { PYTHON = Some(Python::new(api, library)) };
        python().has_stopped = start(module, library).is_none();
        if python().has_stopped {
            python().failure = PyErr_GetRaisedException();
        }
    }
    if python().has_stopped {
        refuse();
        return -1;
    }
    if index < 0 {
        // SAFETY: the compiler gives the right size.
        for &(name, table) in unsafe { core::slice::from_raw_parts(library.names, library.names_count) } {
            let table = PyLong_FromLongLong(table as i64);
            PyObject_SetAttrString(module, name, table);
            drop_all(&[table]);
        }
        return 0;
    }
    let index = PyLong_FromLongLong(index);
    let done = call_python(python().fill, &[module, index]);
    drop_all(&[index, done]);
    if done == 0 { -1 } else { 0 }
}

impl Python {
    fn new(api: Api, library: &'static Library) -> Python {
        // SAFETY: these always exist.
        let (none, missing) = unsafe { ((api.Py_GetConstantBorrowed)(0), (api.Py_GetConstantBorrowed)(4)) };
        Python {
            api,
            types: TYPES.map(|name| address(name).unwrap_or(0)),
            none,
            missing,
            object: 0,
            classes: vec![],
            makers: Addresses::default(),
            members: vec![],
            places: Addresses::default(),
            known: Addresses::default(),
            library,
            binders: vec![],
            call: Call::default(),
            entry: (0, 0),
            wrong: 0,
            error: None,
            raised: 0,
            rest: vec![],
            home: 0,
            has_stopped: false,
            failure: 0,
            fail: 0,
            bind: 0,
            write: 0,
            fill: 0,
            arguments: 0,
            refuse: 0,
        }
    }

    /// Whether a value has a type that Python has built in, and not one that is based on it.
    fn is(&self, value: Handle, kind: Kind) -> bool {
        Py_TYPE(value) == self.types[kind as usize]
    }

    /// The same for a type of the program.
    fn is_of(&self, value: Handle, number: i64) -> bool {
        let (class, own) = (self.classes.get(number as usize).copied().unwrap_or(0), Py_TYPE(value));
        class != 0 && (own == class || PyType_IsSubtype(own, class) != 0)
    }
}

/// Prepares everything, and runs the modules. If that fails, an exception is set.
fn start(module: Handle, library: &'static Library) -> Option<()> {
    let slots = [Slot { number: DEALLOC, value: free_object as *const () as usize }, Slot { number: 0, value: 0 }];
    let size = -(size_of::<usize>() as c_int);
    let (name, flags) = (c"typhon.Object".as_ptr().cast(), FLAGS | IS_BASE);
    let spec = Spec { name, size, item_size: 0, flags, slots: slots.as_ptr() };
    let object = there(PyType_FromMetaclass(0, 0, &spec, 0))?;
    let names = there(PyDict_New())?;
    python().object = object;
    PyDict_SetItemString(names, c"Object".as_ptr().cast(), object);
    PyDict_SetItemString(names, c"module".as_ptr().cast(), module);
    let functions: [(&CStr, unsafe extern "C" fn(Handle, *const Handle, isize) -> Handle); 6] = [
        (c"make", make),
        (c"make_class", make_class),
        (c"register", register),
        (c"enroll", enroll),
        (c"freeze", freeze),
        (c"finish", finish),
    ];
    for (name, function) in functions {
        let (name, function) = (name.as_ptr().cast(), function as *const () as usize);
        let method = Box::leak(Box::new(Method { name, function, flags: FAST, doc: null() }));
        let function = PyCFunction_NewEx(method, 0, 0);
        PyDict_SetItemString(names, name, function);
        drop_all(&[function]);
    }
    // SAFETY: the compiler gives the right sizes.
    let (code, layouts) = unsafe {
        let code = core::slice::from_raw_parts(library.code, library.code_size);
        (code, core::slice::from_raw_parts(library.layouts, library.layouts_size))
    };
    let code = [HALF.as_bytes(), code, b"\0"].concat();
    const FILE: c_int = 257;
    let code = there(Py_CompileString(code.as_ptr(), c"<typhon>".as_ptr().cast(), FILE))?;
    there(PyEval_EvalCode(code, names, names))?;
    let find = |name: &CStr| PyDict_GetItemString(names, name.as_ptr().cast());
    let all = python();
    (all.fail, all.bind, all.write) = (find(c"fail"), find(c"bind"), find(c"write"));
    (all.fill, all.arguments, all.refuse) = (find(c"fill"), find(c"arguments"), find(c"refuse_property"));
    there(call_python(find(c"prepare"), &[]))?;
    let cx = context();
    cx.host = Some(&Host { write, stop, arguments });
    cx.prepare(layouts);
    // SAFETY: this is the start of the program, and it only runs here.
    unsafe { guard(library.entry, 0, null(), &mut python().home) };
    flush();
    if has_raised() {
        return None;
    }
    there(call_python(find(c"ready"), &[]))?;
    Some(())
}

/// What a function of Python returned, unless it raised something.
fn there(value: Handle) -> Option<Handle> {
    Some(value).filter(|&value| value != 0)
}

/// Calls a function of Python. Returns 0 if it raises something.
fn call_python(function: Handle, args: &[Handle]) -> Handle {
    PyObject_Vectorcall(function, args.as_ptr(), args.len(), 0)
}

fn drop_all(objects: &[Handle]) {
    objects.iter().for_each(|&object| Py_DecRef(object));
}

/// The same object with one more owner.
fn keep(object: Handle) -> Handle {
    Py_IncRef(object);
    object
}

fn new_text(text: &str) -> Handle {
    PyUnicode_FromStringAndSize(text.as_ptr(), text.len() as isize)
}

/// Raises an exception that Python has built in. The name of its class ends with a zero.
#[cold]
fn throw(class: &str, text: &CStr) -> Handle {
    let class = address(class).expect("Python has it") as *const Handle;
    // SAFETY: the variable has the address of the class.
    PyErr_SetString(unsafe { *class }, text.as_ptr().cast());
    0
}

/// Says that nothing here works any more. If that is so since the first import, every other one
/// fails for the same reason.
#[cold]
fn refuse() -> Handle {
    match python().failure {
        0 => throw("PyExc_RuntimeError\0", c"this module had to stop in the middle of something, so it can't go on"),
        failure => {
            PyErr_SetRaisedException(keep(failure));
            0
        }
    }
}

/// Calls compiled code for Python. The compiler wrote `inner`, which wants `wanted` arguments, or
/// any that fit the names if that is below zero.
///
/// # Safety
/// The first four arguments have to come from Python, and the others from the compiler.
#[unsafe(export_name = "typhon_python_call")]
pub unsafe extern "C" fn enter(
    own: Handle,
    args: *const Handle,
    count: isize,
    names: Handle,
    inner: Inner,
    number: usize,
    wanted: isize,
) -> Handle {
    let all = python();
    if all.has_stopped {
        return refuse();
    }
    // What is printed can call something here again, in the middle of another call.
    let outer = if all.call.is_empty() { None } else { Some(core::mem::take(&mut all.call)) };
    let sorted;
    let values = if count == wanted && names == 0 {
        args
    } else {
        // SAFETY: the caller promises that there are so many.
        sorted = unsafe { sort(own, args, count, names, number, wanted < 0) };
        match &sorted {
            Some(values) => values.as_ptr(),
            None => null(),
        }
    };
    let mut result = 0;
    if !values.is_null() || wanted == 0 && names == 0 && count == 0 {
        // SAFETY: the compiler promises that this is such a function.
        result = unsafe { guard(inner, own, values, &mut all.home) };
        if all.has_stopped {
            // Nobody looks at the rest again, but Python wants its memory back.
            all.call.loans.clear();
        } else if !all.call.is_empty() {
            result = settle(number, result);
        }
        if context().has_output() {
            flush();
        }
        if result == 0 {
            // SAFETY: there is an argument for each place that is noted.
            result = unsafe { raise(number, values) };
            // `settle` can have set something already.
        } else if all.raised != 0 {
            drop_all(&[result]);
            has_raised();
            result = 0;
        }
    }
    if let Some(outer) = outer {
        all.call = outer;
    }
    result
}

impl Call {
    fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.kept.is_empty() && self.loans.is_empty()
    }
}

/// Brings everything in Python up to date that compiled code has changed, and forgets it. Fails if
/// something of it stays in use, because nobody could keep the two of them the same.
#[cold]
fn settle(number: usize, mut result: Handle) -> Handle {
    let all = python();
    let is_ready = all.error.as_ref().is_none_or(|error| error.1 < 0);
    if is_ready && !all.call.notes.is_empty() {
        let first = all.error.take();
        // SAFETY: the compiler wrote this function too.
        let done = unsafe { guard(all.library.back, 0, null(), &mut all.home) };
        if done == 0 && result != 0 {
            drop_all(&[result]);
            result = 0;
        }
        if first.is_some() {
            forget_error(core::mem::replace(&mut all.error, first));
        }
    }
    let Call { mut notes, loans, kept, .. } = core::mem::take(&mut all.call);
    // What compiled code keeps, by the note or the argument that it is in.
    let mut left = None;
    for Loan { object, view, above } in loans {
        let is_used = lists::give_up(context(), object);
        left = left.or((is_used && view.is_some()).then_some(above));
    }
    drop_all(&kept);
    // Something can be in several others, so its owners only go away one after the other.
    let is_kept = |note: &Note| note.object.owners() > 1;
    while let Some(index) = notes.iter().position(|note| !note.object.is_none() && !is_kept(note)) {
        let_go(core::mem::replace(&mut notes[index].object, Ref::NONE));
    }
    let is_left = |note: &&Note| !note.object.is_none() && !is_only_here(&notes, note);
    let left = left.or_else(|| notes.iter().rfind(is_left).map(|note| note.above));
    notes.iter().filter_map(Note::part).for_each(|part| drop_all(&[part]));
    if let Some(mut above) = left.filter(|_| is_ready && all.error.is_none() && result != 0) {
        while let Ok(at) = usize::try_from(above) {
            above = notes[at].above;
        }
        drop_all(&[result]);
        // No exception at all says that it's about this.
        result = set_error(number as i64, -1 - above, all.none, &[], &[]);
        note_raised();
    }
    notes.iter().filter(|note| !note.object.is_none()).for_each(|note| let_go(note.object));
    result
}

/// Whether nothing in Python can reach a value after this call.
fn is_only_here(notes: &[Note], note: &Note) -> bool {
    match usize::try_from(note.above) {
        // One of the owners is the note.
        Ok(_) if Py_REFCNT(note.value) == 1 => true,
        Ok(above) => Py_REFCNT(note.value) == 2 && !note.is_moved && is_only_here(notes, &notes[above]),
        Err(_) => {
            let Some(ask) = address("PyUnstable_Object_IsUniqueReferencedTemporary\0") else { return false };
            // SAFETY: this is how it is declared.
            let ask: unsafe extern "C" fn(Handle) -> c_int = unsafe { core::mem::transmute(ask) };
            // SAFETY: it is an argument of the call that goes on.
            unsafe { ask(note.value) != 0 }
        }
    }
}

/// Sorts arguments that don't come one for each place, as Python would do it.
///
/// # Safety
/// They have to be there.
#[cold]
unsafe fn sort(
    own: Handle,
    args: *const Handle,
    count: isize,
    names: Handle,
    number: usize,
    has_rest: bool,
) -> Option<Vec<Handle>> {
    let all = python();
    if all.binders.len() <= number {
        all.binders.resize(number + 1, 0);
    }
    if all.binders[number] == 0 {
        let index = PyLong_FromLongLong(number as i64);
        let binder = call_python(all.bind, &[index]);
        drop_all(&[index]);
        all.binders[number] = there(binder)?;
    }
    let named = if names == 0 { 0 } else { PyTuple_Size(names) };
    let size = (count + named) as usize;
    // SAFETY: the caller promises this. Without any, the address can be anything.
    let args = if size == 0 { &[] } else { unsafe { core::slice::from_raw_parts(args, size) } };
    let args: Vec<Handle> = Some(own).filter(|&own| own != 0).into_iter().chain(args.iter().copied()).collect();
    let count = args.len() - named as usize;
    let sorted = there(PyObject_Vectorcall(all.binders[number], args.as_ptr(), count, names))?;
    // One more keeps the address from being null if there are none.
    let items = (0..PyTuple_Size(sorted)).map(|index| PyTuple_GetItem(sorted, index)).chain([0]);
    let items = items.collect();
    // The caller and the function have all the others.
    if has_rest {
        all.call.kept.push(sorted);
    } else {
        drop_all(&[sorted]);
    }
    Some(items)
}

/// Sets the exception that ended a call. Returns something else instead if an operator has to try
/// the other side.
///
/// # Safety
/// `values` has to have the argument that it is about.
#[cold]
unsafe fn raise(number: usize, values: *const Handle) -> Handle {
    let all = python();
    let Some((error, place)) = all.error.take() else {
        has_raised();
        return 0;
    };
    let mut result = 0;
    if !has_raised() {
        let told = errors::about(context(), error, false);
        // SAFETY: the caller promises this.
        let value = if place < 0 { all.none } else { unsafe { *values.add(place as usize) } };
        result = set_error(number as i64, place, value, &told, &[]);
    }
    forget_error(Some((error, place)));
    result
}

fn forget_error(error: Option<(Exception, i64)>) {
    if let Some((error, _)) = error {
        let_go(error.0);
    }
}

/// Gives up an object of compiled code. Its `__del__` needs a way back, as every call does, and
/// what was raised before stays.
fn let_go(object: Ref) {
    extern "C" fn end(address: Handle, _: *const Handle) -> Handle {
        objects::drop(context(), objects::at_address(address as i64));
        0
    }
    let all = python();
    // Nothing of it runs any more once it had to stop.
    if all.has_stopped {
        return;
    }
    let before = (PyErr_GetRaisedException(), core::mem::take(&mut all.raised));
    // SAFETY: this is such a function.
    unsafe { guard(end, object.address() as Handle, null(), &mut all.home) };
    if context().has_output() {
        flush();
    }
    if has_raised() {
        PyErr_WriteUnraisable(0);
    }
    all.raised = before.1;
    if before.0 != 0 {
        PyErr_SetRaisedException(before.0);
    }
}

/// Makes an exception of Python and sets it, unless `python.py` has something else to return.
fn set_error(number: i64, place: i64, value: Handle, told: &[Told], last: &[*const Place]) -> Handle {
    let all = python();
    let parts = PyList_New(0);
    tell(parts, told, last);
    let [number, place] = [number, place].map(PyLong_FromLongLong);
    let wrong = if all.wrong == 0 { value } else { all.wrong };
    let error = call_python(all.fail, &[number, place, value, wrong, parts]);
    drop_all(&[number, place, parts]);
    all.wrong = 0;
    // `False`, `True` or `NotImplemented`, which comparisons say about other types.
    if [1, 2, 4].map(Py_GetConstantBorrowed).contains(&error) {
        return error;
    }
    if error != 0 {
        PyErr_SetRaisedException(error);
    }
    0
}

/// Lists what there is to say about exceptions that led to each other. `last` has further places
/// for the last one, from the inside out.
fn tell(parts: Handle, told: &[Told], last: &[*const Place]) {
    let add = |part: Handle| {
        PyList_Append(parts, part);
        drop_all(&[part]);
    };
    let add_text = |text: &str| add(new_text(text));
    let add_number = |number: usize| add(PyLong_FromLongLong(number as i64));
    let count = told.len();
    add_number(count);
    for (index, told) in told.iter().enumerate() {
        add_text(&told.kind);
        add_text(&told.message);
        add(told.args.as_ref().map_or_else(|| keep(python().none), |args| new_text(args)));
        add_text(&told.notes);
        add_number(told.error);
        add_number(told.is_cause as usize);
        let mut places = vec![];
        for &place in &told.places {
            let ((place, wanted), mut number) = (parts_of(place), 0);
            // SAFETY: a program notes these constants as its places.
            unsafe {
                Entries::at(place).each(&mut |entry| {
                    number += 1;
                    places.extend((wanted == 0 || wanted == number).then_some(entry));
                });
            }
        }
        places.extend(if index + 1 == count { last } else { &[] });
        add_number(places.len());
        // SAFETY: such pointers only come from the program's constants.
        places.into_iter().for_each(|place| add_text(&unsafe { (*place).get() }));
        add_number(told.inner.len());
        told.inner.iter().for_each(|inner| tell(parts, inner, &[]));
    }
}

/// Sets what Python raised in the middle of a call, and says whether there was something.
fn has_raised() -> bool {
    let raised = core::mem::take(&mut python().raised);
    if raised != 0 {
        PyErr_SetRaisedException(raised);
    }
    raised != 0
}

/// Takes what Python has just raised, for the end of this call.
#[cold]
fn note_raised() {
    let raised = PyErr_GetRaisedException();
    let old = core::mem::replace(&mut python().raised, raised);
    drop_all(&[old]);
}

/// Fails because of what Python has just raised.
#[cold]
fn failed(cx: &mut Context) -> i64 {
    note_raised();
    cx.fail(Failure::WrongValue)
}

/// Hands everything that was printed to Python.
#[cold]
fn flush() {
    context().flush();
}

/// Writes to the output that Python has at this time.
fn write(_: &mut Context, bytes: &[u8]) {
    let all = python();
    all.rest.extend(bytes);
    let mut used = 0;
    let (start, size, how) = (all.rest.as_ptr(), all.rest.len() as isize, c"surrogateescape".as_ptr().cast());
    let text = PyUnicode_DecodeUTF8Stateful(start, size, how, &mut used);
    all.rest.drain(..used as usize);
    let done = call_python(all.write, &[text]);
    drop_all(&[text, done]);
    if done == 0 {
        note_raised();
    }
}

/// What `sys.argv` has at this time.
fn arguments() -> Vec<Vec<u8>> {
    let list = call_python(python().arguments, &[]);
    let bytes_of = |index| {
        let (mut start, mut size) = (null(), 0);
        PyBytes_AsStringAndSize(PyList_GetItem(list, index), &mut start, &mut size);
        // SAFETY: Python keeps the bytes for as long as the object is there.
        unsafe { core::slice::from_raw_parts(start, size as usize) }.to_vec()
    };
    let all = (0..PyList_Size(list)).map(bytes_of).collect();
    drop_all(&[list]);
    all
}

/// Goes back to Python from the middle of compiled code, which can't go on after that.
fn stop(_: &mut Context, failure: Failure, message: Option<String>, mut told: Vec<Told>, places: &[*const Place]) -> ! {
    if !matches!(failure, Failure::Raised | Failure::Passed) {
        let kind = failure.exception().unwrap_or("NotImplementedError").into();
        let message = message.unwrap_or_else(|| failure.message().into());
        told.push(Told { kind, message, ..Told::default() });
    }
    let all = python();
    // This can still ask compiled code for the attributes of an exception.
    set_error(-1, -1, all.none, &told, places);
    note_raised();
    all.has_stopped = true;
    // SAFETY: `enter` or `start` is still running, because compiled code only runs in there.
    unsafe { escape(python().home) }
}

fn number_in(value: Handle) -> i64 {
    PyLong_AsLongLongAndOverflow(value, &mut 0)
}

/// A text that a definition refers to for good, or null for `None`.
fn lasting(text: Handle) -> *const u8 {
    if text == python().none { null() } else { PyUnicode_AsUTF8AndSize(keep(text), null_mut()) }
}

/// `make(number, name, doc, how, setter)`: what Python sees of an export. It is a function (0), a
/// method (1), one of the class (2), or an attribute (3) that another export can set, unless that is
/// -1.
unsafe extern "C" fn make(_: Handle, args: *const Handle, _: isize) -> Handle {
    // SAFETY: `python.py` passes five arguments.
    let [number, name, doc, how, setter] = unsafe { args.cast::<[Handle; 5]>().read() };
    let [number, how, setter] = [number, how, setter].map(number_in);
    let (all, name, doc) = (python(), lasting(name), lasting(doc));
    if how == 3 {
        let closure = number as usize | (setter as usize) << 32;
        let attribute = Attribute { name, get, set, doc, closure };
        return PyDescr_NewGetSet(all.object, Box::leak(Box::new(attribute)));
    }
    // SAFETY: the compiler lists all exports.
    let function = unsafe { *all.library.exports.add(number as usize) } as *const () as usize;
    let method = Box::leak(Box::new(Method { name, function, flags: FAST | KEYWORDS, doc }));
    match how {
        0 => PyCFunction_NewEx(method, 0, 0),
        1 => PyDescr_NewMethod(all.object, method),
        _ => PyDescr_NewClassMethod(all.object, method),
    }
}

unsafe extern "C" fn get(own: Handle, closure: usize) -> Handle {
    // SAFETY: `make` got the number of an export.
    unsafe { (*python().library.exports.add(closure & u32::MAX as usize))(own, null(), 0, 0) }
}

unsafe extern "C" fn set(own: Handle, value: Handle, closure: usize) -> c_int {
    let (get, set) = (closure as u32, closure >> 32);
    if set == u32::MAX as usize {
        let args = [PyLong_FromLongLong(get as i64), new_text(if value == 0 { "deleter" } else { "setter" })];
        call_python(python().refuse, &[own, args[0], args[1]]);
        drop_all(&args);
        return -1;
    }
    if value == 0 {
        throw("PyExc_AttributeError\0", c"nobody can delete an attribute of a compiled object");
        return -1;
    }
    // SAFETY: the same.
    let done = unsafe { (*python().library.exports.add(set))(own, &value, 1, 0) };
    drop_all(&[done]);
    if done == 0 { -1 } else { 0 }
}

/// `make_class(name, base, maker, class)`: a class whose objects stand for those of compiled code. An export
/// makes them.
unsafe extern "C" fn make_class(_: Handle, args: *const Handle, _: isize) -> Handle {
    // SAFETY: `python.py` passes four arguments.
    let [name, base, maker, above] = unsafe { args.cast::<[Handle; 4]>().read() };
    let slots = [Slot { number: CALL, value: construct as *const () as usize }, Slot { number: 0, value: 0 }];
    let spec = Spec { name: lasting(name), size: 0, item_size: 0, flags: FLAGS | IS_BASE, slots: slots.as_ptr() };
    let class = PyType_FromMetaclass(above, 0, &spec, base);
    python().makers.insert(class, number_in(maker) as usize);
    class
}

/// `Class(...)`
unsafe extern "C" fn construct(class: Handle, args: *const Handle, count: usize, names: Handle) -> Handle {
    let all = python();
    let maker = *all.makers.get(class).expect("each of these classes has one");
    // SAFETY: the compiler lists all exports, and Python promises that there are so many arguments.
    unsafe { (*all.library.exports.add(maker))(class, args, (count & !OFFSET) as isize, names) }
}

/// `freeze(class)`: nobody can change it any more.
unsafe extern "C" fn freeze(_: Handle, args: *const Handle, _: isize) -> Handle {
    // SAFETY: `python.py` passes one argument.
    if PyType_Freeze(unsafe { *args }) < 0 { 0 } else { keep(python().none) }
}

/// `finish()`: Python ends, so everything has to be in its files.
unsafe extern "C" fn finish(_: Handle, _: *const Handle, _: isize) -> Handle {
    let all = python();
    if !all.has_stopped {
        // SAFETY: the compiler wrote this function too.
        unsafe { guard(all.library.back, 1, null(), &mut all.home) };
    }
    context().finish();
    if all.error.is_none() && all.raised == 0 {
        return keep(all.none);
    }
    // SAFETY: this is about no argument.
    unsafe { raise(0, null()) }
}

/// `register(number, class)`: the class for a type of compiled code.
unsafe extern "C" fn register(_: Handle, args: *const Handle, _: isize) -> Handle {
    // SAFETY: `python.py` passes two arguments.
    let [number, class] = unsafe { args.cast::<[Handle; 2]>().read() };
    let (all, number) = (python(), number_in(number) as usize);
    if all.classes.len() <= number {
        all.classes.resize(number + 1, 0);
        all.members.resize_with(number + 1, Vec::new);
    }
    all.classes[number] = keep(class);
    keep(all.none)
}

/// `enroll(number, member)`: the next member of an enum.
unsafe extern "C" fn enroll(_: Handle, args: *const Handle, _: isize) -> Handle {
    // SAFETY: `python.py` passes two arguments.
    let [number, member] = unsafe { args.cast::<[Handle; 2]>().read() };
    let all = python();
    let members = &mut all.members[number_in(number) as usize];
    all.places.insert(member, members.len());
    members.push(keep(member));
    keep(all.none)
}

/// Frees an object of Python that stands for one of compiled code.
unsafe extern "C" fn free_object(own: Handle) {
    let all = python();
    let class = Py_TYPE(own);
    // SAFETY: every object of these classes has an address there, or 0.
    let address = unsafe { *PyObject_GetTypeData(own, all.object) };
    if address != 0 {
        all.known.remove(address);
        let_go(objects::at_address(address as i64));
    }
    // SAFETY: every class has this function.
    unsafe {
        let free: unsafe extern "C" fn(Handle) = core::mem::transmute(PyType_GetSlot(class, FREE));
        free(own);
    }
    drop_all(&[class]);
}

#[cold]
fn wrong(cx: &mut Context, value: Handle) -> i64 {
    python().wrong = value;
    cx.fail(Failure::WrongType)
}

pub fn to_int(cx: &mut Context, value: i64) -> i64 {
    let (value, mut is_large) = (value as Handle, 0);
    if !python().is(value, Kind::Int) {
        return wrong(cx, value);
    }
    let number = PyLong_AsLongLongAndOverflow(value, &mut is_large);
    if is_large != 0 {
        return cx.fail(Failure::BeyondRange);
    }
    number
}

pub fn to_float(cx: &mut Context, value: i64) -> f64 {
    let value = value as Handle;
    if python().is(value, Kind::Float) { PyFloat_AsDouble(value) } else { wrong(cx, value) as f64 }
}

pub fn to_text(cx: &mut Context, value: i64) -> Ref {
    let (value, mut size) = (value as Handle, 0);
    if !python().is(value, Kind::Text) {
        wrong(cx, value);
        return Ref::NONE;
    }
    let start = PyUnicode_AsUTF8AndSize(value, &mut size);
    if start.is_null() {
        // It has half of a pair in UTF-16, which nothing can write.
        failed(cx);
        return Ref::NONE;
    }
    // SAFETY: Python keeps the bytes for as long as the object is there.
    text::of_bytes(cx, unsafe { core::slice::from_raw_parts(start, size as usize) })
}

/// The bytes of a `bytes` or a `bytearray`.
pub fn to_bytes(cx: &mut Context, value: i64) -> Ref {
    let (value, mut start, mut size, all) = (value as Handle, null(), 0, python());
    if all.is(value, Kind::Bytes) {
        PyBytes_AsStringAndSize(value, &mut start, &mut size);
        const LARGE: isize = 4096;
        if size >= LARGE {
            all.call.kept.push(keep(value));
            // SAFETY: the bytes stay as long as their object, and nobody can change them.
            let address = unsafe { lend(cx, Layout::Row(Type::Byte), start.cast_mut(), size, None, 0) };
            return objects::at_address(address).keep();
        }
    } else if all.is(value, Kind::Room) {
        (start, size) = (PyByteArray_AsString(value), PyByteArray_Size(value));
    } else {
        wrong(cx, value);
        return Ref::NONE;
    }
    // SAFETY: the same.
    let bytes = unsafe { core::slice::from_raw_parts(start, size as usize) };
    bytes::new(cx, bytes.len(), |to| to.copy_from_slice(bytes))
}

pub fn of_int(cx: &mut Context, value: i64) -> i64 {
    made(cx, PyLong_FromLongLong(value))
}

pub fn of_float(cx: &mut Context, value: f64) -> i64 {
    made(cx, PyFloat_FromDouble(value))
}

/// A text, or the number that it says in hexadecimal digits.
pub fn of_text(cx: &mut Context, value: Text, is_number: i64) -> i64 {
    let text = value.str();
    let new = match is_number {
        0 => new_text(text),
        _ => PyLong_FromString([text.as_bytes(), b"\0"].concat().as_ptr(), null_mut(), 16),
    };
    made(cx, new)
}

pub fn of_bytes(cx: &mut Context, value: List, can_change: i64) -> i64 {
    let bytes = value.bytes(cx);
    let (start, size) = (bytes.as_ptr(), bytes.len() as isize);
    let new = match can_change {
        0 => PyBytes_FromStringAndSize(start, size),
        _ => PyByteArray_FromStringAndSize(start, size),
    };
    made(cx, new)
}

fn made(cx: &mut Context, new: Handle) -> i64 {
    if new == 0 { failed(cx) } else { new as i64 }
}

/// Fails if CPython says so.
fn done(cx: &mut Context, result: c_int) -> i64 {
    if result < 0 { failed(cx) } else { 0 }
}

/// An object as a number, which owns it.
pub fn hand(_: &mut Context, value: Ref) -> i64 {
    value.address() as i64
}

/// Ends a call with an exception, which is about an argument unless `place` is below zero.
pub fn note(_: &mut Context, error: Exception, place: i64) -> i64 {
    forget_error(python().error.replace((Exception(error.0.keep()), place)));
    0
}

/// Everything that is about objects of Python only.
pub fn act(cx: &mut Context, what: i64, value: i64, first: i64, second: i64) -> i64 {
    let (own, all) = (value as Handle, python());
    let (index, other, item) = (first as isize, first as Handle, second as Handle);
    match Act::ALL[what as usize] {
        Act::Kind => {
            let class = Py_TYPE(own);
            let kind = all.types.iter().position(|&kind| kind == class);
            kind.unwrap_or(match own {
                _ if own == all.none => Kind::None as usize,
                _ if own == all.missing => Kind::Missing as usize,
                _ => Kind::Other as usize,
            }) as i64
        }
        Act::Is => all.is_of(own, first) as i64,
        Act::Wrong => wrong(cx, own),
        Act::IsTrue if all.is(own, Kind::Bool) => (own == Py_GetConstantBorrowed(2)) as i64,
        Act::Constant => keep(Py_GetConstantBorrowed(value as u32)) as i64,
        Act::ListSize if all.is(own, Kind::List) => PyList_Size(own) as i64,
        Act::ListItem => PyList_GetItem(own, index) as i64,
        Act::TupleSize if all.is(own, Kind::Tuple) => PyTuple_Size(own) as i64,
        Act::TupleItem => PyTuple_GetItem(own, index) as i64,
        Act::NextEntry if all.is(own, Kind::Dict) => {
            let (mut next, mut entry) = (index, (0, 0));
            let found = PyDict_Next(own, &mut next, &mut entry.0, &mut entry.1);
            all.entry = entry;
            if found == 0 { 0 } else { next as i64 }
        }
        Act::Key => all.entry.0 as i64,
        Act::Value => all.entry.1 as i64,
        Act::SetItems if all.is(own, if first == 0 { Kind::Set } else { Kind::Frozen }) => {
            let list = PySequence_List(own);
            all.call.kept.push(list);
            made(cx, list)
        }
        Act::NewList => made(cx, PyList_New(value as isize)),
        Act::SetItem => done(cx, PyList_SetItem(own, index, item)),
        Act::Append => {
            let result = PyList_Append(own, other);
            drop_all(&[other]);
            done(cx, result)
        }
        Act::Cut => done(cx, PyList_SetSlice(own, index, isize::MAX, 0)),
        Act::NewTuple => made(cx, PyTuple_New(value as isize)),
        Act::SetPart => done(cx, PyTuple_SetItem(own, index, item)),
        Act::NewDict => made(cx, PyDict_New()),
        Act::SetEntry => {
            let result = PyDict_SetItem(own, other, item);
            drop_all(&[other, item]);
            done(cx, result)
        }
        Act::ClearDict => {
            PyDict_Clear(own);
            0
        }
        Act::NewSet => made(cx, PySet_New(0)),
        Act::Add => {
            let result = PySet_Add(own, other);
            drop_all(&[other]);
            done(cx, result)
        }
        Act::ClearSet => done(cx, PySet_Clear(own)),
        Act::Freeze => {
            let set = PyFrozenSet_New(own);
            drop_all(&[own]);
            made(cx, set)
        }
        Act::Met => match all.call.by_value.get(own).copied() {
            Some(note) => match &all.call.notes[note] {
                note if note.kind == first as usize => note.object.address() as i64,
                // It is also something else at the same time, as an empty list can be.
                _ => wrong(cx, own),
            },
            None if all.is_of(own, first) => address_in(cx, own),
            None => 0,
        },
        Act::Meet => {
            let (kind, above) = (second as usize & u32::MAX as usize, second >> 32);
            let object = objects::at_address(first);
            all.call.by_value.insert(own, all.call.notes.len());
            all.call.by_object.insert(object.address(), all.call.notes.len());
            let note = Note { value: own, object, kind, above, is_moved: false };
            note.part().map(keep);
            all.call.notes.push(note);
            all.call.notes.len() as i64 - 1
        }
        Act::Notes => all.call.notes.len() as i64,
        Act::NoteValue => all.call.notes[value as usize].value as i64,
        Act::NoteObject => all.call.notes[value as usize].object.address() as i64,
        Act::NoteType => all.call.notes[value as usize].kind as i64,
        Act::Share => {
            let object = objects::at_address(value);
            if let Some(&mut note) = all.call.by_object.get(own) {
                objects::drop(cx, object);
                all.call.notes[note].is_moved = true;
                return keep(all.call.notes[note].value) as i64;
            }
            if object.owners() as i64 <= first {
                return 0;
            }
            let new = stand_for(cx, object, second);
            made(cx, new.unwrap_or(0))
        }
        Act::Owners => objects::at_address(value).owners() as i64,
        Act::LetGo => {
            objects::drop(cx, objects::at_address(value));
            0
        }
        Act::ObjectIn if all.is_of(own, first) => address_in(cx, own),
        Act::ObjectOut => {
            let new = stand_for(cx, objects::at_address(value), first);
            made(cx, new.unwrap_or(0))
        }
        Act::MemberIn if all.is_of(own, first) => all.places.get(own).map_or(0, |place| *place) as i64,
        Act::MemberOut => keep(all.members[value as usize][first as usize]) as i64,
        Act::FlagIn if all.is_of(own, first) => {
            let value = PyObject_GetAttrString(own, c"_value_".as_ptr().cast());
            all.call.kept.push(value);
            made(cx, value)
        }
        Act::FlagOut => {
            let new = call_python(all.classes[first as usize], &[own]);
            drop_all(&[own]);
            made(cx, new)
        }
        Act::TupleOut => {
            let make = PyObject_GetAttrString(all.classes[first as usize], c"_make".as_ptr().cast());
            let new = call_python(make, &[own]);
            drop_all(&[make, own]);
            made(cx, new)
        }
        Act::Lend => {
            // One piece of memory with one dimension, and its format.
            const FLAGS: c_int = 8 | 4;
            let mut view = Box::new(View {
                bytes: null_mut(),
                object: 0,
                size: 0,
                item_size: 0,
                is_fixed: 0,
                dimensions: 0,
                format: null(),
                more: [0; 4],
            });
            if PyObject_GetBuffer(own, &mut *view, FLAGS | first as c_int) < 0 {
                PyErr_Clear();
                return if first == 1 { 0 } else { wrong(cx, own) };
            }
            let format = view.format();
            let format = format.strip_prefix(b"@").unwrap_or(format);
            let is_whole = matches!(format, [one] if b"BbHhIiLlQqNn".contains(one));
            if view.dimensions != 1 || !is_whole {
                return wrong(cx, own);
            }
            let layout = if first == 1 { Layout::List(Type::Byte) } else { Layout::Row(Type::Byte) };
            // SAFETY: Python keeps the memory until the view is released.
            unsafe { lend(cx, layout, view.bytes, view.size, Some(view), second) }
        }
        Act::Format => {
            let view = all.call.loans.last().and_then(|loan| loan.view.as_ref());
            let format = view.expect("it was just made").format();
            let format = PyUnicode_FromStringAndSize(format.as_ptr(), format.len() as isize);
            all.call.kept.push(format);
            made(cx, format)
        }
        // The value isn't what these need.
        Act::IsTrue | Act::ListSize | Act::TupleSize | Act::NextEntry | Act::SetItems => wrong(cx, own),
        Act::ObjectIn | Act::MemberIn | Act::FlagIn => wrong(cx, own),
    }
}

/// Notes for this call that an object borrows memory of Python, and returns its address.
///
/// # Safety
/// The memory has to stay until the call is over.
unsafe fn lend(
    cx: &mut Context,
    layout: Layout,
    bytes: *mut u8,
    size: isize,
    view: Option<Box<View>>,
    above: i64,
) -> i64 {
    let shape = cx.shapes().iter().position(|shape| shape.layout == layout);
    // SAFETY: the caller promises this.
    let object = unsafe { lists::borrow(cx, shape.expect("it is in the program"), bytes, size as usize) };
    python().call.loans.push(Loan { object, view, above });
    object.address() as i64
}

/// The address of the object that one of Python stands for.
fn address_in(cx: &mut Context, value: Handle) -> i64 {
    // SAFETY: the caller knows that its class is based on `Object`.
    match unsafe { *PyObject_GetTypeData(value, python().object) } {
        // Somebody called `__new__` without the class.
        0 => wrong(cx, value),
        address => address as i64,
    }
}

/// The object of Python that stands for one of compiled code, which it takes over. There is only
/// one at a time, so `is` works.
fn stand_for(cx: &mut Context, object: Ref, number: i64) -> Option<Handle> {
    let all = python();
    if let Some(&mut known) = all.known.get(object.address()) {
        objects::drop(cx, object);
        return Some(keep(known));
    }
    let new = there(PyType_GenericAlloc(all.classes[number as usize], 0))?;
    all.known.insert(object.address(), new);
    // SAFETY: these classes are all based on `Object`.
    unsafe { *PyObject_GetTypeData(new, all.object) = object.address() };
    Some(new)
}

/// Writes back what compiled code did to a `bytearray`.
pub fn fill_bytes(cx: &mut Context, value: i64, bytes: List) {
    let (value, bytes) = (value as Handle, bytes.bytes(cx));
    if PyByteArray_Resize(value, bytes.len() as isize) < 0 {
        failed(cx);
        return;
    }
    // SAFETY: it has this size now, and nobody else writes to it.
    unsafe { PyByteArray_AsString(value).cast_mut().copy_from_nonoverlapping(bytes.as_ptr(), bytes.len()) };
}

/// The registers that a function has to leave as they are.
#[cfg(target_arch = "aarch64")]
macro_rules! back {
    () => {
        "ldp x9, x10, [sp, #160]
         str x9, [x10]
         ldp x19, x20, [sp, #16]
         ldp x21, x22, [sp, #32]
         ldp x23, x24, [sp, #48]
         ldp x25, x26, [sp, #64]
         ldp x27, x28, [sp, #80]
         ldp d8, d9, [sp, #96]
         ldp d10, d11, [sp, #112]
         ldp d12, d13, [sp, #128]
         ldp d14, d15, [sp, #144]
         ldp x29, x30, [sp], #176
         ret"
    };
}

/// Calls `inner` with two arguments, and notes in `home` how to get back from anywhere inside of
/// it. The frame of `inner` has no caller, so a traceback ends there.
///
/// # Safety
/// `inner` has to be such a function, or one without arguments.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
unsafe extern "C" fn guard(inner: Inner, own: Handle, values: *const Handle, home: *mut usize) -> Handle {
    naked_asm!(
        "stp x29, x30, [sp, #-176]!",
        "stp x19, x20, [sp, #16]",
        "stp x21, x22, [sp, #32]",
        "stp x23, x24, [sp, #48]",
        "stp x25, x26, [sp, #64]",
        "stp x27, x28, [sp, #80]",
        "stp d8, d9, [sp, #96]",
        "stp d10, d11, [sp, #112]",
        "stp d12, d13, [sp, #128]",
        "stp d14, d15, [sp, #144]",
        "ldr x9, [x3]",
        "stp x9, x3, [sp, #160]",
        "mov x9, sp",
        "str x9, [x3]",
        "mov x29, #0",
        "mov x9, x0",
        "mov x0, x1",
        "mov x1, x2",
        "blr x9",
        back!(),
    )
}

/// Returns 0 from the `guard` that noted this.
///
/// # Safety
/// That call must not be over.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
unsafe extern "C" fn escape(home: usize) -> ! {
    naked_asm!("mov sp, x0", "mov x0, #0", back!())
}

#[cfg(target_arch = "x86_64")]
macro_rules! back {
    () => {
        "pop rcx
         pop rdx
         mov [rcx], rdx
         pop r15
         pop r14
         pop r13
         pop r12
         pop rbx
         pop rbp
         ret"
    };
}

/// The same for another processor.
///
/// # Safety
/// The same.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "C" fn guard(inner: Inner, own: Handle, values: *const Handle, home: *mut usize) -> Handle {
    naked_asm!(
        "push rbp",
        "push rbx",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "push qword ptr [rcx]",
        "push rcx",
        "mov [rcx], rsp",
        "xor ebp, ebp",
        "mov rax, rdi",
        "mov rdi, rsi",
        "mov rsi, rdx",
        "sub rsp, 8",
        "call rax",
        "add rsp, 8",
        back!(),
    )
}

/// The same for another processor.
///
/// # Safety
/// The same.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
unsafe extern "C" fn escape(home: usize) -> ! {
    naked_asm!("mov rsp, rdi", "xor eax, eax", back!())
}
