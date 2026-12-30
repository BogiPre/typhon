//! The code between CPython and the functions of a program, as typed Python that is compiled
//! together with them. So every conversion has the types, checks and exceptions of any other code.
//!
//! An object of Python is a number here. `builtins.python` of the library says what can be done
//! with one, and `python.py` of the runtime makes the functions and classes that Python sees.

use super::text;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use typhon_abi::python::{Act, Kind};
use typhon_base::{Diagnostic, Source, Span};
use typhon_check::{Checked, Field, Kind as Holds, Member, Ty, Types, Use};
use typhon_llvm::Export;
use typhon_syntax::{
    ClassKind, Expr, ExprId, Given, Like, MethodKind, Offer, Offered, Param, Protocol, Sym, Tree, UnaryOp,
};

pub struct Glue {
    /// The file that is run.
    pub text: String,
    /// What `python.py` has to know.
    pub code: String,
    pub exports: Vec<Export>,
}

/// Modules that change what happens to the whole process.
const TAKES_OVER: [&str; 2] = ["faulthandler", "signal"];

/// How values of a type get to the other side.
#[derive(Clone, PartialEq)]
enum Way {
    Int,
    Float,
    Bool,
    None,
    Text,
    Bytes,
    /// `bytearray`
    Room,
    /// `memoryview`, which only a parameter can be.
    View,
    List(Ty),
    /// `tuple[int, ...]`
    Row(Ty),
    Dict(Ty, Ty),
    Set(Ty),
    /// `frozenset`
    Frozen(Ty),
    Tuple(Vec<Ty>),
    Choice(Vec<Ty>),
    Object(u16),
    Enum(u16),
    Flag(u16),
    /// A named tuple.
    Named(u16),
}

impl Way {
    /// Whether both sides can change such a value, so that they have to see the same one.
    fn is_shared(&self) -> bool {
        matches!(self, Way::Room | Way::List(_) | Way::Dict(..) | Way::Set(_))
    }

    /// What `isinstance` asks for.
    fn test(&self) -> Option<(&'static str, Kind)> {
        Some(match self {
            Way::Int => ("int", Kind::Int),
            Way::Float => ("float", Kind::Float),
            Way::Bool => ("bool", Kind::Bool),
            Way::Text => ("str", Kind::Text),
            Way::Bytes => ("bytes", Kind::Bytes),
            Way::Room => ("bytearray", Kind::Room),
            Way::List(_) => ("list", Kind::List),
            Way::Row(_) | Way::Tuple(_) => ("tuple", Kind::Tuple),
            Way::Dict(..) => ("dict", Kind::Dict),
            Way::Set(_) => ("set", Kind::Set),
            Way::Frozen(_) => ("frozenset", Kind::Frozen),
            _ => return None,
        })
    }
}

/// The function that brings a value in, the one that brings it out, and the one that brings what
/// Python has up to date.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    In,
    Out,
    Back,
}

/// Lines of a function, with how far they are indented.
struct Body {
    lines: String,
    depth: usize,
    /// How many variables it has made up.
    made: usize,
}

impl Body {
    fn new(depth: usize) -> Body {
        Body { lines: String::new(), depth, made: 0 }
    }

    fn line(&mut self, text: impl AsRef<str>) {
        let _ = writeln!(self.lines, "{}{}", "    ".repeat(self.depth), text.as_ref());
    }

    /// A new variable with this value.
    fn keep(&mut self, value: &str) -> String {
        self.made += 1;
        let name = format!("v{}", self.made);
        self.line(format!("{name} = {value}"));
        name
    }
}

/// What a parameter is if a call leaves it out.
enum Default {
    Needed,
    /// Text that means the same in Python.
    Same(String),
    /// Only the function itself knows.
    Unknown,
}

struct Taken {
    name: String,
    ty: Ty,
    default: Default,
    given: Given,
}

/// What Python sees of an export.
#[derive(Default)]
struct Shown {
    /// As in "area() argument 'r' must be float".
    name: String,
    /// As in "Circle.area() takes 1 positional argument".
    called: String,
    /// The parameter for the object or class that it is called on.
    own: Option<String>,
    doc: Option<String>,
    /// What Python hears about another type, if that isn't an error.
    foreign: Option<&'static str>,
    /// Whether errors say which argument they are about.
    has_one: bool,
}

struct Writer<'w> {
    source: &'w Source,
    tree: &'w Tree<'w>,
    checked: &'w Checked,
    known: &'w Types,
    types: Vec<Ty>,
    /// What each type is for `python.py`.
    told: Vec<String>,
    numbers: HashMap<Ty, usize>,
    /// The functions that something needs, and how many of them are written.
    sides: Vec<(usize, Side)>,
    text: String,
    exports: Vec<Export>,
    /// The number of parameters of each export.
    sizes: Vec<usize>,
    /// What `python.py` has to know about each export.
    rows: Vec<String>,
    docs: String,
    /// The exports for functions, which several modules can offer.
    functions: HashMap<u32, usize>,
    /// The files that Python imports.
    modules: &'w [usize],
    /// The files of the library that the code needs.
    libraries: BTreeSet<usize>,
    problems: Vec<Diagnostic>,
}

/// Why something can't cross, and where the code says so.
type Refusal = (Span, String);

/// The operators whose other side has a say if this one doesn't take its type.
const OPERATORS: &[(&str, &str)] = &[
    ("__add__", "+"),
    ("__and__", "&"),
    ("__eq__", "=="),
    ("__floordiv__", "//"),
    ("__ge__", ">="),
    ("__gt__", ">"),
    ("__le__", "<="),
    ("__lshift__", "<<"),
    ("__lt__", "<"),
    ("__matmul__", "@"),
    ("__mod__", "%"),
    ("__mul__", "*"),
    ("__ne__", "!="),
    ("__or__", "|"),
    ("__pow__", "**"),
    ("__rshift__", ">>"),
    ("__sub__", "-"),
    ("__truediv__", "/"),
    ("__xor__", "^"),
];

/// Methods that only the class itself needs.
const INSIDE: &[&str] = &["__del__", "__init__", "__init_subclass__", "__new__", "__post_init__", "__set_name__"];

fn act(act: Act, args: [&str; 3]) -> String {
    format!("PythonDo({}, {})", act as usize, args.join(", "))
}

/// A text as Python writes it.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            c if c.is_control() => _ = write!(out, "\\x{:02x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

fn or_none(text: Option<&String>) -> String {
    text.map_or("None".into(), |text| quoted(text))
}

/// Writes the code for everything that these modules offer, or says what can't cross.
pub fn write(source: &Source, tree: &Tree, checked: &Checked, modules: &[usize]) -> Result<Glue, Vec<Diagnostic>> {
    let mut writer = Writer {
        source,
        tree,
        checked,
        known: &checked.known,
        types: vec![],
        told: vec![],
        numbers: HashMap::new(),
        sides: vec![],
        text: String::new(),
        exports: vec![],
        sizes: vec![],
        rows: vec![],
        docs: String::new(),
        functions: HashMap::new(),
        modules,
        libraries: BTreeSet::new(),
        problems: vec![],
    };
    let modules: Vec<String> = modules.iter().map(|&file| writer.module(file)).collect();
    let errors = writer.errors();
    let mut written = 0;
    while written < writer.sides.len() {
        let (number, side) = writer.sides[written];
        written += 1;
        match side {
            Side::In => writer.define_in(number),
            Side::Out => writer.define_out(number),
            Side::Back => writer.define_back(number),
        }
    }
    writer.define_all_back();
    if !writer.problems.is_empty() {
        return Err(writer.problems);
    }
    let mut text = String::from("from builtins.python import *\n");
    for file in (Source::IMPORTED..source.files().len()).chain(writer.libraries.iter().copied()) {
        let _ = writeln!(text, "import {} as m{file}", source.files()[file].module);
    }
    text += HELPERS;
    text += &writer.text;
    // Code that nobody knows the caller of has to be ready for any number, and this looks like one.
    text += "if HideInt(0) != 0:\n    back(HideInt(0))\n";
    for (number, size) in writer.sizes.iter().enumerate() {
        let _ = writeln!(text, "    export_{number}({})", vec!["HideInt(0)"; size + 1].join(", "));
    }
    let code = format!(
        "\nexports = [\n{}]\ndocs = {{{}}}\ntypes = [\n{}]\nmodules = [\n{}]\n{errors}",
        writer.rows.concat(),
        writer.docs,
        writer.told.iter().map(|told| format!("{told},\n")).collect::<String>(),
        modules.concat(),
    );
    Ok(Glue { text, code, exports: writer.exports })
}

const HELPERS: &str = "
def out_int(value: int) -> int:
    if -0x8000000000000000 <= value <= 0x7FFFFFFFFFFFFFFF:
        return PythonOfInt(value)
    return PythonOfText(hex(value), 1)

def same_float(a: float, b: float) -> bool:
    return a == b and (a != 0.0 or str(a) == str(b)) or a != a and b != b

";

impl<'w> Writer<'w> {
    // Types

