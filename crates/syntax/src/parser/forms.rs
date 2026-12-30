//! What stands for a type where the program needs a value: `Optional` and the other names of
//! `typing`, names for types, and type variables. In a type, none of that is ever computed.

use super::aliases::AsValue;
use super::generics::NewParam;
use super::*;
use crate::{StandsFor, TypeParam};

/// A name of `typing` or `collections.abc`.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Special {
    name: &'static str,
    /// Whether it stands for a class.
    has_class: bool,
    /// How many types it takes, if it stands for one.
    count: u64,
    is_of_typing: bool,
}

/// What was written where a value stands.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Form {
    Special(Special),
    /// A name for a type: where it starts, what its variable goes by, and whether it was replaced
    /// with that type.
    Named {
        at: u32,
        key: Sym,
        is_inline: bool,
    },
}

const ALONE: &[&str] = &[
    "AnyStr",
    "Generic",
    "Protocol",
    "Text",
    "TypeForm",
    "Any",
    "Optional",
    "Union",
    "Literal",
    "Annotated",
    "ClassVar",
    "Final",
    "Self",
    "Never",
    "NoReturn",
    "LiteralString",
    "Concatenate",
    "TypeGuard",
    "TypeIs",
    "TypeAlias",
    "Unpack",
    "Required",
    "NotRequired",
    "ReadOnly",
];

/// Those that are classes, and how many types each of them takes.
const WITH_CLASS: &[(&str, u64)] = &[
    ("ContextManager", 2),
    ("AsyncGenerator", 2),
    ("AsyncIterator", 1),
    ("List", 1),
    ("Dict", 2),
    ("Set", 1),
    ("FrozenSet", 1),
    ("Tuple", 1),
    ("Type", 1),
    ("Deque", 1),
    ("DefaultDict", 2),
    ("OrderedDict", 2),
    ("Counter", 1),
    ("Pattern", 1),
    ("Match", 1),
    ("Callable", 1),
    ("Hashable", 0),
    ("Sized", 0),
    ("Container", 1),
    ("Reversible", 1),
    ("Collection", 1),
    ("Sequence", 1),
    ("MutableSequence", 1),
    ("Mapping", 2),
    ("MutableMapping", 2),
    ("AbstractSet", 1),
    ("MutableSet", 1),
    ("MappingView", 1),
    ("KeysView", 1),
    ("ItemsView", 2),
    ("ValuesView", 1),
    ("Iterable", 1),
    ("Iterator", 1),
    ("Generator", 3),
    ("Coroutine", 3),
    ("Awaitable", 1),
    ("AsyncIterable", 1),
];

/// What a name means as a value, if it isn't simply the class that it is in a type.
pub(super) fn special(module: &str, name: &str) -> Option<Special> {
    let is_of_typing = module == "typing";
    if !is_of_typing && module != "collections.abc" {
        return None;
    }
    let class = WITH_CLASS.iter().find(|known| known.0 == name).map(|&(name, count)| (name, true, count));
    let alone = || ALONE.iter().find(|&&known| known == name && is_of_typing).map(|&name| (name, false, 1));
    let (name, has_class, count) = class.or_else(alone)?;
    Some(Special { name, has_class, count, is_of_typing })
}

impl<'a> Parser<'a> {
    pub(super) fn forms(&self) -> usize {
        self.source.module("builtins.forms").expect("it is a part of the library")
    }

    /// `Optional` and the like where a value stands. The object for it is only there if something
    /// needs it. `written` is the name in the program, and `sym` what it means in a type.
    pub(super) fn special_value(&mut self, written: Sym, sym: Sym, lo: u32) -> Result<Option<ExprId>> {
        if self.in_type || self.in_library {
            return Ok(None);
        }
        let specials = &self.files[self.file].specials;
        let Some(special) = specials.iter().find(|known| known.0 == written).map(|known| known.1) else {
            return Ok(None);
        };
        let has_objects = self.source.needs_forms();
        let is_item = self.is(Kind::OpenBracket);
        let is_for_class = match self.tok.kind {
            Kind::Dot => special.has_class && !self.lexer.text(self.ahead).starts_with("__"),
            Kind::OpenBracket => special.has_class && (!has_objects || self.lexer.makes_object(self.tok.lo)),
            _ => false,
        };
        if is_for_class {
            return Ok(None);
        }
        let from = ExprId::new(self.tree.exprs.len());
        let value = match has_objects {
            true => self.special_object(special, sym, is_item, lo)?,
            false => self.add(Expr::Name(sym), lo),
        };
        self.aliases_as_values.push(AsValue::new(Name { sym, at: lo }, from, value, Form::Special(special)));
        Ok(Some(value))
    }

