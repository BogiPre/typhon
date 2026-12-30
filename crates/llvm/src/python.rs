//! The code around a program that CPython imports like one of its own modules.
//!
//! See PEP 793 and PEP 803 for what it expects: a function for each module that returns a table,
//! and only the part of its interface that stays the same in later versions.

use crate::module::{Constants, careful};
use std::fmt::Write;
use typhon_base::Source;
use typhon_ir::{Outlook, Type};

/// What the file with a library offers to Python.
pub struct Library<'l> {
    /// The full names of its modules.
    pub modules: &'l [String],
    /// Code for the runtime's `python.py` that says what the modules have.
    pub code: &'l str,
    pub exports: &'l [Export],
}

/// A function of the file that is run. It takes objects of Python by their addresses, and returns
/// one: the object that it is called on, or 0, and then the arguments.
pub struct Export {
    pub name: String,
    /// The number of its arguments, or `None` if Python always has to sort them.
    pub count: Option<usize>,
}

const START: &str = "\
declare ptr @typhon_python_call(ptr, ptr, i64, ptr, ptr, i64, i64)
declare i32 @typhon_python_import(ptr, i64, ptr)

";

/// The slots of a module: its function, that it only works in the main interpreter, that it needs
/// the lock, and what it was made for.
const EXEC: u16 = 85;
const INTERPRETERS: u16 = 86;
const LOCK: u16 = 87;
const ABI: u16 = 109;
const IS_ADDRESS: u16 = 4;
/// The version of Python, and that this works with and without the lock.
const VERSION: u32 = 0x030f_0000;
const EVERYWHERE: u16 = 1 | 2 | 4;

/// The function that CPython looks for in a file.
pub fn entry_of(module: &str) -> String {
    format!("PyModExport_{}", module.rsplit('.').next().unwrap_or(module))
}

/// The function of the file that is run that brings Python up to date after a call.
pub const BACK: &str = "back";

/// The last name of the module that has the code of all others.
pub const SHARED: &str = "__typhon";

/// The start of the library, and the functions that Python calls.
pub fn wrap(
    library: &Library,
    program: &typhon_lower::Program,
    source: &Source,
    outlook: &Outlook,
    layouts: &[u8],
    constants: &mut Constants,
) -> String {
    let mut out = String::from(START);
    let mut table = vec![];
    let find = |name: &str| {
        let is_it = |&function: &u32| {
            let own = program.tree.functions[function as usize].name;
            source.file_of(own.at) == Source::MAIN && program.name(function) == name
        };
        (0..program.tree.functions.len() as u32).find(is_it).expect("it is in the main file")
    };
    for (number, export) in library.exports.iter().enumerate() {
        let count = export.count.map_or(-1, |count| count as i64);
        let _ = write!(
            out,
            "define internal ptr @p{number}(ptr %own, ptr %args, i64 %count, ptr %names) #0 {{\n  \
             %result = call ptr @typhon_python_call(ptr %own, ptr %args, i64 %count, ptr %names, ptr @q{number}, \
             i64 {number}, i64 {count})\n  ret ptr %result\n}}\n\n"
        );
        out += &inner(&format!("q{number}"), find(&export.name), program, outlook);
        table.push(format!("ptr @p{number}"));
    }
    out += &inner("back", find(BACK), program, outlook);
    let code = library.code.as_bytes();
    let (layouts_size, layouts) = (layouts.len(), constants.bytes(layouts));
    let (code_size, code) = (code.len(), constants.bytes(code));
    let is_alone = library.modules.len() == 1;
    let _ = writeln!(out, "@exports = internal constant [{} x ptr] [{}]", table.len(), table.join(", "));
    let abi = format!("{{ i8, i8, i16, i32, i32 }} {{ i8 1, i8 0, i16 {EVERYWHERE}, i32 {VERSION}, i32 {VERSION} }}");
    let _ = writeln!(out, "@abi = internal constant {abi}");
    let mut names = vec![];
    for (index, module) in library.modules.iter().enumerate() {
        out += &table_of(&index.to_string(), index as i64);
        names.push(format!(
            "{{ ptr, ptr }} {{ ptr {}, ptr @s{index} }}",
            constants.bytes(format!("{module}\0").as_bytes())
        ));
        if is_alone {
            out += &entry(module, "@s0");
        }
    }
    if !is_alone {
        // Another file for each module asks this one for its table.
        out += &table_of("", -1);
        out += &entry(&shared_name(library.modules), "@s");
    }
    let _ = write!(
        out,
        "@names = internal constant [{0} x {{ ptr, ptr }}] [{1}]\n\
         @library = internal constant {{ ptr, ptr, i64, ptr, i64, ptr, ptr, i64, ptr }} {{ ptr @start, ptr {layouts}, \
         i64 {layouts_size}, ptr {code}, i64 {code_size}, ptr @exports, ptr @names, i64 {0}, ptr @back }}\n\n",
        names.len(),
        names.join(", ")
    );
    out
}