    fn way(&self, ty: Ty) -> Option<Way> {
        Some(match ty {
            Ty::Int => Way::Int,
            Ty::Float => Way::Float,
            Ty::Bool => Way::Bool,
            Ty::None => Way::None,
            Ty::Str => Way::Text,
            Ty::List(_) => match (self.known.kind(ty)?, self.known.item(ty)?) {
                (Holds::Bytes, _) => Way::Bytes,
                (Holds::ByteArray, _) => Way::Room,
                (Holds::Tuple, item) => Way::Row(item),
                (_, item) => Way::List(item),
            },
            Ty::Dict(_) if self.known.is_record(ty) => return None,
            Ty::Dict(_) => {
                let (key, value) = self.known.entry(ty)?;
                Way::Dict(key, value)
            }
            Ty::Set(_) => Way::Set(self.known.item(ty)?),
            Ty::Tuple(_) => Way::Tuple(self.known.parts(ty)?.to_vec()),
            Ty::Maybe(_) => Way::Choice([vec![Ty::None], self.flat(self.known.sure(ty))].concat()),
            Ty::Union(_) => Way::Choice(self.known.choices(ty).iter().flat_map(|&one| self.flat(one)).collect()),
            Ty::Class(class) => return self.way_of_class(class),
            _ => return None,
        })
    }

    /// The parts of a type that is a union, and of those in there.
    fn flat(&self, ty: Ty) -> Vec<Ty> {
        match self.way(ty) {
            Some(Way::Choice(all)) => all,
            _ => vec![ty],
        }
    }

    fn way_of_class(&self, number: u16) -> Option<Way> {
        let class = &self.known.classes[number as usize];
        if class.kind == ClassKind::Union {
            return Some(Way::Choice(class.of.iter().map(|&of| Ty::Class(of)).collect()));
        }
        let written = &self.tree.classes[number as usize];
        if Source::is_library(written.file as usize) {
            return match self.tree.name(written.name) {
                // Its only part is a set.
                "frozenset" => self.known.item(class.fields.first()?.ty?).map(Way::Frozen),
                "memoryview" => Some(Way::View),
                _ => None,
            };
        }
        if class.kind != ClassKind::Written || Source::is_library(written.file as usize) || written.generic.is_some() {
            return None;
        }
        Some(match written.like {
            _ if written.is_flag => Way::Flag(number),
            _ if written.is_enum() => Way::Enum(number),
            Like::Tuple => Way::Named(number),
            _ if class.protocol != Protocol::No || !self.is_of_program(number) => return None,
            _ => Way::Object(number),
        })
    }

    /// The class of the program that one is based on. Those of the library have objects that Python
    /// would take for something else.
    fn base(&self, number: u16) -> Result<Option<u16>, ()> {
        let Some(base) = self.known.classes[number as usize].base else { return Ok(None) };
        let written = &self.tree.classes[base as usize];
        if Source::is_library(written.file as usize) || written.generic.is_some() { Err(()) } else { Ok(Some(base)) }
    }

    /// Whether a class and everything above it is a part of the program.
    fn is_of_program(&self, number: u16) -> bool {
        self.base(number).is_ok_and(|base| base.is_none_or(|base| self.is_of_program(base)))
    }

    /// Whether everything in a type can cross. `open` has the types around it. One that is a part of
    /// itself has no end when it is written out, unless a named tuple is in between.
    fn can_cross(&self, ty: Ty, open: &mut Vec<Ty>) -> bool {
        let is_named = |ty: &Ty| matches!(self.way(*ty), Some(Way::Named(_)));
        if open.contains(&ty) {
            return is_named(&ty);
        }
        open.push(ty);
        let can = match self.way(ty) {
            None | Some(Way::View) => false,
            Some(Way::List(item) | Way::Row(item) | Way::Set(item) | Way::Frozen(item)) => self.can_cross(item, open),
            Some(Way::Dict(key, value)) => self.can_cross(key, open) && self.can_cross(value, open),
            Some(Way::Tuple(parts)) => parts.iter().all(|&part| self.can_cross(part, open)),
            Some(Way::Named(class)) => {
                let mut open = open.iter().copied().filter(is_named).collect();
                let fields = &self.known.classes[class as usize].fields;
                fields.iter().all(|field| field.ty.is_some_and(|ty| self.can_cross(ty, &mut open)))
            }
            Some(Way::Choice(all)) => {
                // Nobody can tell a `list[int]` from a `list[str]` without a look at the items.
                let mut kinds: Vec<_> = all.iter().filter_map(|&ty| self.way(ty)?.test()).map(|test| test.0).collect();
                kinds.sort_unstable();
                kinds.is_sorted_by(|a, b| a < b) && all.iter().all(|&ty| self.can_cross(ty, open))
            }
            Some(_) => true,
        };
        open.pop();
        can
    }

    /// A type as this file writes it.
    fn text_of(&self, ty: Ty) -> String {
        let all = |types: &[Ty], between| types.iter().map(|&ty| self.text_of(ty)).collect::<Vec<_>>().join(between);
        match self.way(ty) {
            Some(Way::List(item)) => format!("list[{}]", self.text_of(item)),
            Some(Way::Row(item)) => format!("tuple[{}, ...]", self.text_of(item)),
            Some(Way::Set(item)) => format!("set[{}]", self.text_of(item)),
            Some(Way::Frozen(item)) => format!("frozenset[{}]", self.text_of(item)),
            Some(Way::Dict(key, value)) => format!("dict[{}]", all(&[key, value], ", ")),
            Some(Way::Tuple(parts)) if parts.is_empty() => "tuple[()]".into(),
            Some(Way::Tuple(parts)) => format!("tuple[{}]", all(&parts, ", ")),
            Some(Way::Choice(parts)) => all(&parts, " | "),
            Some(Way::Object(class) | Way::Enum(class) | Way::Flag(class) | Way::Named(class)) => {
                self.class_text(class)
            }
            _ => self.known.name(ty),
        }
    }

    fn class_text(&self, class: u16) -> String {
        let written = &self.tree.classes[class as usize];
        format!("m{}.{}", written.file, self.tree.name_of_class(written.name))
    }

    /// The number of a type. Bases come before the classes that need them.
    fn number(&mut self, ty: Ty) -> usize {
        if let Some(&number) = self.numbers.get(&ty) {
            return number;
        }
        if let Some(Way::Object(class)) = self.way(ty)
            && let Ok(Some(base)) = self.base(class)
        {
            self.number(Ty::Class(base));
        }
        let number = self.types.len();
        self.numbers.insert(ty, number);
        self.types.push(ty);
        self.told.push("(\"other\",)".into());
        let told = match self.way(ty) {
            Some(Way::Object(class)) => self.object_class(class),
            Some(Way::Enum(class)) => {
                let text = self.class_text(class);
                let _ = write!(
                    self.text,
                    "members_{number}: list[{text}] = list({text})\nplaces_{number}: dict[{text}, int] = \
                     {{member: index for index, member in enumerate(members_{number})}}\n\n"
                );
                self.value_class("enum", class)
            }
            Some(Way::Flag(class)) => self.value_class("flag", class),
            Some(Way::Named(class)) => self.value_class("tuple", class),
            None if let Ty::Class(class) = ty => self.value_class("error", class),
            _ => return number,
        };
        self.told[number] = told;
        // Something typed as its base can be an object of a class below.
        if let Some(Way::Object(class)) = self.way(ty) {
            for &below in &self.known.classes[class as usize].below {
                if self.way_of_class(below).is_some() {
                    self.number(Ty::Class(below));
                }
            }
        }
        number
    }

    fn need(&mut self, ty: Ty, side: Side) -> usize {
        let number = self.number(ty);
        if !self.sides.contains(&(number, side)) {
            self.sides.push((number, side));
            if side == Side::In && self.way(ty).is_some_and(|way| way.is_shared()) {
                self.need(ty, Side::Back);
            }
        }
        number
    }

    // Conversions

    /// The value for an object of Python. `above` is the note about what it is in.
    fn into(&mut self, ty: Ty, given: &str, above: &str) -> String {
        match self.way(ty) {
            Some(Way::Int) => format!("PythonToInt({given})"),
            Some(Way::Float) => format!("PythonToFloat({given})"),
            Some(Way::Bool) => format!("({} == 1)", act(Act::IsTrue, [given, "0", "0"])),
            Some(Way::Text) => format!("PythonToText({given})"),
            Some(Way::Bytes) => format!("PythonToBytes({given})"),
            _ => format!("in_{}({given}, {above})", self.need(ty, Side::In)),
        }
    }