    /// `Literal`, if that is the name of `typing` that this value came from.
    pub(super) fn name_of_special(&self, value: ExprId) -> Option<&'static str> {
        let used = self.aliases_as_values.iter().rfind(|used| used.value == value)?;
        if let Form::Special(special) = used.form { Some(special.name) } else { None }
    }

    fn special_object(&mut self, special: Special, sym: Sym, is_item: bool, lo: u32) -> Result<ExprId> {
        if let "Union" | "Generic" | "Protocol" = special.name
            && !is_item
        {
            let class = self.of_library(self.forms(), special.name);
            return Ok(self.add(Expr::Name(class), lo));
        }
        let class = match special.name {
            "AnyStr" => {
                let callee = self.of_library(self.forms(), "_any_str");
                return Ok(self.call_with(callee, &[], lo));
            }
            "Text" => return Ok(self.add(Expr::Name(Sym::of(Builtin::Str)), lo)),
            "Type" => self.add(Expr::Name(Sym::TYPE), lo),
            "Callable" => {
                let class = self.library_class(("builtins.protocols", "_Callable"))?;
                self.add(Expr::Name(class), lo)
            }
            _ if special.has_class => {
                let class = self.add(Expr::Name(sym), lo);
                self.name_tested(class)?;
                class
            }
            _ => self.add(Expr::NoneValue, lo),
        };
        if !special.is_of_typing {
            if is_item {
                return Ok(class);
            }
            let callee = self.of_library(Source::VALUES, "_as_any");
            return Ok(self.call_with(callee, &[class], lo));
        }
        let (name, count) = (self.text(special.name.into(), lo), self.add(Expr::Int(special.count), lo));
        let callee = self.of_library(self.forms(), "_special");
        let value = self.call_with(callee, &[name, class, count], lo);
        if is_item {
            return Ok(value);
        }
        let callee = self.of_library(Source::VALUES, "_as_any");
        Ok(self.call_with(callee, &[value], lo))
    }

    /// Puts the name back that such an object came from, for a place that asks for its class.
    pub(super) fn is_tested(&mut self, id: ExprId) {
        let Some(used) = self.aliases_as_values.iter_mut().rfind(|used| used.value == id) else { return };
        used.is_tested = true;
        let (from, sym) = (used.from, used.name.sym);
        if let Form::Special(_) = used.form {
            if from < id {
                self.tree.exprs[from.index()] = Expr::Skip(id);
            }
            self.tree.exprs[id.index()] = Expr::Name(sym);
        }
    }

    /// The variable that has the value of a name for a type.
    pub(super) fn form_variable(&mut self, name: Sym) -> Sym {
        if let Some(known) = self.form_variables.iter().find(|known| known.0 == name) {
            return known.1;
        }
        let own = self.tree.symbols.fresh(self.tree.symbols.name(name));
        self.form_variables.push((name, own));
        own
    }

    /// A name for a type or a type variable where a value stands. `key` is what tells it from others.
    pub(super) fn named_value(&mut self, sym: Sym, key: Name, lo: u32) -> ExprId {
        let variable = self.form_variable(key.sym);
        let value = self.add(Expr::Name(variable), lo);
        let form = Form::Named { at: key.at, key: key.sym, is_inline: false };
        self.aliases_as_values.push(AsValue::new(Name { sym, at: lo }, value, value, form));
        value
    }

    /// The same after `type Name = ...`. The library knows the object for it, because the type can
    /// mention names that only come later.
    pub(super) fn alias_value(&mut self, sym: Sym, defined: u32, lo: u32) -> ExprId {
        let from = self.add(Expr::Int(defined.into()), lo);
        let text = self.name_as_text(Name { sym, at: lo }, lo);
        let callee = self.of_library(self.forms(), "_alias_at");
        let value = self.call_with(callee, &[from, text], lo);
        let form = Form::Named { at: defined, key: sym, is_inline: false };
        self.aliases_as_values.push(AsValue::new(Name { sym, at: lo }, from, value, form));
        value
    }

    /// `T` where a value stands, after `T = TypeVar("T")`.
    pub(super) fn type_variable_value(&mut self, written: Sym, lo: u32) -> Option<ExprId> {
        let Some(Helper::TypeVar(number)) = self.helper(written).filter(|_| !self.in_type && !self.in_library) else {
            return None;
        };
        let key = self.tree.type_vars[number as usize].name;
        Some(self.named_value(written, key, lo))
    }

    /// Settles what a name that isn't a variable of a function stands for.
    pub(super) fn settle_form(&mut self, used: &AsValue) -> Result<()> {
        if used.is_tested || used.is_called {
            return Ok(());
        }
        let has_objects = self.source.needs_forms();
        match used.form {
            Form::Special(special) => {
                // The checker finds those that aren't classes.
                if has_objects || !special.has_class || !special.is_of_typing {
                    return Ok(());
                }
                self.source.need_forms();
            }
            Form::Named { is_inline: true, .. } if !has_objects => return Ok(()),
            Form::Named { at, key, is_inline } => {
                if self.source.named_forms().contains(&at) {
                    let variable = self.form_variable(key);
                    if is_inline {
                        if used.from < used.value {
                            self.tree.exprs[used.from.index()] = Expr::Skip(used.value);
                        }
                        self.tree.exprs[used.value.index()] = Expr::Name(variable);
                    }
                    return Ok(());
                }
                self.source.name_form(at);
            }
        }
        unsupported(&format!("`{}` as a value is", self.tree.name(used.name)), self.tree.name_span(used.name))
    }

    fn is_form_named(&self, at: u32) -> bool {
        !self.in_library && self.source.named_forms().contains(&at)
    }

    /// Gives the name for a type its value, if something needs that. `is_type` says that the value
    /// is the type itself, and not only its name.
    pub(super) fn give_form(&mut self, name: Name, written: Name, value: Span, is_type: bool) -> Result<()> {
        if !self.is_form_named(name.at) {
            return Ok(());
        }
        if is_type {
            let id = self.open();
            let value = self.read_again(value)?;
            return self.set_form(id, name, value);
        }
        let renamed = self.renamed.len();
        let mut params = vec![];
        for param in self.params_of(name.sym) {
            let written = self.tree.symbols.known(self.tree.name(param.name));
            if let Some(Helper::TypeVar(_)) = self.helper(written) {
                params.push((written, param.name));
                continue;
            }
            let id = self.open();
            let about = NewParam { name: self.tree.name(param.name).into(), sign: "" };
            let object = self.param_object(&param, &about, name.at)?;
            self.set_form(id, param.name, object)?;
            let variable = self.form_variable(param.name.sym);
            self.renamed.push((written, variable));
            params.push((variable, param.name));
        }
        let id = self.open();
        let text = self.name_as_text(written, name.at);
        let computed = self.small_function(|_, _| Ok(()), |this, _| this.read_again(value))?;
        self.renamed.truncate(renamed);
        let first = self.items.len();
        for (sym, param) in params {
            let param = self.named_value(sym, param, name.at);
            self.items.push(param);
        }
        let params = finish(first, &mut self.items, &mut self.tree.items);
        let params = self.add(Expr::Tuple(params), name.at);
        let callee = self.of_library(self.forms(), "_new_alias");
        let module = self.tree.module_of(self.file as u32).to_string();
        let module = self.text(module.into(), name.at);
        let at = self.add(Expr::Int(name.at.into()), name.at);
        let call = self.call_with(callee, &[at, text, computed, params, module], name.at);
        self.close(id, StmtKind::Expr(call));
        Ok(())
    }

    /// The same for `T = TypeVar("T")`.
    pub(super) fn give_type_variable(&mut self, param: &TypeParam, about: &NewParam<'a>) -> Result<()> {
        if !self.is_form_named(param.name.at) {
            return Ok(());
        }
        let id = self.open();
        let object = self.param_object(param, about, param.name.at)?;
        self.set_form(id, param.name, object)
    }

    fn set_form(&mut self, id: StmtId, name: Name, value: ExprId) -> Result<()> {
        let target = Name { sym: self.form_variable(name.sym), at: name.at };
        self.tree.stmt_spans[id.0 as usize].lo = name.at;
        self.close(id, StmtKind::Assign { target, value });
        Ok(())
    }

    /// `TypeVar("T")` inside of other code, from the name on.
    pub(super) fn unnamed_type_variable(&mut self) -> Result<ExprId> {
        let start = self.tok;
        let name = Name { sym: start.sym, at: start.lo };
        let (param, about) = self.new_type_param(name)?;
        if self.source.needs_forms() {
            return self.param_object(&param, &about, start.lo);
        }
        self.source.need_forms();
        unsupported("a type variable without a name of its own is", Span::new(start.lo, self.last))
    }

    /// `TypeVar("T", None, (), NoDefault, "~")`
    fn param_object(&mut self, param: &TypeParam, about: &NewParam<'a>, at: u32) -> Result<ExprId> {
        let class = match param.stands_for {
            StandsFor::Type => "TypeVar",
            StandsFor::Params => "ParamSpec",
            StandsFor::Types => "TypeVarTuple",
        };
        let name = self.text(about.name.clone(), at);
        let choices: Vec<Span> = param.choices.iter().map(|&ty| self.tree.span(ty)).collect();
        let bound = match param.bound.map(|ty| self.tree.span(ty)) {
            Some(span) => self.read_again(span)?,
            None => self.add(Expr::NoneValue, at),
        };
        let first = self.items.len();
        for choice in choices {
            let choice = self.read_again(choice)?;
            self.items.push(choice);
        }
        let choices = finish(first, &mut self.items, &mut self.tree.items);
        let choices = self.add(Expr::Tuple(choices), at);
        let default = match param.default.map(|ty| self.tree.span(ty)) {
            Some(span) => self.read_again(span)?,
            None => {
                let file = self.source.module("builtins.typing").expect("it is a part of the library");
                let nothing = self.of_library(file, "NoDefault");
                self.add(Expr::Name(nothing), at)
            }
        };
        let sign = self.text(about.sign.into(), at);
        let callee = self.of_library(self.forms(), class);
        Ok(self.call_with(callee, &[name, bound, choices, default, sign], at))
    }
}
