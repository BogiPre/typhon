//! Types as values, such as `Optional[int]`, and annotations. While the program runs, the library
//! looks whether what stands in the brackets makes sense, and whether something has annotations. For
//! what is written out, that is known before.

use crate::raises::Cause;
use std::collections::HashSet;
use typhon_base::{Source, Span};
use typhon_ir::{Function, Op, Routine, Val};
use typhon_syntax::{Expr, ExprId, Sym, Tree};

pub struct Types {
    /// The library for them.
    files: Vec<Span>,
    /// Those that make sense.
    right: HashSet<Span>,
    /// The function for `object.__annotations__`.
    asked: Option<Sym>,
}

impl Types {
    pub fn new(source: &Source, tree: &Tree) -> Types {
        let (forms, annotations) = (source.module("builtins.forms"), source.module("annotationlib"));
        let find = |file: Option<usize>, name: &str| {
            let mut all = tree.functions.iter();
            all.find(|code| Some(code.file as usize) == file && tree.name(code.name) == name).map(|code| code.name.sym)
        };
        let (special, callable) = (find(forms, "_special"), find(forms, "_callable_item"));
        let (asked, noted) = (find(annotations, "_annotations_at"), find(annotations, "_get_annotations"));
        let is_right = |id: ExprId| match tree[id] {
            Expr::Call { callee, args } => match tree.args[args.range()] {
                [_, index] if Some(callee) == callable => takes_and_gives(tree, index.value),
                [form, index] => has_right_types(tree, special, form.value, index.value),
                [_, eval, format] => Some(callee) == noted && is_known_format(tree, eval.value, format.value),
                _ => false,
            },
            Expr::Item { object, index } => has_right_types(tree, special, object, index),
            _ => false,
        };
        let files: Vec<Span> = [forms, annotations]
            .into_iter()
            .flatten()
            .map(|file| {
                let range = source.range(file);
                Span::new(range.start as u32, range.end as u32)
            })
            .collect();
        let all = (1..tree.exprs.len()).map(ExprId::new).filter(|&id| is_right(id));
        let right = all.map(|id| tree.span(id)).collect();
        Types { files, right, asked }
    }

    /// Whether something that the library raises at `origin` can happen in `v`, which is at `here`.
    pub fn is_possible(&self, tree: &Tree, ir: &Function, v: Val, cause: Cause, here: Span, origin: Span) -> bool {
        let is_own = |place: Span| self.files.iter().any(|file| file.lo <= place.lo && place.hi <= file.hi);
        match cause {
            // It only takes what it knows to be there.
            Cause::Fails(_) | Cause::By(Routine::NoKey, _) => !is_own(origin) && !is_own(here),
            _ => !is_own(origin) || !self.right.contains(&here) && !self.has_annotations(tree, ir, v),
        }
    }

    /// Whether this asks for the annotations of something that certainly has them. The place of
    /// anything else starts with a mark.
    fn has_annotations(&self, tree: &Tree, ir: &Function, v: Val) -> bool {
        let Op::Call(callee, args) = ir.op(v) else { return false };
        let place = |text: u32| &ir.texts[text as usize];
        tree.functions.get(callee as usize).is_some_and(|code| Some(code.name.sym) == self.asked)
            && matches!(ir.op(ir.list(args)[0]), Op::Text(text) if !place(text).starts_with(['-', '=']))
    }
}

/// `[int, str], bool` or `..., bool`
fn takes_and_gives(tree: &Tree, index: ExprId) -> bool {
    let Expr::Tuple(items) = tree[index] else { return false };
    let [takes, _] = tree.items[items.range()] else { return false };
    let ellipsis = |name: Sym| tree.symbols.name(name) == "Ellipsis";
    matches!(tree[takes], Expr::List(_)) || matches!(tree[takes], Expr::Name(name) if ellipsis(name))
}

/// Whether `object` is `_special("Optional", None, 1)`, or another one that takes these types.
fn has_right_types(tree: &Tree, special: Option<Sym>, object: ExprId, index: ExprId) -> bool {
    let Expr::Call { callee, args } = tree[object] else { return false };
    let [name, class, count] = tree.args[args.range()] else { return false };
    let (Expr::Str(name), Expr::Int(count)) = (tree[name.value], tree[count.value]) else { return false };
    let given = if let Expr::Tuple(items) = tree[index] { Some(items.len) } else { None };
    Some(callee) == special
        && match &*tree.texts[name as usize] {
            "Any" | "Self" | "Never" | "NoReturn" | "LiteralString" | "TypeAlias" | "Concatenate" => false,
            "Union" | "Literal" | "Tuple" => true,
            "Annotated" => given.is_some_and(|given| given > 1),
            "Callable" => given == Some(2),
            _ if matches!(tree[class.value], Expr::NoneValue) => given.is_none(),
            _ => u64::from(given.unwrap_or(1)) == count,
        }
}

/// Whether `get_annotations` takes this `eval_str=` together with this `format=`.
fn is_known_format(tree: &Tree, eval: ExprId, format: ExprId) -> bool {
    match tree[format] {
        Expr::Int(format) => format == 1,
        Expr::Attribute { name, .. } => match tree.symbols.name(name) {
            "VALUE" => true,
            "FORWARDREF" | "STRING" => matches!(tree[eval], Expr::Bool(false)),
            _ => false,
        },
        _ => false,
    }
}