    /// The object of Python for the value in a variable. `owners` says how many the object of a
    /// value has if nobody but this code can reach it.
    fn out(&mut self, body: &mut Body, ty: Ty, value: &str, owners: &str) -> String {
        let number = self.number(ty).to_string();
        let way = self.way(ty).expect("the type can cross");
        match way {
            Way::Int => format!("out_int({value})"),
            Way::Float => format!("PythonOfFloat({value})"),
            Way::Bool => act(Act::Constant, [&format!("2 if {value} else 1"), "0", "0"]),
            Way::None => act(Act::Constant, ["0", "0", "0"]),
            Way::Text => format!("PythonOfText({value}, 0)"),
            Way::Bytes => format!("PythonOfBytes({value}, 0)"),
            Way::Enum(_) => act(Act::MemberOut, [&number, &format!("places_{number}[{value}]"), "0"]),
            Way::Flag(_) => act(Act::FlagOut, [&format!("PythonOfInt({value}.value)"), &number, "0"]),
            Way::Object(_) | Way::Frozen(_) => {
                self.need(ty, Side::Out);
                format!("out_{number}({value})")
            }
            Way::Room | Way::List(_) | Way::Row(_) | Way::Dict(..) | Way::Set(_) => {
                self.need(ty, Side::Out);
                format!("out_{number}(PythonHand({value}), {owners})")
            }
            Way::Tuple(parts) => {
                let places = (0..parts.len()).map(|index| format!("{value}[{index}]")).collect::<Vec<_>>();
                self.parts_out(body, &parts, &places, owners)
            }
            Way::Named(class) => {
                let fields = &self.known.classes[class as usize].fields;
                let parts: Vec<Ty> = fields.iter().filter_map(|field| field.ty).collect();
                let places: Vec<_> = fields.iter().map(|f| format!("{value}.{}", self.tree.name(f.name))).collect();
                let tuple = self.parts_out(body, &parts, &places, "0");
                act(Act::TupleOut, [&tuple, &number, "0"])
            }
            Way::Choice(all) => {
                body.made += 1;
                let result = format!("v{}", body.made);
                for (index, &one) in self.in_order(all.clone()).iter().enumerate() {
                    let test = match self.way(one).expect("every part can cross") {
                        _ if index + 1 == all.len() => "else:".into(),
                        Way::None => format!("if {value} is None:"),
                        way => {
                            let name = way.test().map_or_else(|| self.text_of(one), |test| test.0.into());
                            format!("{}if isinstance({value}, {name}):", if index == 0 { "" } else { "el" })
                        }
                    };
                    body.line(test);
                    body.depth += 1;
                    let one = self.out(body, one, value, owners);
                    body.line(format!("{result} = {one}"));
                    body.depth -= 1;
                }
                result
            }
            Way::View => unreachable!("only a parameter can be one"),
        }
    }

    /// The types of a union in an order where a test never finds a later one.
    fn in_order(&self, mut all: Vec<Ty>) -> Vec<Ty> {
        let rank = |ty: &Ty| match ty {
            Ty::None => (0, 0),
            Ty::Bool => (1, 0),
            Ty::Class(class) => (2, -(self.known.above(*class).count() as i32)),
            _ => (3, 0),
        };
        all.sort_by_key(rank);
        all
    }

    fn parts_out(&mut self, body: &mut Body, parts: &[Ty], places: &[String], owners: &str) -> String {
        let tuple = body.keep(&act(Act::NewTuple, [&parts.len().to_string(), "0", "0"]));
        // What is in a tuple that others may have too belongs to them as well.
        let owners = if owners == "1" { "1" } else { "0" };
        for (index, (&part, place)) in parts.iter().zip(places).enumerate() {
            let place = body.keep(place);
            let item = self.out(body, part, &place, owners);
            body.line(act(Act::SetPart, [&tuple, &index.to_string(), &item]));
        }
        tuple
    }

    fn define_in(&mut self, number: usize) {
        let ty = self.types[number];
        let text = self.text_of(ty);
        let mut body = Body::new(1);
        let k = number.to_string();
        let way = self.way(ty).expect("the type can cross");
        if way.is_shared() {
            body.line(format!("known = {}", act(Act::Met, ["given", &k, "0"])));
            body.line("if known != 0:\n        return WeakObject(known)");
        }
        let meet = act(Act::Meet, ["given", "PythonHand(result)", &format!("{number} + above * 4294967296")]);
        match way {
            Way::None => unreachable!("no type is only this one"),
            Way::Room => {
                let kind = act(Act::Kind, ["given", "0", "0"]);
                let wrong = act(Act::Wrong, ["given", "0", "0"]);
                body.line(format!("if {kind} != {}:\n        {wrong}", Kind::Room as usize));
                body.line("result = bytearray(PythonToBytes(given))");
                body.line(meet);
                body.line("return result");
            }
            Way::List(item) => {
                body.line(format!("size = {}", act(Act::ListSize, ["given", "0", "0"])));
                body.line(format!("result: {text} = []"));
                body.line(format!("note = {meet}"));
                body.line("for index in range(size):");
                body.line(format!("    item = {}", act(Act::ListItem, ["given", "index", "0"])));
                let item = self.into(item, "item", "note");
                body.line(format!("    result.append({item})"));
                body.line("return result");
            }
            Way::Row(item) => {
                body.line(format!("size = {}", act(Act::TupleSize, ["given", "0", "0"])));
                body.line(format!("result: list[{}] = []", self.text_of(item)));
                body.line("for index in range(size):");
                body.line(format!("    item = {}", act(Act::TupleItem, ["given", "index", "0"])));
                let item = self.into(item, "item", "above");
                body.line(format!("    result.append({item})"));
                body.line("return tuple(result)");
            }
            Way::Dict(key, value) => {
                body.line(format!("at = {}", act(Act::NextEntry, ["given", "0", "0"])));
                body.line(format!("result: {text} = {{}}"));
                body.line(format!("note = {meet}"));
                body.line("while at != 0:");
                body.line(format!("    key = {}", act(Act::Key, ["0", "0", "0"])));
                body.line(format!("    value = {}", act(Act::Value, ["0", "0", "0"])));
                let (key, value) = (self.into(key, "key", "note"), self.into(value, "value", "note"));
                body.line(format!("    result[{key}] = {value}"));
                body.line(format!("    at = {}", act(Act::NextEntry, ["given", "at", "0"])));
                body.line("return result");
            }
            Way::Set(item) | Way::Frozen(item) => {
                let is_shared = way.is_shared();
                let kind = if is_shared { "0" } else { "1" };
                body.line(format!("items = {}", act(Act::SetItems, ["given", kind, "0"])));
                body.line(format!("result: set[{}] = set()", self.text_of(item)));
                body.line(format!("note = {}", if is_shared { &meet } else { "above" }));
                body.line(format!("for index in range({}):", act(Act::ListSize, ["items", "0", "0"])));
                body.line(format!("    item = {}", act(Act::ListItem, ["items", "index", "0"])));
                let item = self.into(item, "item", "note");
                body.line(format!("    result.add({item})"));
                body.line(if is_shared { "return result" } else { "return frozenset(result)" });
            }
            Way::Tuple(parts) => {
                let size = act(Act::TupleSize, ["given", "0", "0"]);
                let wrong = act(Act::Wrong, ["given", "0", "0"]);
                body.line(format!("if {size} != {}:\n        {wrong}", parts.len()));
                let parts = self.parts_in(&parts, "above");
                body.line(format!("return ({parts})"));
            }
            Way::Named(class) => {
                let is_it = act(Act::Is, ["given", &k, "0"]);
                let wrong = act(Act::Wrong, ["given", "0", "0"]);
                body.line(format!("if {is_it} == 0:\n        {wrong}"));
                let fields = &self.known.classes[class as usize].fields;
                let parts: Vec<Ty> = fields.iter().filter_map(|field| field.ty).collect();
                let parts = self.parts_in(&parts, "above");
                body.line(format!("return {text}({parts})"));
            }
            Way::Choice(all) => {
                body.line(format!("kind = {}", act(Act::Kind, ["given", "0", "0"])));
                for (index, &one) in self.in_order(all.clone()).iter().enumerate() {
                    let way = self.way(one).expect("every part can cross");
                    let is_last = index + 1 == all.len();
                    let kind = way.test().map(|test| format!("kind == {}", test.1 as usize));
                    let test = match way {
                        _ if is_last => String::new(),
                        Way::None => format!("if kind == {}: ", Kind::None as usize),
                        way => {
                            let is_it = act(Act::Is, ["given", &self.number(one).to_string(), "0"]);
                            match kind {
                                Some(kind) if way.is_shared() => format!("if {kind} or {is_it} != 0: "),
                                Some(kind) => format!("if {kind}: "),
                                None => format!("if {is_it} != 0: "),
                            }
                        }
                    };
                    let value = if one == Ty::None { "None".into() } else { self.into(one, "given", "above") };
                    body.line(format!("{test}return {value}"));
                }
            }
            Way::Object(_) => body.line(format!("return WeakObject({})", act(Act::ObjectIn, ["given", &k, "0"]))),
            Way::Enum(_) => body.line(format!("return members_{k}[{}]", act(Act::MemberIn, ["given", &k, "0"]))),
            Way::Flag(_) => {
                body.line(format!("return {text}(PythonToInt({}))", act(Act::FlagIn, ["given", &k, "0"])));
            }
            Way::View => {
                let lend = |can_change| act(Act::Lend, ["given", can_change, "above"]);
                let format = act(Act::Format, ["0", "0", "0"]);
                body.line(format!("changing = {}", lend("1")));
                body.line("if changing != 0:");
                body.line("    room: bytearray = WeakObject(changing)");
                body.line("    result = memoryview(room)");
                body.line("else:");
                body.line(format!("    data: bytes = WeakObject({})", lend("0")));
                body.line("    result = memoryview(data)");
                body.line(format!("return result.cast(PythonToText({format}))"));
            }
            Way::Int | Way::Float | Way::Bool | Way::Text | Way::Bytes => unreachable!("these need no function"),
        }
        let _ = writeln!(self.text, "def in_{number}(given: int, above: int) -> {text}:\n{}", body.lines);
    }

