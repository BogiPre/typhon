//! Types that a program uses as values: `list[int]` and `int | None` are objects of the library
//! where no type is meant.

use crate::walk::Checker;
use crate::{Ty, Use};
use typhon_base::Diagnostic;
use typhon_syntax::{Builtin, Expr, ExprId, StandsFor};

impl Checker<'_, '_> {
    fn forms_file(&self) -> usize {
        self.source.module("builtins.forms").expect("it is a part of the library")
    }

    /// Whether a value is one of these objects.
    pub(crate) fn is_type_value(&self, ty: Ty) -> bool {
        let Ty::Class(class) = self.out.known.sure(ty) else { return false };
        let name = self.tree.classes[self.out.known.as_written(class) as usize].name;
        self.source.needs_forms() && self.source.file_of(name.at) == self.forms_file()
    }

    /// The class that an expression names, and not one that a value has.
    fn class_named(&self, id: ExprId) -> Option<Ty> {
        let Expr::Name(name) = self.tree[id] else { return None };
        match self.locals.resolve(&self.out.scope, name) {
            Use::Class(class) => Some(Ty::Type(class)),
            Use::Builtin(_) => match self.class_in(id)? {
                Ty::ClassOf(class) => Some(Ty::Type(class)),
                ty => Some(ty).filter(|ty| matches!(ty, Ty::BuiltIn(_) | Ty::Type(_))),
            },
            _ => None,
        }
    }

    /// `kind[index]`, where `kind` is a class that can have types in brackets.
    pub(crate) fn item_of_class(&mut self, id: ExprId, object: ExprId, index: ExprId) -> Option<Ty> {
        let count = match self.class_named(object)? {
            Ty::BuiltIn(Builtin::List | Builtin::Dict | Builtin::Set | Builtin::Tuple | Builtin::Type) => None,
            Ty::Type(number) => {
                let class = &self.tree.classes[self.out.known.as_written(number) as usize];
                let protocols = self.source.module("builtins.protocols");
                let is_protocol = Some(class.file as usize) == protocols;
                let Some(generic) = class.generic else {
                    let is_callable = is_protocol && self.tree.name(class.name) == "Callable";
                    let maker = if is_callable { "_callable_item" } else { "_class_item" };
                    let takes_types = is_protocol || self.is_of_text(number, index);
                    return if takes_types { self.item_of_library(id, maker, object, index) } else { None };
                };
                let generic = &self.tree.generics[generic as usize];
                let is_plain = generic.params.iter().all(|param| param.stands_for == StandsFor::Type);
                let least = generic.params.iter().filter(|param| param.default.is_none()).count();
                let is_library = typhon_base::Source::is_library(class.file as usize);
                (!is_library).then_some((least, generic.params.len(), is_plain))
            }
            _ => return None,
        };
        let Some((least, most, is_plain)) = count else {
            return self.item_of_library(id, "_class_item", object, index);
        };
        if !self.source.needs_forms() {
            return Some(self.lacks_type_value(id));
        }
        let given = match self.tree[index] {
            Expr::Tuple(items) => items.len as usize,
            _ => 1,
        };
        let span = self.tree.span(id);
        if !is_plain || given < most && given >= least {
            let what = "a class with these type parameters and its types as a value is";
            self.report(Diagnostic::unsupported(what, span));
            return Some(Ty::Unknown);
        }
        if given != most {
            let types = if most == 1 { "type" } else { "types" };
            let title = format!("`{}` has {most} {types}, not {given}", self.source.snippet(self.tree.span(object)));
            self.report(Diagnostic::new("E0204", title, span, ""));
            return Some(Ty::Unknown);
        }
        self.becomes_library_call_with(id, "_own_item", self.forms_file(), &[object, index])
    }

    /// The same for a class of Python, which takes any types. The library has two functions for it.
    fn item_of_library(&mut self, id: ExprId, maker: &str, object: ExprId, index: ExprId) -> Option<Ty> {
        if !self.source.needs_forms() {
            return Some(self.lacks_type_value(id));
        }
        self.becomes_library_call_with(id, maker, self.forms_file(), &[object, index])
    }

    /// `left | right`, where one of them is a class or such an object, and the other one can be.
    pub(crate) fn either_type(&mut self, id: ExprId, left: ExprId, right: ExprId) -> Option<Ty> {
        let is_type = |id: ExprId| self.class_named(id).is_some() || self.is_type_value(self.out.types[id.index()]);
        let can_be = |id: ExprId| {
            let ty = self.out.types[id.index()];
            is_type(id) || ty == Ty::None || self.out.known.is_held(ty) || self.out.known.is_any(ty)
        };
        if !(is_type(left) && can_be(right) || is_type(right) && can_be(left)) {
            return None;
        }
        if !self.source.needs_forms() {
            return Some(self.lacks_type_value(id));
        }
        self.becomes_library_call_with(id, "_either", self.forms_file(), &[left, right])
    }

    /// Asks for what the library has for that, which it has once the program is read again.
    fn lacks_type_value(&mut self, id: ExprId) -> Ty {
        self.source.need_forms();
        let span = self.tree.span(id);
        let title = format!("`{}` as a value is", self.source.snippet(span));
        self.report(Diagnostic::unsupported(&title, span));
        Ty::Unknown
    }
}