/// A function that gets the object that it is called on and the address of its arguments, and calls
/// one of the file that is run with all of them.
fn inner(name: &str, function: u32, program: &typhon_lower::Program, outlook: &Outlook) -> String {
    let count = program.signatures[function as usize].params.len();
    let mut out = format!("define internal i64 @{name}(ptr %own, ptr %args) #0 {{\n  %a0 = ptrtoint ptr %own to i64\n");
    for index in 1..count {
        let place = index - 1;
        let _ = writeln!(
            out,
            "  %p{index} = getelementptr i64, ptr %args, i64 {place}\n  %a{index} = load i64, ptr %p{index}"
        );
    }
    let args: Vec<_> = (0..count).map(|index| format!("%a{index}")).collect();
    let result = "add i64 %answer, 0";
    if outlook.looks[function as usize] {
        out += &careful(function, crate::module::name(Type::Int), "i64", &args, result);
    }
    let args: Vec<_> = args.iter().map(|arg| format!("i64 {arg}")).collect();
    let _ = write!(
        out,
        "  %answer = call fastcc i64 @f{function}({})\n  %result = {result}\n  ret i64 %result\n}}\n\n",
        args.join(", ")
    );
    out
}

const SLOT: &str = "{ i16, i16, i32, ptr }";

/// The name of the module that has the code of several ones.
pub fn shared_name(modules: &[String]) -> String {
    format!("{}{SHARED}", modules[0].split('.').next().unwrap_or_default())
}

/// The slots of a module, and the function in them.
fn table_of(suffix: &str, index: i64) -> String {
    let slot = |id: u16, flags: u16, value: &str| format!("{SLOT} {{ i16 {id}, i16 {flags}, i32 0, ptr {value} }}");
    let slots = [
        slot(EXEC, 0, &format!("@e{suffix}")),
        slot(INTERPRETERS, IS_ADDRESS, "null"),
        slot(LOCK, IS_ADDRESS, "null"),
        slot(ABI, IS_ADDRESS, "@abi"),
        slot(0, 0, "null"),
    ];
    format!(
        "@s{suffix} = internal constant [{} x {SLOT}] [{}]\n\
         define internal i32 @e{suffix}(ptr %module) #0 {{\n  %done = call i32 @typhon_python_import(ptr %module, \
         i64 {index}, ptr @library)\n  ret i32 %done\n}}\n\n",
        slots.len(),
        slots.join(", ")
    )
}

fn entry(module: &str, slots: &str) -> String {
    format!("define ptr @{}() #0 {{\n  ret ptr {slots}\n}}\n\n", entry_of(module))
}

/// The whole code of a further module, whose table is in the file with all the code. There is none
/// yet if something imports it while that file is only starting.
pub fn further(module: &str, modules: &[String]) -> String {
    let (shared, name) = (shared_name(modules), module);
    format!(
        "@shared = private constant [{} x i8] c\"{shared}\\00\"\n\
         @name = private constant [{} x i8] c\"{name}\\00\"\n\
         declare ptr @PyImport_ImportModule(ptr)\n\
         declare ptr @PyObject_GetAttrString(ptr, ptr)\n\
         declare ptr @PyLong_AsVoidPtr(ptr)\n\n\
         define ptr @{}() {{\n  \
         %shared = call ptr @PyImport_ImportModule(ptr @shared)\n  \
         %none = icmp eq ptr %shared, null\n  br i1 %none, label %failed, label %found\n\
         failed:\n  ret ptr null\nfound:\n  \
         %number = call ptr @PyObject_GetAttrString(ptr %shared, ptr @name)\n  \
         %early = icmp eq ptr %number, null\n  br i1 %early, label %failed, label %ready\nready:\n  \
         %table = call ptr @PyLong_AsVoidPtr(ptr %number)\n  ret ptr %table\n}}\n",
        shared.len() + 1,
        name.len() + 1,
        entry_of(module)
    )
}