    fn parts_in(&mut self, parts: &[Ty], above: &str) -> String {
        let mut all = String::new();
        for (index, &part) in parts.iter().enumerate() {
            let part = self.into(part, &act(Act::TupleItem, ["given", &index.to_string(), "0"]), above);
            all += &(part + ", ");
        }
        all
    }

    fn define_out(&mut self, number: usize) {
        let ty = self.types[number];
        let (text, k) = (self.text_of(ty), number.to_string());
        let mut body = Body::new(1);
        let way = self.way(ty).expect("the type can cross");
        if let Way::Object(class) = way {
            let mut below = self.known.classes[class as usize].below.clone();
            below.retain(|&below| self.way_of_class(below).is_some());
            below.sort_by_key(|&below| std::cmp::Reverse(self.known.above(below).count()));
            for class in below {
                let of = self.number(Ty::Class(class)).to_string();
                body.line(format!("if isinstance(value, {}):", self.class_text(class)));
                body.line(format!("    return {}", act(Act::ObjectOut, ["PythonHand(value)", &of, "0"])));
            }
            body.line(format!("return {}", act(Act::ObjectOut, ["PythonHand(value)", &k, "0"])));
            let _ = writeln!(self.text, "def out_{number}(value: {text}) -> int:\n{}", body.lines);
            return;
        }
        if let Way::Frozen(item) = way {
            body.line(format!("result = {}", act(Act::NewSet, ["0", "0", "0"])));
            self.fill(&mut body, &Way::Set(item), "result");
            body.line(format!("return {}", act(Act::Freeze, ["result", "0", "0"])));
            let _ = writeln!(self.text, "def out_{number}(value: {text}) -> int:\n{}", body.lines);
            return;
        }
        if way.is_shared() {
            self.told[number] = self.view(ty, &way);
            body.line(format!("known = {}", act(Act::Share, ["hand", "owners", &k])));
            body.line("if known != 0:\n        return known");
        } else {
            body.line(format!("inner = 2 if {} <= owners else 0", act(Act::Owners, ["hand", "0", "0"])));
        }
        body.line(format!("value: {text} = WeakObject(hand)"));
        body.line(act(Act::LetGo, ["hand", "0", "0"]));
        match way {
            Way::Room => body.line("return PythonOfBytes(value, 1)"),
            Way::List(item) | Way::Row(item) => {
                let is_list = way.is_shared();
                let (new, set) = if is_list { (Act::NewList, Act::SetItem) } else { (Act::NewTuple, Act::SetPart) };
                body.line(format!("result = {}", act(new, ["len(value)", "0", "0"])));
                body.line("for index, item in enumerate(value):");
                body.depth += 1;
                let item = self.out(&mut body, item, "item", if is_list { "2" } else { "inner" });
                body.line(act(set, ["result", "index", &item]));
                body.depth -= 1;
                body.line("return result");
            }
            _ => {
                let new = if matches!(way, Way::Set(_)) { Act::NewSet } else { Act::NewDict };
                body.line(format!("result = {}", act(new, ["0", "0", "0"])));
                self.fill(&mut body, &way, "result");
                body.line("return result");
            }
        }
        let _ = writeln!(self.text, "def out_{number}(hand: int, owners: int) -> int:\n{}", body.lines);
    }

    /// Puts everything of a set or a dictionary into one of Python.
    fn fill(&mut self, body: &mut Body, way: &Way, to: &str) {
        match *way {
            Way::Dict(key, value) => {
                body.line("for key, item in value.items():");
                body.depth += 1;
                let key = self.out(body, key, "key", "0");
                let key = body.keep(&key);
                let item = self.out(body, value, "item", "2");
                body.line(act(Act::SetEntry, [to, &key, &item]));
            }
            Way::Set(item) => {
                body.line("for item in value:");
                body.depth += 1;
                let item = self.out(body, item, "item", "0");
                body.line(act(Act::Add, [to, &item, "0"]));
            }
            _ => unreachable!("only these have no order"),
        }
        body.depth -= 1;
    }

    /// Whether what Python has in `given` is still the same, as far as that is worth a look.
    fn same(&mut self, ty: Ty, value: &str, given: &str) -> Option<String> {
        let old = |writer: &mut Self| writer.into(ty, given, "0");
        match self.way(ty)? {
            Way::Float => Some(format!("same_float({}, {value})", old(self))),
            Way::Int | Way::Bool | Way::Text | Way::Bytes => Some(format!("{} == {value}", old(self))),
            _ => None,
        }
    }

    fn define_back(&mut self, number: usize) {
        let ty = self.types[number];
        let text = self.text_of(ty);
        let mut body = Body::new(1);
        body.line(format!("value: {text} = WeakObject(hand)"));
        let way = self.way(ty).expect("the type can cross");
        match way {
            Way::Room => body.line("PythonFill(given, value)"),
            Way::List(item) => {
                body.line(format!("size = {}", act(Act::ListSize, ["given", "0", "0"])));
                body.line("if len(value) < size:");
                body.line(format!("    {}", act(Act::Cut, ["given", "len(value)", "0"])));
                body.line("for index, item in enumerate(value):");
                body.depth += 1;
                let old = act(Act::ListItem, ["given", "index", "0"]);
                if let Some(same) = self.same(item, "item", &old) {
                    body.line(format!("if index < size and {same}:\n            continue"));
                }
                let new = self.out(&mut body, item, "item", "2");
                let new = body.keep(&new);
                body.line("if index < size:");
                body.line(format!("    {}", act(Act::SetItem, ["given", "index", &new])));
                body.line("else:");
                body.line(format!("    {}", act(Act::Append, ["given", &new, "0"])));
            }
            Way::Set(item) => {
                body.line(format!("items = {}", act(Act::SetItems, ["given", "0", "0"])));
                body.line(format!("size = {}", act(Act::ListSize, ["items", "0", "0"])));
                body.line("if size == len(value):\n        is_same = True\n        for index in range(size):");
                let old = self.into(item, &act(Act::ListItem, ["items", "index", "0"]), "0");
                body.line(format!("        if {old} not in value:\n                is_same = False"));
                body.line("    if is_same:\n            return");
                body.line(act(Act::ClearSet, ["given", "0", "0"]));
                self.fill(&mut body, &way, "given");
            }
            Way::Dict(key, item) => {
                let (old_key, old) = (act(Act::Key, ["0", "0", "0"]), act(Act::Value, ["0", "0", "0"]));
                if let Some(same_key) = self.same(key, "key", &old_key) {
                    let next = act(Act::NextEntry, ["given", "at", "0"]);
                    body.line("at = 0\n    is_same = True\n    for key, item in value.items():");
                    body.depth += 1;
                    body.line(format!("at = {next}"));
                    body.line(format!(
                        "if at == 0 or not ({same_key}):\n            is_same = False\n            break"
                    ));
                    let same = self.same(item, "item", &old).unwrap_or("False".into());
                    body.line(format!("if not ({same}):"));
                    body.depth += 1;
                    let (key, item) = (self.out(&mut body, key, "key", "0"), self.out(&mut body, item, "item", "2"));
                    body.line(act(Act::SetEntry, ["given", &key, &item]));
                    body.depth -= 2;
                    body.line(format!("if is_same and {next} == 0:\n        return"));
                }
                body.line(act(Act::ClearDict, ["given", "0", "0"]));
                self.fill(&mut body, &way, "given");
            }
            _ => unreachable!("nobody can change the others"),
        }
        let _ = writeln!(self.text, "def back_{number}(given: int, hand: int) -> None:\n{}", body.lines);
    }

    /// The function that the runtime calls after an export that got something that can change, and
    /// with a 1 when Python ends.
    fn define_all_back(&mut self) {
        self.text += "def back(own: int) -> int:\n    try:\n";
        let has_ends = self.tree.functions.iter().any(|function| self.tree.name(function.name) == "_run_exitfuncs");
        if has_ends {
            self.text.insert_str(0, "import atexit\n");
            self.text += "        if own != 0:\n            atexit._run_exitfuncs()\n            return 1\n";
        }
        let all: Vec<usize> = self.sides.iter().filter(|side| side.1 == Side::Back).map(|side| side.0).collect();
        if !all.is_empty() {
            let _ = writeln!(self.text, "        for note in range({}):", act(Act::Notes, ["0", "0", "0"]));
            for (name, what) in [("kind", Act::NoteType), ("given", Act::NoteValue), ("hand", Act::NoteObject)] {
                let _ = writeln!(self.text, "            {name} = {}", act(what, ["note", "0", "0"]));
            }
            for number in all {
                let _ =
                    writeln!(self.text, "            if kind == {number}:\n                back_{number}(given, hand)");
            }
        }
        self.text += "        return 1\n    except BaseException as error:\n        return PythonNote(error, -1)\n\n";
    }

    // Functions

    /// Adds a function that Python can call. `end` gets the names of the arguments, and writes what
    /// is done with them, which returns an object.
    fn export(
        &mut self,
        shown: Shown,
        taken: &[Taken],
        start: &str,
        end: &dyn Fn(&mut Self, &mut Body, &[String]),
    ) -> usize {
        let number = self.exports.len();
        // The types of the arguments can need further exports.
        let is_simple = taken.iter().all(|one| matches!(one.given, Given::ByPlace | Given::ByPlaceOrName));
        let count = is_simple.then_some(taken.len());
        self.exports.push(Export { name: format!("export_{number}"), count });
        self.sizes.push(taken.len());
        self.rows.push(String::new());
        let mut body = Body::new(2);
        let mut names = vec![];
        for (place, one) in taken.iter().enumerate() {
            body.line(format!("place = {place}"));
            let value = self.into(one.ty, &format!("a{place}"), &(-1 - place as i64).to_string());
            if let Default::Unknown = one.default {
                let kind = act(Act::Kind, [&format!("a{place}"), "0", "0"]);
                body.line(format!("if {kind} != {}:", Kind::Missing as usize));
                body.line(format!("    p{place} = {value}"));
            } else {
                body.line(format!("p{place} = {value}"));
            }
            names.push(match one.given {
                Given::Rest => format!("*p{place}"),
                Given::Others => format!("**p{place}"),
                Given::ByName => format!("{}=p{place}", one.name),
                _ => format!("p{place}"),
            });
        }
        body.line("place = -1");
        if !start.is_empty() {
            body.line(start);
        }
        let unknown: Vec<usize> =
            (0..taken.len()).filter(|&at| matches!(taken[at].default, Default::Unknown)).collect();
        for case in (0..1u32 << unknown.len()).rev() {
            let is_there = |at: usize| unknown.iter().position(|&one| one == at).is_none_or(|bit| case >> bit & 1 == 1);
            let mut args = vec![];
            for (place, name) in names.iter().enumerate().filter(|(place, _)| is_there(*place)) {
                let is_late = !(0..place).all(is_there) && taken[place].given == Given::ByPlaceOrName;
                args.push(if is_late { format!("{}={name}", taken[place].name) } else { name.clone() });
            }
            let there = unknown.iter().filter(|&&at| is_there(at));
            let tests: Vec<_> = there
                .map(|at| format!("{} != {}", act(Act::Kind, [&format!("a{at}"), "0", "0"]), Kind::Missing as usize))
                .collect();
            if tests.is_empty() {
                end(self, &mut body, &args);
            } else {
                body.line(format!("if {}:", tests.join(" and ")));
                body.depth += 1;
                end(self, &mut body, &args);
                body.depth -= 1;
            }
        }
        let params: String = (0..taken.len()).map(|place| format!(", a{place}: int")).collect();
        let _ = write!(
            self.text,
            "def export_{number}(own: int{params}) -> int:\n    place = -1\n    try:\n{}    except BaseException as \
             error:\n        return PythonNote(error, place)\n\n",
            body.lines
        );
        let listed = |all: &mut dyn Iterator<Item = &str>| all.map(|one| quoted(one) + ", ").collect::<String>();
        let name = |ty| match self.way(ty) {
            Some(Way::View) => "memoryview of whole numbers in one piece".into(),
            _ => self.known.name(ty),
        };
        let types: Vec<_> = taken.iter().map(|one| name(one.ty)).collect();
        self.rows[number] = format!(
            "    ({}, {}, {}, ({}), ({}), {}, {}),\n",
            quoted(&shown.name),
            quoted(&shown.called),
            quoted(&signature(shown.own.as_deref(), taken)),
            listed(&mut taken.iter().map(|one| &one.name[..])),
            listed(&mut types.iter().map(|one| &one[..])),
            if shown.has_one { "True" } else { "False" },
            shown.foreign.unwrap_or("None")
        );
        if let Some(doc) = &shown.doc {
            let _ = write!(self.docs, "{number}: {}, ", quoted(doc));
        }
        number
    }

    /// The same for a call, or for a statement if that returns `None`.
    fn export_call(
        &mut self,
        shown: Shown,
        taken: &[Taken],
        returns: Ty,
        start: &str,
        call: impl Fn(&[String]) -> String,
    ) -> usize {
        self.export(shown, taken, start, &|writer, body, args| {
            if returns == Ty::None {
                body.line(call(args));
                body.line(format!("return {}", act(Act::Constant, ["0", "0", "0"])));
            } else {
                let result = body.keep(&call(args));
                let result = writer.out(body, returns, &result, "1");
                body.line(format!("return {result}"));
            }
        })
    }

    /// What an export takes for these parameters.
    fn taken(&self, params: &[Param], types: &[Ty]) -> Result<Vec<Taken>, Refusal> {
        let mut all = vec![];
        for (param, &ty) in params.iter().zip(types) {
            let (name, span) = (self.tree.name(param.name).to_string(), self.tree.name_span(param.name));
            match param.given {
                Given::Never => continue,
                Given::All | Given::Parts => unreachable!("such a function has type parameters"),
                _ => {}
            }
            if !self.can_cross(ty, &mut vec![]) && !matches!(self.way(ty), Some(Way::View)) {
                return Err((span, format!("this is {}", self.known.a(ty))));
            }
            let default = param.default.map_or(Default::Needed, |default| self.default(default));
            all.push(Taken { name, ty, default, given: param.given });
        }
        const MANY: usize = 4;
        match all.iter().filter(|one| matches!(one.default, Default::Unknown)).count() {
            0..=MANY => Ok(all),
            _ => {
                let span = params.first().map_or(Span::default(), |param| self.tree.name_span(param.name));
                Err((span, format!("more than {MANY} defaults are no constants")))
            }
        }
    }

    fn default(&self, value: ExprId) -> Default {
        let text = |value: ExprId| match self.tree[value] {
            Expr::Int(value) => Some(value.to_string()),
            Expr::Float(value) if value.is_finite() => Some(format!("{value:?}")),
            _ => None,
        };
        let text = match self.tree[value] {
            Expr::Bool(value) => Some(if value { "True".into() } else { "False".into() }),
            Expr::NoneValue => Some("None".into()),
            Expr::Str(text) => Some(quoted(&self.tree.texts[text as usize])),
            Expr::Unary(UnaryOp::Neg, inner) => text(inner).map(|text| format!("-{text}")),
            _ => text(value),
        };
        text.map_or(Default::Unknown, Default::Same)
    }

    /// The export for a function outside of classes.
    fn function(&mut self, number: u32) -> Result<usize, Refusal> {
        if let Some(&export) = self.functions.get(&number) {
            return Ok(export);
        }
        let code = &self.tree.functions[number as usize];
        let name = self.tree.name(code.name);
        self.is_plain(number)?;
        let signature = &self.checked.signatures[number as usize];
        let taken = self.taken(self.tree.params(code), &signature.params)?;
        let returns = self.returned(number)?;
        let shown = Shown {
            name: name.into(),
            called: name.into(),
            doc: self.tree.written_doc(code.name),
            has_one: true,
            ..Shown::default()
        };
        let call = format!("m{}.{name}", code.file);
        let export = self.export_call(shown, &taken, returns, "", |args| format!("{call}({})", args.join(", ")));
        self.functions.insert(number, export);
        Ok(export)
    }

    /// Fails for a function that nobody could call from Python.
    fn is_plain(&self, number: u32) -> Result<(), Refusal> {
        let code = &self.tree.functions[number as usize];
        let what = match code.remarks {
            _ if code.generic.is_some() => "it has type parameters",
            remarks if remarks.is_async || remarks.is_async_manager => "it is asynchronous",
            remarks if remarks.is_manager => "it is for `with`",
            remarks if remarks.is_overload => "it has overloads",
            _ => return Ok(()),
        };
        Err((self.tree.name_span(code.name), what.into()))
    }

    fn returned(&self, number: u32) -> Result<Ty, Refusal> {
        let code = &self.tree.functions[number as usize];
        let returns = self.checked.signatures[number as usize].returns.unwrap_or(Ty::None);
        if self.can_cross(returns, &mut vec![]) {
            return Ok(returns);
        }
        let span = code.returns.map_or(self.tree.name_span(code.name), |returns| self.tree.span(returns));
        Err((span, format!("this is {}", self.known.a(returns))))
    }

    // Classes

    /// What `python.py` knows about a class whose objects stay in compiled code.
    fn object_class(&mut self, class: u16) -> String {
        let (tree, known) = (self.tree, &self.known.classes[class as usize]);
        let written = &tree.classes[class as usize];
        let number = self.numbers[&Ty::Class(class)];
        let (text, called) = (self.class_text(class), tree.name_of_class(written.name).into_owned());
        let start = format!("s: {text} = WeakObject({})", act(Act::ObjectIn, ["own", &number.to_string(), "0"]));
        let base = self.base(class).ok().flatten();
        // Shows the compiler that Python gets such objects, whatever they have.
        let _ = writeln!(self.text, "def pass_{number}(value: {text}) -> None:\n    pass\n");
        let mut members = String::new();
        let maker = match self.constructor(class, &text, &called) {
            Ok(maker) => maker,
            Err(refusal) => {
                self.refuse(tree.name(written.name), refusal);
                0
            }
        };
        let is_frozen = known.data.is_some_and(|data| data.frozen);
        let mut values = String::new();
        let above: &[Field] = base.map_or(&[], |base| &self.known.classes[base as usize].fields);
        for (index, field) in known.fields.iter().enumerate() {
            let (name, ty) = (tree.name(field.name), field.ty.unwrap_or(Ty::Unknown));
            // A `cached_property` has one for its value, and one that says whether it is there.
            let kept = tree.kept.iter().find(|kept| [kept.1, kept.2].contains(&field.name.sym));
            let is_apart = kept.map_or(tree.apart.contains(&field.name.sym), |kept| kept.2 == field.name.sym);
            if !is_name(name) || is_apart {
                continue;
            }
            if !self.can_cross(ty, &mut vec![]) {
                self.refuse(name, (tree.name_span(field.name), format!("this is {}", self.known.a(ty))));
                continue;
            }
            let value = self.value_of_class(class, field);
            let above = above.get(index).map(|field| self.value_of_class(base.expect("it has this one"), field));
            if above.as_ref() != Some(&value) && kept.is_none() && !known.data.is_some_and(|data| data.slots) {
                let _ = write!(values, "{}: {value}, ", quoted(name));
            }
            if above.is_some() {
                continue;
            }
            let shown = || Shown { name: format!("{called}.{name}"), own: Some("self".into()), ..Shown::default() };
            let get = self.export_call(shown(), &[], ty, &start, |_| format!("s.{name}"));
            let mut set = -1;
            if !is_frozen {
                let taken = Taken { name: "value".into(), ty, default: Default::Needed, given: Given::ByPlace };
                let put = |args: &[String]| format!("s.{name} = {}", args[0]);
                set = self.export_call(shown(), &[taken], Ty::None, &start, put) as i64;
            }
            let _ = write!(members, "{}: (\"attribute\", {get}, {set}), ", quoted(name));
        }
        for number in written.methods.0..written.methods.1 {
            let code = &tree.functions[number as usize];
            let name = tree.name(code.name);
            let is_own = code.class == Some(class as u32) && code.inner.is_none() && !code.remarks.is_hidden;
            // Such as the function that sets a property, which has the name of it.
            let is_own = is_own && !tree.apart.contains(&code.name.sym);
            if !is_own || !is_name(name) || INSIDE.contains(&name) {
                continue;
            }
            match self.method(class, number, &text, &called, &start) {
                Ok(member) => _ = write!(members, "{}: {member}, ", quoted(name)),
                Err(refusal) => self.refuse(name, refusal),
            }
        }
        let mut extra = String::new();
        if let Some(data) = known.data {
            let shown = known.shown.unwrap_or(0) as usize;
            let names: Vec<_> = known.fields.iter().take(shown).map(|field| quoted(tree.name(field.name))).collect();
            extra =
                format!("\"__match_args__\": ({}), ", names.iter().map(|name| format!("{name}, ")).collect::<String>());
            let made = [
                ("__repr__", "repr(s)", true),
                ("__hash__", "hash(s)", data.eq && data.frozen),
                ("__eq__", "s == ", data.eq),
                ("__lt__", "s < ", data.order),
                ("__le__", "s <= ", data.order),
                ("__gt__", "s > ", data.order),
                ("__ge__", "s >= ", data.order),
            ];
            for (name, call, _) in made.into_iter().filter(|one| one.2) {
                let is_written = members.contains(&format!("\"{name}\": "))
                    || known.methods.iter().any(|method| tree.symbols.name(method.0) == name);
                if is_written {
                    continue;
                }
                let is_operator = call.ends_with(' ');
                let shown = Shown {
                    name: format!("{called}.{name}"),
                    called: format!("{called}.{name}"),
                    own: Some("self".into()),
                    foreign: is_operator.then_some("NotImplemented"),
                    ..Shown::default()
                };
                let other = Taken {
                    name: "other".into(),
                    ty: Ty::Class(class),
                    default: Default::Needed,
                    given: Given::ByPlace,
                };
                let returns = match name {
                    "__repr__" => Ty::Str,
                    "__hash__" => Ty::Int,
                    _ => Ty::Bool,
                };
                let taken: &[Taken] = if is_operator { &[other] } else { &[] };
                let export = self.export_call(shown, taken, returns, &start, |args| format!("{call}{}", args.concat()));
                let _ = write!(members, "{}: (\"method\", {export}), ", quoted(name));
            }
        }
        if members.contains("\"__eq__\": ") && !members.contains("\"__hash__\": ") {
            members += "\"__hash__\": (\"none\", 0), ";
        }
        for shared in &tree.shared[written.shared.range()] {
            let name = tree.name(shared.name);
            let Some(Member::Shared(variable)) = known.member(shared.name.sym) else { continue };
            let variable = &self.checked.module[variable as usize];
            let ty = variable.ty.unwrap_or(Ty::Unknown);
            if shared.is_default || !is_name(name) {
                continue;
            }
            if !self.can_cross(ty, &mut vec![]) {
                self.refuse(name, (tree.name_span(shared.name), format!("this is {}", self.known.a(ty))));
            } else if variable.outer {
                self.refuse(name, (tree.name_span(shared.name), "this attribute of a class changes".into()));
            } else {
                let shown = Shown { name: format!("{called}.{name}"), ..Shown::default() };
                let get = self.export_call(shown, &[], ty, "", |_| format!("{text}.{name}"));
                let _ = write!(members, "{}: (\"value\", {get}), ", quoted(name));
            }
        }
        for nested in tree.nested.iter().filter(|nested| nested.around == written.name.sym) {
            let name = tree.symbols.name(nested.name);
            if let Use::Class(inner) = self.checked.scope.get(nested.class.sym)
                && let Some(Way::Object(_)) = self.way_of_class(inner)
            {
                let number = self.number(Ty::Class(inner));
                let _ = write!(members, "{}: (\"type\", {number}), ", quoted(name));
            } else {
                let why = "only an ordinary class can be inside of another one";
                self.refuse(name, (tree.name_span(nested.class), why.into()));
            }
        }
        let base = base.map_or("None".into(), |base| self.numbers[&Ty::Class(base)].to_string());
        format!(
            "(\"class\", {}, {}, {base}, {maker}, {}, {}, {{{extra}}}, {{{members}}}, {{{values}}})",
            quoted(self.source.files()[written.file as usize].module.as_str()),
            quoted(&called),
            or_none(self.tree.written_doc(written.name).as_ref()),
            if is_frozen { "True" } else { "False" }
        )
    }

    /// What a class has where its objects have an attribute: a tuple with the value, an empty one if
    /// there is none, or `None` if only running code knows it.
    fn value_of_class(&self, class: u16, field: &Field) -> String {
        let (tree, known) = (self.tree, &self.known.classes[class as usize]);
        let mut default = field.default;
        if default.is_none()
            && let Some(init) = known.init.map(|init| &tree.functions[init as usize])
            && init.name.at == tree.classes[class as usize].name.at
        {
            // The one that a data class gets has the values.
            match tree.params(init).iter().find(|param| param.name.sym == field.name.sym) {
                Some(param) => default = param.default,
                None => return "None".into(),
            }
        }
        match default.map(|value| (tree[value], self.default(value))) {
            Some((_, Default::Same(text))) => format!("({text},)"),
            Some((Expr::Name(_), _)) => "None".into(),
            _ => "()".into(),
        }
    }

    /// The export that makes an object of a class, or says that it is abstract.
    fn constructor(&mut self, class: u16, text: &str, called: &str) -> Result<usize, Refusal> {
        let (tree, known) = (self.tree, &self.known.classes[class as usize]);
        let mut open = vec![];
        for &(name, first) in &known.methods {
            if known.method(name) == Some(first) && tree.functions[first as usize].remarks.is_abstract {
                open.push(tree.symbols.name(name));
            }
        }
        open.sort();
        let shown = Shown {
            name: called.into(),
            called: format!("{called}.__init__"),
            own: Some("self".into()),
            has_one: true,
            ..Shown::default()
        };
        if !open.is_empty() {
            let (many, names) = (if open.len() > 1 { "s" } else { "" }, open.join("', '"));
            let problem = format!(
                "Can't instantiate abstract class {called} without an implementation for abstract method{many} '{names}'"
            );
            // It says so before it looks at the arguments.
            let shown = Shown { own: Some("*_, **__".into()), ..shown };
            let raise = format!("raise TypeError({})", quoted(&problem));
            return Ok(self.export(shown, &[], "", &|_, body, _| body.line(&raise)));
        }
        let new = known.methods.iter().find(|method| tree.symbols.name(method.0) == "__new__");
        if let Some(new) = new {
            return Err((tree.name_span(tree.functions[new.1 as usize].name), "it makes the objects by itself".into()));
        }
        let taken = match (known.init, known.taken) {
            (Some(init), _) => {
                self.is_plain(init)?;
                let params = tree.params(&tree.functions[init as usize]);
                self.taken(&params[1..], &self.checked.signatures[init as usize].params[1..])?
            }
            (None, taken) => {
                let fields = &known.fields[..taken.unwrap_or(0) as usize];
                let params: Vec<Param> = fields.iter().map(|field| field.as_param()).collect();
                let types: Vec<Ty> = fields.iter().map(|field| field.ty.unwrap_or(Ty::Unknown)).collect();
                self.taken(&params, &types)?
            }
        };
        // Nobody has the object of a base here, so there is no need to look for classes below.
        let number = self.numbers[&Ty::Class(class)].to_string();
        let make =
            |args: &[String]| act(Act::ObjectOut, [&format!("PythonHand({text}({}))", args.join(", ")), &number, "0"]);
        Ok(self.export(shown, &taken, "", &|_, body, args| body.line(format!("return {}", make(args)))))
    }

    /// What `python.py` knows about a method.
    fn method(&mut self, class: u16, number: u32, text: &str, called: &str, start: &str) -> Result<String, Refusal> {
        let (tree, code) = (self.tree, &self.tree.functions[number as usize]);
        let name = tree.name(code.name);
        self.is_plain(number)?;
        let signature = &self.checked.signatures[number as usize];
        let (params, own) = (tree.params(code), (code.kind != MethodKind::Static) as usize);
        let operator = OPERATORS.iter().find(|operator| operator.0 == name).map(|operator| operator.1);
        let taken = self.taken(&params[own..], &signature.params[own..])?;
        let returns = self.returned(number)?;
        // An `__eq__` for any `object` has a test for all that it knows.
        let is_for_all = |param: &Param| matches!(param.ty.map(|ty| tree[ty]), Some(Expr::Name(Sym::OBJECT)));
        let is_for_all = matches!(name, "__eq__" | "__ne__") && params.get(1).is_some_and(is_for_all);
        if is_for_all && self.checked.unsure.contains(&number) {
            let why = "it doesn't ask with `isinstance` what the other one is";
            return Err((tree.name_span(code.name), why.into()));
        }
        let foreign = match name {
            _ if self.checked.declines.contains_key(&number) => Some("NotImplemented"),
            "__eq__" => is_for_all.then_some("False"),
            "__ne__" => is_for_all.then_some("True"),
            _ => operator.map(|_| "NotImplemented"),
        };
        let shown = Shown {
            name: format!("{called}.{name}"),
            called: format!("{called}.{name}"),
            own: params.first().filter(|_| own > 0).map(|param| tree.name(param.name).into()),
            doc: self.tree.written_doc(code.name),
            foreign,
            has_one: true,
        };
        let (how, start, of) = match code.kind {
            MethodKind::Object => ("method", start, "s"),
            MethodKind::Property => {
                let get =
                    self.export_call(Shown { has_one: false, ..shown }, &[], returns, start, |_| format!("s.{name}"));
                let set = match tree
                    .setter(code.name.sym)
                    .and_then(|set| self.known.classes[class as usize].method(set))
                {
                    Some(set) => {
                        let (code, types) =
                            (&tree.functions[set as usize], &self.checked.signatures[set as usize].params);
                        let taken = self.taken(&tree.params(code)[1..], &types[1..])?;
                        let shown =
                            Shown { name: format!("{called}.{name}"), own: Some("self".into()), ..Shown::default() };
                        self.export_call(shown, &taken, Ty::None, start, |args| format!("s.{name} = {}", args[0]))
                            as i64
                    }
                    None => -1,
                };
                return Ok(format!("(\"attribute\", {get}, {set})"));
            }
            MethodKind::Class => ("class", "", text),
            MethodKind::Static => ("static", "", text),
        };
        let call = |args: &[String]| match operator {
            Some(operator) => format!("{of} {operator} {}", args[0]),
            None => spelled(name, of, args),
        };
        let export = self.export_call(shown, &taken, returns, start, call);
        Ok(format!("(\"{how}\", {export})"))
    }

    /// What `python.py` knows about a class that Python makes from the same text.
    fn value_class(&mut self, kind: &str, class: u16) -> String {
        let written = &self.tree.classes[class as usize];
        let (file, name) = (written.file as usize, self.tree.name_of_class(written.name));
        let Some(span) = text::of_class(self.source, file, written.name.at) else {
            // Something needs it, whatever its name is.
            let why = "only an ordinary class can be inside of something else";
            self.report(&name, (self.tree.name_span(written.name), why.into()));
            return "(\"other\",)".into();
        };
        let index = self.modules.iter().position(|&module| module == file).unwrap_or(0);
        let line = self.source.line_at(span.lo).0;
        let text = quoted(self.source.snippet(span));
        format!("(\"{kind}\", {}, {index}, {line}, {text})", quoted(&name))
    }

    /// The exceptions of the program, and the function that gives their attributes.
    fn errors(&mut self) -> String {
        let mut body = Body::new(2);
        body.line("raised: BaseException = WeakObject(PythonToInt(a0))");
        body.line(format!("result = {}", act(Act::NewDict, ["0", "0", "0"])));
        let mut names = String::new();
        for class in 0..self.tree.classes.len() as u16 {
            let written = &self.tree.classes[class as usize];
            let (file, name) = (written.file as usize, self.tree.name_of_class(written.name));
            let module = &self.source.files()[file].module;
            // Python makes those of its own from their arguments.
            let is_other = written.kind != ClassKind::Written || module.starts_with("builtins");
            if is_other || file == Source::MAIN || !self.known.is_exception(class) {
                continue;
            }
            let is_library = Source::is_library(file);
            if is_library {
                self.libraries.insert(file);
            } else {
                let number = self.number(Ty::Class(class));
                let _ = write!(names, "{}: {number}, ", quoted(&format!("{module}.{name}")));
            }
            let known = &self.known.classes[class as usize];
            let inherited = known.base.map_or(0, |base| self.known.classes[base as usize].fields.len());
            body.line(format!("if isinstance(raised, {}):", self.class_text(class)));
            body.depth += 1;
            for field in known.fields.iter().skip(inherited) {
                let (name, ty) = (self.tree.name(field.name), field.ty.unwrap_or(Ty::Unknown));
                if !is_name(name) {
                    continue;
                }
                if !self.can_cross(ty, &mut vec![]) {
                    if !is_library {
                        self.refuse(name, (self.tree.name_span(field.name), format!("this is {}", self.known.a(ty))));
                    }
                    continue;
                }
                let value = body.keep(&format!("raised.{name}"));
                let value = self.out(&mut body, ty, &value, "0");
                body.line(act(Act::SetEntry, ["result", &format!("PythonOfText({}, 0)", quoted(name)), &value]));
            }
            body.line("pass");
            body.depth -= 1;
        }
        body.line("return result");
        let number = self.exports.len();
        self.exports.push(Export { name: format!("export_{number}"), count: Some(1) });
        self.sizes.push(1);
        self.rows.push("    None,\n".into());
        let _ = write!(
            self.text,
            "def export_{number}(own: int, a0: int) -> int:\n    try:\n{}    except BaseException as error:\n        \
             return PythonNote(error, -1)\n\n",
            body.lines
        );
        format!("errors = {{{names}}}\ndescribe = make({number}, \"describe\", None, 0, -1)\n")
    }

    /// What `python.py` knows about a list or the like that Python only looks at.
    fn view(&mut self, ty: Ty, way: &Way) -> String {
        let (text, number) = (self.text_of(ty), self.numbers[&ty].to_string());
        let start = format!("s: {text} = WeakObject({})", act(Act::ObjectIn, ["own", &number, "0"]));
        // What an error is about.
        let what = match way {
            Way::Dict(..) => "the key or value",
            Way::Set(_) => "the item",
            _ => "the index or item",
        };
        let what = format!("{what} for {}", self.known.name(ty));
        let list = |item: Ty| {
            vec![
                ("_get", vec![Ty::Int], item, "s[@1]"),
                ("_set", vec![Ty::Int, item], Ty::None, "s[@1] = @2"),
                ("_delete", vec![Ty::Int], Ty::None, "del s[@1]"),
                ("insert", vec![Ty::Int, item], Ty::None, "s.insert(@1, @2)"),
                ("append", vec![item], Ty::None, "s.append(@1)"),
                ("_fill", vec![ty], Ty::None, "s[:] = @1"),
            ]
        };
        let (kind, mut calls) = match *way {
            Way::Room => ("ByteArray", list(Ty::Int)),
            Way::List(item) => ("List", list(item)),
            Way::Dict(key, value) => (
                "Dict",
                vec![
                    ("_get", vec![key], value, "s[@1]"),
                    ("_has", vec![key], Ty::Bool, "@1 in s"),
                    ("_set", vec![key, value], Ty::None, "s[@1] = @2"),
                    ("_delete", vec![key], Ty::None, "del s[@1]"),
                ],
            ),
            Way::Set(item) => (
                "Set",
                vec![
                    ("_has", vec![item], Ty::Bool, "@1 in s"),
                    ("add", vec![item], Ty::None, "s.add(@1)"),
                    ("discard", vec![item], Ty::None, "s.discard(@1)"),
                ],
            ),
            _ => unreachable!("nobody can change the others"),
        };
        calls.push(("__len__", vec![], Ty::Int, "len(s)"));
        let mut all = String::new();
        for (name, types, returns, call) in calls {
            let taken = |(index, &ty): (usize, &Ty)| Taken {
                name: ["first", "second"][index].into(),
                ty,
                default: Default::Needed,
                given: Given::ByPlace,
            };
            let taken: Vec<Taken> = types.iter().enumerate().map(taken).collect();
            let called = name.trim_matches('_').to_string();
            let shown = Shown { name: what.clone(), called, own: Some("self".into()), ..Shown::default() };
            let filled = |args: &[String]| {
                let mut call = call.to_string();
                args.iter().zip(["@1", "@2"]).for_each(|(arg, place)| call = call.replace(place, arg));
                call
            };
            let export = self.export_call(shown, &taken, returns, &start, filled);
            let _ = write!(all, "\"{name}\": {export}, ");
        }
        // A view can look at the items of a list one by one, and the others give all of them at once.
        let shown = Shown { name: "copy".into(), called: "copy".into(), own: Some("self".into()), ..Shown::default() };
        let copied: &dyn Fn(&mut Self, &mut Body, &[String]) = match *way {
            Way::Room => &|_, body, _| body.line("return PythonOfBytes(s, 1)"),
            Way::Dict(key, _) => &move |writer, body, _| {
                body.line(format!("result = {}", act(Act::NewList, ["0", "0", "0"])));
                body.line("for key in s:");
                body.depth += 1;
                let item = writer.out(body, key, "key", "0");
                body.line(act(Act::Append, ["result", &item, "0"]));
                body.depth -= 1;
                body.line("return result");
            },
            Way::Set(item) => &move |writer, body, _| {
                body.line(format!("result = {}\n        value = s", act(Act::NewSet, ["0", "0", "0"])));
                writer.fill(body, &Way::Set(item), "result");
                body.line("return result");
            },
            _ => return format!("(\"{kind}\", {{{all}}})"),
        };
        let copy = self.export(shown, &[], &start, copied);
        format!("(\"{kind}\", {{{all}\"_copy\": {copy}}})")
    }

    // Modules

    /// What `python.py` knows about a module.
    fn module(&mut self, file: usize) -> String {
        let found = &self.source.files()[file];
        let mut names = String::new();
        let offers: Vec<Offer> = self.tree.offers.iter().filter(|offer| offer.file as usize == file).copied().collect();
        for offer in offers {
            let name = self.tree.symbols.name(offer.name);
            match self.thing(offer.what) {
                Ok(Some(what)) => _ = write!(names, "{}: {what}, ", quoted(name)),
                Ok(None) => {}
                Err(refusal) => self.refuse(name, refusal),
            }
        }
        let (doc, imports) = text::start(self.source, file);
        for (span, _) in &imports {
            let name = self.source.snippet(*span);
            if TAKES_OVER.contains(&name) {
                self.refuse(name, (*span, "it would take over what belongs to all of Python".into()));
            }
        }
        let imports: String = imports.into_iter().map(|(_, line)| line).collect();
        let needs: BTreeSet<usize> = crate::modules::imported_by(self.source, file).collect();
        let needs = needs.into_iter().filter(|other| self.modules.contains(other));
        let needs: String = needs.map(|file| quoted(&self.source.files()[file].module) + ", ").collect();
        format!(
            "    ({}, {}, {}, {}, ({needs}), {{{names}}}),\n",
            quoted(&found.module),
            quoted(&found.path),
            doc.map_or("None", |doc| self.source.snippet(doc)),
            quoted(&imports)
        )
    }

    /// What `python.py` knows about a name in a module, or nothing if it has no meaning there.
    fn thing(&mut self, what: Offered) -> Result<Option<String>, Refusal> {
        let name = match what {
            Offered::File(file) => {
                let module = &self.source.files()[file as usize].module;
                return Ok(Some(format!("(\"module\", {})", quoted(module))));
            }
            Offered::Name(name) => name,
        };
        match self.checked.scope.get(name) {
            Use::Function(number) if !Source::is_library(self.tree.functions[number as usize].file as usize) => {
                Ok(Some(format!("(\"function\", {})", self.function(number)?)))
            }
            Use::Class(class) if !Source::is_library(self.tree.classes[class as usize].file as usize) => {
                let span = self.tree.name_span(self.tree.classes[class as usize].name);
                let ty = Ty::Class(class);
                if self.known.is_exception(class) || self.can_cross(ty, &mut vec![]) {
                    return Ok(Some(format!("(\"type\", {})", self.number(ty))));
                }
                Err((span, "Python can't have objects of this class".into()))
            }
            Use::Global(number) => {
                let variable = &self.checked.module[number as usize];
                let (ty, at) = (variable.ty.unwrap_or(Ty::Unknown), variable.first);
                if variable.hidden || Source::is_library(self.source.file_of(at)) {
                    return Ok(None);
                }
                let text = self.tree.symbols.name(name);
                if !self.can_cross(ty, &mut vec![]) {
                    return Err((Span::new(at, at + text.len() as u32), format!("this is {}", self.known.a(ty))));
                }
                let path = format!("m{}.{text}", self.source.file_of(at));
                let shown = Shown { name: text.into(), ..Shown::default() };
                let get = self.export_call(shown, &[], ty, "", |_| path.clone());
                let how = if variable.outer { "variable" } else { "value" };
                Ok(Some(format!("(\"{how}\", {get})")))
            }
            Use::Nothing => {
                // What has type parameters only has versions with types.
                let function = self.tree.functions.iter().map(|function| function.name);
                let class = self.tree.classes.iter().map(|class| class.name);
                match function.chain(class).find(|other| other.sym == name) {
                    Some(name) => Err((self.tree.name_span(name), "it has type parameters".into())),
                    None => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    /// Notes that something can't cross, unless its name says that it is only for the program itself.
    fn refuse(&mut self, name: &str, refusal: Refusal) {
        if !name.starts_with('_') || name.ends_with("__") {
            self.report(name, refusal);
        }
    }

    fn report(&mut self, name: &str, (span, why): Refusal) {
        if self.problems.iter().any(|problem| problem.main.span == span) {
            return;
        }
        let title = format!("Python can't use `{name}` of a compiled module");
        let help =
            "a name that starts with `_` is only for the program, and a module that `--except` names stays as it is";
        self.problems.push(Diagnostic::new("E0902", title, span, why).help(help));
    }
}

/// Whether Python code can have written this.
fn is_name(name: &str) -> bool {
    let is_mangled = name.starts_with("__") && !name.ends_with("__");
    !is_mangled && name.chars().all(|c| c == '_' || c.is_alphanumeric())
}

/// A call of a method as it is usually written.
fn spelled(name: &str, of: &str, args: &[String]) -> String {
    let all = args.join(", ");
    match name {
        "__repr__" => format!("repr({of})"),
        "__str__" => format!("str({of})"),
        "__hash__" => format!("hash({of})"),
        "__len__" => format!("len({of})"),
        "__bool__" => format!("bool({of})"),
        "__int__" => format!("int({of})"),
        "__float__" => format!("float({of})"),
        "__abs__" => format!("abs({of})"),
        "__neg__" => format!("-{of}"),
        "__pos__" => format!("+{of}"),
        "__invert__" => format!("~{of}"),
        "__contains__" => format!("{all} in {of}"),
        "__getitem__" => format!("{of}[{all}]"),
        "__setitem__" => format!("{of}[{}] = {}", args[0], args[1]),
        "__delitem__" => format!("del {of}[{all}]"),
        "__call__" => format!("{of}({all})"),
        _ => format!("{of}.{name}({all})"),
    }
}

/// The parameters of the function that sorts arguments. It gets a certain object for those that
/// are missing.
fn signature(own: Option<&str>, taken: &[Taken]) -> String {
    let mut parts: Vec<String> = own.iter().map(|own| own.to_string()).collect();
    let mut last = Given::ByPlaceOrName;
    for one in taken {
        if last == Given::ByPlace && one.given != Given::ByPlace {
            parts.push("/".into());
        }
        if one.given == Given::ByName && !matches!(last, Given::ByName | Given::Rest) {
            parts.push("*".into());
        }
        let stars = match one.given {
            Given::Rest => "*",
            Given::Others => "**",
            _ => "",
        };
        parts.push(match &one.default {
            Default::Needed => format!("{stars}{}", one.name),
            Default::Same(text) => format!("{}={text}", one.name),
            Default::Unknown => format!("{}=NotImplemented", one.name),
        });
        last = one.given;
    }
    if last == Given::ByPlace {
        parts.push("/".into());
    }
    parts.join(", ")
}
