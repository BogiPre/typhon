//! The grammar of Python, for code that never runs.
//!
//! The parser passes over code that can't run, but Python refuses a file with a mistake anywhere in
//! it. This finds the first one by the words alone, and gives nothing in there a meaning.

use crate::texts::is_update;
use crate::token::{Kind, Token};
use typhon_base::Source;

/// What is around some code.
#[derive(Clone, Copy, Default)]
struct Around {
    in_function: bool,
    /// The same, or in a class inside of a function.
    is_inner: bool,
    is_async: bool,
    in_loop: bool,
}

/// What can be done with an expression, besides computing it.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Name,
    /// An attribute or an item.
    Place,
    /// A tuple or a list of things that can be set.
    Several,
    /// `*rest`
    Rest,
    Value,
}

/// Fails with the first word that can't be where it is.
type Read<T = ()> = Result<T, usize>;

struct Grammar<'s, 'w> {
    source: &'s Source,
    words: &'w [Token],
    at: usize,
    around: Around,
    /// How many brackets, blocks and functions are open. Python has a limit for them too.
    depth: u32,
    /// An `await` outside of an `async def`. Only a generator can have that.
    waits: Option<usize>,
}

/// The first word of a file that can't be where it is.
pub fn mistake(source: &Source, words: &[Token]) -> Option<usize> {
    let mut grammar = Grammar { source, words, at: 0, around: Around::default(), depth: 0, waits: None };
    grammar.whole().err().or(grammar.waits)
}

impl<'s> Grammar<'s, '_> {
    fn whole(&mut self) -> Read {
        while !self.is(Kind::End) {
            if !self.eat(Kind::Newline) {
                self.statement()?;
            }
        }
        Ok(())
    }

    fn kind_at(&self, at: usize) -> Kind {
        self.words.get(at).map_or(Kind::End, |word| word.kind)
    }

    fn kind(&self) -> Kind {
        self.kind_at(self.at)
    }

    fn is(&self, kind: Kind) -> bool {
        self.kind() == kind
    }

    fn eat(&mut self, kind: Kind) -> bool {
        let is_it = self.is(kind);
        self.at += usize::from(is_it);
        is_it
    }

    fn expect(&mut self, kind: Kind) -> Read {
        if self.eat(kind) { Ok(()) } else { Err(self.at) }
    }

    fn text(&self) -> &'s str {
        self.words.get(self.at).map_or("", |word| self.source.snippet(word.span()))
    }

    fn name(&mut self) -> Read<&'s str> {
        let text = self.text();
        self.expect(Kind::Name).map(|()| text)
    }

    fn deeper(&mut self) -> Read {
        const DEEPEST: u32 = 200;
        self.depth += 1;
        if self.depth > DEEPEST { Err(self.at) } else { Ok(()) }
    }

    /// Reads something inside of brackets or a block.
    fn inside<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.deeper()?;
        let result = read(self)?;
        self.depth -= 1;
        Ok(result)
    }

    /// Reads something that is at least one of these, with commas between them and maybe after them.
    fn list(&mut self, end: &[Kind], read: &mut dyn FnMut(&mut Self) -> Read) -> Read {
        loop {
            read(self)?;
            if !self.eat(Kind::Comma) || end.contains(&self.kind()) {
                return Ok(());
            }
        }
    }

    fn statement(&mut self) -> Read {
        let next = self.kind_at(self.at + 1);
        match self.kind() {
            Kind::At => {
                while self.eat(Kind::At) {
                    self.named()?;
                    self.expect(Kind::Newline)?;
                }
                let is_there = matches!(self.kind(), Kind::Def | Kind::Class)
                    || self.is(Kind::Async) && self.kind_at(self.at + 1) == Kind::Def;
                if is_there { self.statement() } else { Err(self.at) }
            }
            Kind::Def => self.function(false),
            Kind::Async => {
                self.at += 1;
                match self.kind() {
                    Kind::Def => self.function(true),
                    Kind::For | Kind::With if self.around.is_async => self.statement(),
                    _ => Err(self.at),
                }
            }
            Kind::Class => self.class(),
            Kind::If => {
                self.test_and_block()?;
                while self.is(Kind::Elif) {
                    self.test_and_block()?;
                }
                self.maybe_else()
            }
            Kind::While => {
                let outer = std::mem::replace(&mut self.around.in_loop, true);
                self.test_and_block()?;
                self.around.in_loop = outer;
                self.maybe_else()
            }
            Kind::For => {
                self.at += 1;
                self.targets(Kind::In)?;
                self.values()?;
                let outer = std::mem::replace(&mut self.around.in_loop, true);
                self.block()?;
                self.around.in_loop = outer;
                self.maybe_else()
            }
            Kind::With => self.with(),
            Kind::Try => self.try_statement(),
            Kind::Name if self.text() == "match" && self.is_match() => self.match_statement(),
            Kind::Name if self.text() == "type" && next == Kind::Name => {
                self.at += 2;
                self.type_params()?;
                self.expect(Kind::Assign)?;
                self.expression()?;
                self.line_end()
            }
            _ => self.line(),
        }
    }

    fn test_and_block(&mut self) -> Read {
        self.at += 1;
        self.named()?;
        self.block()
    }

    fn just_block(&mut self) -> Read {
        self.at += 1;
        self.block()
    }

    fn maybe_else(&mut self) -> Read {
        if self.is(Kind::Else) { self.just_block() } else { Ok(()) }
    }

    /// `:` and a block, or statements in the same line.
    fn block(&mut self) -> Read {
        self.expect(Kind::Colon)?;
        if !self.eat(Kind::Newline) {
            return self.line();
        }
        self.expect(Kind::Indent)?;
        self.inside(|grammar| {
            while !matches!(grammar.kind(), Kind::Dedent | Kind::End) {
                grammar.statement()?;
                while grammar.eat(Kind::Newline) {}
            }
            Ok(())
        })?;
        self.at += 1;
        while self.eat(Kind::Newline) {}
        Ok(())
    }

    fn line_end(&mut self) -> Read {
        if self.eat(Kind::Newline) || self.is(Kind::End) { Ok(()) } else { Err(self.at) }
    }

    /// Simple statements in one line.
    fn line(&mut self) -> Read {
        loop {
            self.simple()?;
            if !self.eat(Kind::Semicolon) || matches!(self.kind(), Kind::Newline | Kind::End) {
                return self.line_end();
            }
        }
    }

    fn simple(&mut self) -> Read {
        let (at, kind) = (self.at, self.kind());
        let ends = matches!(self.kind_at(at + 1), Kind::Newline | Kind::Semicolon | Kind::End);
        let is_lazy =
            kind == Kind::Name && self.text() == "lazy" && matches!(self.kind_at(at + 1), Kind::Import | Kind::From);
        self.at += usize::from(is_lazy);
        match self.kind() {
            Kind::Break | Kind::Continue if !self.around.in_loop => return Err(at),
            Kind::Return if !self.around.in_function => return Err(at),
            Kind::Nonlocal if !self.around.is_inner => return Err(at),
            Kind::Import | Kind::From if is_lazy && self.around.is_inner => return Err(at),
            Kind::Pass | Kind::Break | Kind::Continue => self.at += 1,
            Kind::Return if ends => self.at += 1,
            Kind::Return => {
                self.at += 1;
                self.values()?;
            }
            Kind::Raise if ends => self.at += 1,
            Kind::Raise => {
                self.at += 1;
                self.expression()?;
                if self.eat(Kind::From) {
                    self.expression()?;
                }
            }
            Kind::Global | Kind::Nonlocal => {
                self.at += 1;
                self.list(&[], &mut |grammar| grammar.name().map(|_| ()))?;
            }
            Kind::Del => {
                self.at += 1;
                self.list(&[Kind::Newline, Kind::Semicolon, Kind::End], &mut |grammar| {
                    let at = grammar.at;
                    match grammar.primary()? {
                        Shape::Name | Shape::Place | Shape::Several => Ok(()),
                        _ => Err(at),
                    }
                })?;
            }
            Kind::Assert => {
                self.at += 1;
                self.expression()?;
                if self.eat(Kind::Comma) {
                    self.expression()?;
                }
            }
            Kind::Import => {
                self.at += 1;
                self.list(&[], &mut |grammar| {
                    grammar.dotted()?;
                    grammar.maybe_as()
                })?;
            }
            Kind::From => self.from_import()?,
            _ => self.assignment()?,
        }
        Ok(())
    }

    fn dotted(&mut self) -> Read {
        self.name()?;
        while self.eat(Kind::Dot) {
            self.name()?;
        }
        Ok(())
    }

    fn maybe_as(&mut self) -> Read {
        if self.eat(Kind::As) { self.name().map(|_| ()) } else { Ok(()) }
    }

    fn from_import(&mut self) -> Read {
        self.at += 1;
        let start = self.at;
        while self.eat(Kind::Dot) || self.eat(Kind::Ellipsis) {}
        if self.at == start || !self.is(Kind::Import) {
            self.dotted()?;
        }
        self.expect(Kind::Import)?;
        if self.is(Kind::Star) {
            self.at += 1;
            return if self.around.in_function { Err(self.at - 1) } else { Ok(()) };
        }
        let in_brackets = self.eat(Kind::OpenParen);
        let end: &[Kind] = if in_brackets { &[Kind::CloseParen] } else { &[] };
        self.list(end, &mut |grammar| {
            grammar.name()?;
            grammar.maybe_as()
        })?;
        if in_brackets { self.expect(Kind::CloseParen) } else { Ok(()) }
    }

    /// An expression, or something that sets what stands before a `=`.
    fn assignment(&mut self) -> Read {
        let (mut at, mut shape) = (self.at, self.values_or_yield()?);
        if self.is(Kind::Colon) {
            if !matches!(shape, Shape::Name | Shape::Place) {
                return Err(at);
            }
            self.at += 1;
            self.expression()?;
            if self.eat(Kind::Assign) {
                self.values_or_yield()?;
            }
        } else if is_update(self.kind()) {
            if !matches!(shape, Shape::Name | Shape::Place) {
                return Err(at);
            }
            self.at += 1;
            self.values_or_yield()?;
        } else {
            while self.is(Kind::Assign) {
                if !matches!(shape, Shape::Name | Shape::Place | Shape::Several) {
                    return Err(at);
                }
                self.at += 1;
                (at, shape) = (self.at, self.values_or_yield()?);
            }
        }
        Ok(())
    }

    fn values_or_yield(&mut self) -> Read<Shape> {
        if self.is(Kind::Yield) { self.yielded().map(|()| Shape::Value) } else { self.values() }
    }

    fn yielded(&mut self) -> Read {
        if !self.around.in_function {
            return Err(self.at);
        }
        self.at += 1;
        if self.is(Kind::From) {
            self.at += 1;
            return if self.around.is_async { Err(self.at - 1) } else { self.expression().map(|_| ()) };
        }
        if !self.is_after_values() {
            self.values()?;
        }
        Ok(())
    }

    /// Whether no other value can follow.
    fn is_after_values(&self) -> bool {
        use Kind::*;
        matches!(
            self.kind(),
            Newline | Semicolon | End | CloseParen | CloseBracket | CloseBrace | Assign | Colon | Conversion | In
        ) || is_update(self.kind())
    }

    /// One value, or several with commas, where some can be `*rest`. A `:=` needs parentheses here.
    fn values(&mut self) -> Read<Shape> {
        let (at, mut shapes, mut is_one) = (self.at, vec![], true);
        loop {
            let has_star = self.is(Kind::Star);
            shapes.push(if has_star { self.starred()? } else { self.expression()? });
            if !self.eat(Kind::Comma) {
                break;
            }
            is_one = false;
            if self.is_after_values() {
                break;
            }
        }
        match shapes[..] {
            [_] if is_one && self.kind_at(at) == Kind::Star => Err(at),
            [shape] if is_one => Ok(shape),
            _ => Ok(together(&shapes)),
        }
    }

    fn starred(&mut self) -> Read<Shape> {
        if self.eat(Kind::Star) {
            let shape = self.operation()?;
            return Ok(if shape == Shape::Value { Shape::Value } else { Shape::Rest });
        }
        self.named()
    }

    /// An expression, or `name := expression`.
    fn named(&mut self) -> Read<Shape> {
        let (at, shape) = (self.at, self.expression()?);
        if !self.is(Kind::Walrus) {
            return Ok(shape);
        }
        if shape != Shape::Name || self.at != at + 1 {
            return Err(self.at);
        }
        self.at += 1;
        self.expression()?;
        Ok(Shape::Value)
    }

    fn expression(&mut self) -> Read<Shape> {
        if self.is(Kind::Lambda) {
            return self.lambda();
        }
        let mut shape = self.either()?;
        while self.eat(Kind::If) {
            self.either()?;
            self.expect(Kind::Else)?;
            shape = Shape::Value;
            if self.is(Kind::Lambda) {
                return self.lambda();
            }
            self.either()?;
        }
        Ok(shape)
    }

    fn lambda(&mut self) -> Read<Shape> {
        self.at += 1;
        self.params(Kind::Colon)?;
        self.expect(Kind::Colon)?;
        let around = Around { in_function: true, is_inner: true, ..Around::default() };
        let outer = std::mem::replace(&mut self.around, around);
        self.inside(Self::expression)?;
        self.around = outer;
        Ok(Shape::Value)
    }

    /// Comparisons with `and`, `or` and `not`.
    fn either(&mut self) -> Read<Shape> {
        let mut is_alone = true;
        loop {
            while self.eat(Kind::Not) {
                is_alone = false;
            }
            let shape = self.operation()?;
            while self.comparison()? {
                self.operation()?;
                is_alone = false;
            }
            if !self.eat(Kind::And) && !self.eat(Kind::Or) {
                return Ok(if is_alone { shape } else { Shape::Value });
            }
            is_alone = false;
        }
    }

    /// Goes past `<`, `not in` and the like.
    fn comparison(&mut self) -> Read<bool> {
        match self.kind() {
            Kind::Less | Kind::LessEq | Kind::Greater | Kind::GreaterEq | Kind::EqEq | Kind::NotEq | Kind::In => {
                self.at += 1;
            }
            Kind::Is => {
                self.at += 1;
                self.eat(Kind::Not);
            }
            Kind::Not => {
                self.at += 1;
                self.expect(Kind::In)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Everything that binds tighter than a comparison.
    fn operation(&mut self) -> Read<Shape> {
        use Kind::*;
        let mut is_alone = true;
        loop {
            while matches!(self.kind(), Plus | Minus | Tilde) {
                self.at += 1;
                is_alone = false;
            }
            let shape = self.primary()?;
            let is_more = matches!(
                self.kind(),
                Plus | Minus
                    | Star
                    | Slash
                    | SlashSlash
                    | Percent
                    | At
                    | Amp
                    | Bar
                    | Caret
                    | LessLess
                    | GreaterGreater
                    | StarStar
            );
            if !is_more {
                return Ok(if is_alone { shape } else { Shape::Value });
            }
            is_alone = false;
            self.at += 1;
        }
    }

    /// A value with its calls, attributes and items.
    fn primary(&mut self) -> Read<Shape> {
        let waits = self.is(Kind::Await);
        if waits && !self.around.is_async {
            self.waits.get_or_insert(self.at);
        }
        self.at += usize::from(waits);
        let mut shape = self.atom()?;
        loop {
            match self.kind() {
                Kind::Dot => {
                    self.at += 1;
                    self.name()?;
                    shape = Shape::Place;
                }
                Kind::OpenParen => {
                    self.inside(Self::arguments)?;
                    shape = Shape::Value;
                }
                Kind::OpenBracket => {
                    self.at += 1;
                    self.inside(|grammar| grammar.list(&[Kind::CloseBracket], &mut Self::index))?;
                    self.expect(Kind::CloseBracket)?;
                    shape = Shape::Place;
                }
                _ => return Ok(if waits { Shape::Value } else { shape }),
            }
        }
    }

    /// `first:last:step`, or a value.
    fn index(&mut self) -> Read {
        if !self.is(Kind::Colon) {
            let (at, has_star) = (self.at, self.is(Kind::Star));
            self.starred()?;
            if self.is(Kind::Colon) && (has_star || self.kind_at(at + 1) == Kind::Walrus) {
                return Err(self.at);
            }
        }
        for _ in 0..2 {
            if !self.eat(Kind::Colon) {
                break;
            }
            if !matches!(self.kind(), Kind::Colon | Kind::Comma | Kind::CloseBracket) {
                self.expression()?;
            }
        }
        Ok(())
    }

    /// The parentheses of a call. The answer is whether a generator is in them without its own.
    fn arguments(&mut self) -> Read<bool> {
        self.at += 1;
        let (first, mut names, mut only_named, mut is_generator) = (self.at, vec![], false, false);
        while !self.is(Kind::CloseParen) {
            let at = self.at;
            if self.eat(Kind::StarStar) {
                self.expression()?;
                only_named = true;
                names.push("");
            } else if self.eat(Kind::Star) {
                self.expression()?;
                is_generator |= self.generator(at, first)?;
                if names.contains(&"") {
                    return Err(at);
                }
            } else if self.kind_at(at + 1) == Kind::Assign {
                let name = self.name()?;
                if names.contains(&name) {
                    return Err(at);
                }
                names.push(name);
                self.at += 1;
                self.expression()?;
                only_named = true;
            } else {
                self.named()?;
                is_generator |= self.generator(at, first)?;
                if only_named {
                    return Err(at);
                }
            }
            if !self.eat(Kind::Comma) {
                break;
            }
        }
        self.expect(Kind::CloseParen)?;
        Ok(is_generator)
    }

    /// The loops of a generator in the parentheses of a call, if there are any. Only one that is
    /// alone can leave out its own.
    fn generator(&mut self, start: usize, first: usize) -> Read<bool> {
        let at = self.at;
        if !matches!(self.kind(), Kind::For | Kind::Async) {
            return Ok(false);
        }
        self.loops(Some(start))?;
        if start == first && self.is(Kind::CloseParen) { Ok(true) } else { Err(at) }
    }

    fn atom(&mut self) -> Read<Shape> {
        let kind = self.kind();
        match kind {
            Kind::Name => {
                self.at += 1;
                return Ok(Shape::Name);
            }
            Kind::Int | Kind::Float | Kind::True | Kind::False | Kind::NoneValue | Kind::Ellipsis => self.at += 1,
            Kind::Bytes => while self.eat(Kind::Bytes) {},
            Kind::Str | Kind::Format => {
                while matches!(self.kind(), Kind::Str | Kind::Format) {
                    if !self.eat(Kind::Str) {
                        self.pieces(Kind::FormatEnd)?;
                    }
                }
            }
            Kind::Template => {
                while self.is(Kind::Template) {
                    self.pieces(Kind::FormatEnd)?;
                }
            }
            Kind::OpenParen => return self.inside(Self::in_parens),
            Kind::OpenBracket => return self.inside(Self::in_brackets),
            Kind::OpenBrace => self.inside(Self::in_braces)?,
            _ => return Err(self.at),
        }
        // Text, bytes and templates can't be mixed.
        let is_mixed = matches!(kind, Kind::Str | Kind::Format | Kind::Bytes | Kind::Template)
            && matches!(self.kind(), Kind::Str | Kind::Format | Kind::Bytes | Kind::Template);
        if is_mixed { Err(self.at) } else { Ok(Shape::Value) }
    }

    /// The inside of an f-string, or of the format of a value in one.
    fn pieces(&mut self, end: Kind) -> Read {
        self.at += 1;
        while !self.eat(end) {
            if self.eat(Kind::Piece) {
                continue;
            }
            self.expect(Kind::OpenBrace)?;
            self.values_or_yield()?;
            self.eat(Kind::Assign);
            self.eat(Kind::Conversion);
            if self.is(Kind::Colon) {
                self.inside(|grammar| grammar.pieces(Kind::CloseBrace))?;
            } else {
                self.expect(Kind::CloseBrace)?;
            }
        }
        Ok(())
    }

    fn in_parens(&mut self) -> Read<Shape> {
        self.at += 1;
        if self.eat(Kind::CloseParen) {
            return Ok(Shape::Several);
        }
        let shape = if self.is(Kind::Yield) {
            self.yielded()?;
            Shape::Value
        } else {
            self.parts(Kind::CloseParen)?
        };
        self.expect(Kind::CloseParen)?;
        Ok(shape)
    }

    fn in_brackets(&mut self) -> Read<Shape> {
        self.at += 1;
        if self.eat(Kind::CloseBracket) {
            return Ok(Shape::Several);
        }
        let shape = self.parts(Kind::CloseBracket)?;
        self.expect(Kind::CloseBracket)?;
        Ok(shape)
    }

    /// A tuple, a list or a comprehension, without its brackets.
    fn parts(&mut self, end: Kind) -> Read<Shape> {
        let (at, first) = (self.at, self.starred()?);
        if matches!(self.kind(), Kind::For | Kind::Async) {
            self.loops((end == Kind::CloseParen).then_some(at))?;
            return Ok(Shape::Value);
        }
        let is_one = !self.is(Kind::Comma);
        let mut shapes = vec![first];
        while self.eat(Kind::Comma) && !self.is(end) {
            shapes.push(self.starred()?);
        }
        let is_list = end == Kind::CloseBracket;
        match first {
            _ if self.words[at].kind == Kind::Star && is_one && !is_list => Err(at),
            _ if is_one && !is_list => Ok(first),
            _ => Ok(together(&shapes)),
        }
    }

    /// A set or a dictionary.
    fn in_braces(&mut self) -> Read {
        self.at += 1;
        let (first, mut is_dict) = (self.at, false);
        while !self.is(Kind::CloseBrace) {
            let at = self.at;
            let has_key = if self.eat(Kind::StarStar) {
                self.operation()?;
                true
            } else if self.is(Kind::Star) {
                self.starred()?;
                false
            } else {
                self.named()?;
                if self.is(Kind::Colon) && self.kind_at(at + 1) == Kind::Walrus {
                    return Err(self.at);
                }
                let has_key = self.eat(Kind::Colon);
                if has_key {
                    self.expression()?;
                }
                has_key
            };
            if at == first {
                is_dict = has_key;
                if matches!(self.kind(), Kind::For | Kind::Async) {
                    self.loops(None)?;
                    break;
                }
            } else if is_dict != has_key {
                return Err(at);
            }
            if !self.eat(Kind::Comma) {
                break;
            }
        }
        self.expect(Kind::CloseBrace)
    }

    /// `for x in xs if x`, as often as it is there. A generator starts at `generator`.
    fn loops(&mut self, generator: Option<usize>) -> Read {
        // Whoever goes through a generator waits for all but what the first loop goes through.
        self.waits.take_if(|at| generator.is_some_and(|start| *at >= start));
        let mut after_first = None;
        while matches!(self.kind(), Kind::For | Kind::Async) {
            let at = self.at;
            if self.eat(Kind::Async) && !self.around.is_async && generator.is_none() {
                return Err(at);
            }
            self.expect(Kind::For)?;
            self.targets(Kind::In)?;
            self.either()?;
            let rest = *after_first.get_or_insert(self.at);
            while self.eat(Kind::If) {
                self.either()?;
            }
            self.waits.take_if(|at| generator.is_some() && *at >= rest);
        }
        Ok(())
    }

    /// What a loop sets, up to this word and with it.
    fn targets(&mut self, end: Kind) -> Read {
        let (first, mut last) = (self.at, self.at);
        self.list(&[end], &mut |grammar| {
            last = grammar.at;
            grammar.eat(Kind::Star);
            grammar.target()
        })?;
        self.is_no_lone_rest(first, last)?;
        self.expect(end)
    }

    /// Fails if everything from `first` to here is `*rest`. The last part starts at `last`.
    fn is_no_lone_rest(&self, first: usize, last: usize) -> Read {
        let has_comma = first != last || self.kind_at(self.at - 1) == Kind::Comma;
        if self.kind_at(first) == Kind::Star && !has_comma { Err(first) } else { Ok(()) }
    }

    fn target(&mut self) -> Read {
        let at = self.at;
        match self.primary()? {
            Shape::Name | Shape::Place | Shape::Several => Ok(()),
            _ => Err(at),
        }
    }

    fn function(&mut self, is_async: bool) -> Read {
        self.at += 1;
        self.name()?;
        self.type_params()?;
        self.expect(Kind::OpenParen)?;
        self.params(Kind::CloseParen)?;
        self.expect(Kind::CloseParen)?;
        if self.eat(Kind::Arrow) {
            self.expression()?;
        }
        let outer =
            std::mem::replace(&mut self.around, Around { in_function: true, is_inner: true, is_async, in_loop: false });
        self.block()?;
        self.around = outer;
        Ok(())
    }

    /// The parameters of a function or a `lambda`, up to this word.
    fn params(&mut self, end: Kind) -> Read {
        let (mut names, mut needs_default, mut has_slash, mut has_star) = (vec![], false, false, false);
        while !self.is(end) {
            let at = self.at;
            if self.eat(Kind::Slash) {
                if has_slash || has_star || names.is_empty() {
                    return Err(at);
                }
                has_slash = true;
            } else if self.eat(Kind::StarStar) {
                self.param(&mut names, end, false)?;
                self.eat(Kind::Comma);
                return if self.is(end) { Ok(()) } else { Err(self.at) };
            } else if self.eat(Kind::Star) {
                if has_star {
                    return Err(at);
                }
                has_star = true;
                if self.is(Kind::Name) {
                    self.param(&mut names, end, true)?;
                } else if !self.is(Kind::Comma) || self.kind_at(self.at + 1) != Kind::Name {
                    return Err(at);
                }
            } else {
                self.param(&mut names, end, false)?;
                let has_default = self.eat(Kind::Assign);
                if has_default {
                    self.expression()?;
                } else if needs_default && !has_star {
                    return Err(at);
                }
                needs_default |= has_default;
            }
            if !self.eat(Kind::Comma) {
                break;
            }
        }
        Ok(())
    }

    fn param(&mut self, names: &mut Vec<&'s str>, end: Kind, can_unpack: bool) -> Read {
        let at = self.at;
        let name = self.name()?;
        if names.contains(&name) {
            return Err(at);
        }
        names.push(name);
        // In a `lambda`, the `:` is the end.
        if end != Kind::Colon && self.eat(Kind::Colon) {
            if can_unpack {
                self.eat(Kind::Star);
            }
            self.expression()?;
        }
        Ok(())
    }

    /// `[T: int, *Ts, **P = [int]]`, if it is there.
    fn type_params(&mut self) -> Read {
        if !self.eat(Kind::OpenBracket) {
            return Ok(());
        }
        self.list(&[Kind::CloseBracket], &mut |grammar| {
            let has_star = grammar.eat(Kind::Star);
            let is_plain = !has_star && !grammar.eat(Kind::StarStar);
            grammar.name()?;
            if is_plain && grammar.eat(Kind::Colon) {
                grammar.expression()?;
            }
            if grammar.eat(Kind::Assign) {
                if has_star {
                    grammar.eat(Kind::Star);
                }
                grammar.expression()?;
            }
            Ok(())
        })?;
        self.expect(Kind::CloseBracket)
    }

    fn class(&mut self) -> Read {
        self.at += 1;
        self.name()?;
        self.type_params()?;
        let at = self.at;
        if self.is(Kind::OpenParen) && self.inside(Self::arguments)? {
            return Err(at);
        }
        let inside = Around { is_inner: self.around.is_inner, ..Around::default() };
        let outer = std::mem::replace(&mut self.around, inside);
        self.block()?;
        self.around = outer;
        Ok(())
    }

    fn with(&mut self) -> Read {
        self.at += 1;
        // `with (open(a) as b, open(c) as d):` looks like a tuple until the first `as`.
        let start = self.at;
        if self.eat(Kind::OpenParen) {
            let result = self.with_parts(&[Kind::CloseParen]).and_then(|()| self.expect(Kind::CloseParen));
            if result.is_ok() && self.is(Kind::Colon) {
                return self.block();
            }
            self.at = start;
        }
        self.with_parts(&[])?;
        self.block()
    }

    fn with_parts(&mut self, end: &[Kind]) -> Read {
        self.list(end, &mut |grammar| {
            grammar.expression()?;
            if grammar.eat(Kind::As) { grammar.target() } else { Ok(()) }
        })
    }

    fn try_statement(&mut self) -> Read {
        self.just_block()?;
        let (mut has_star, mut is_last) = (None, false);
        while self.is(Kind::Except) {
            if is_last {
                return Err(self.at);
            }
            let (is_star, takes_all) = self.handler(has_star)?;
            (has_star, is_last) = (Some(is_star), takes_all);
        }
        if has_star.is_some() {
            self.maybe_else()?;
        }
        match self.kind() {
            Kind::Finally => self.just_block(),
            _ if has_star.is_none() => Err(self.at),
            _ => Ok(()),
        }
    }

    /// One `except`. Returns whether it has a `*`, and whether it handles everything.
    fn handler(&mut self, has_star: Option<bool>) -> Read<(bool, bool)> {
        self.at += 1;
        let is_star = self.eat(Kind::Star);
        if has_star.is_some_and(|has_star| has_star != is_star) {
            return Err(self.at - 1);
        }
        let takes_all = self.is(Kind::Colon) && !is_star;
        if !takes_all {
            self.expression()?;
            let is_one = !self.is(Kind::Comma);
            while self.eat(Kind::Comma) && !self.is(Kind::Colon) {
                self.expression()?;
            }
            if is_one {
                self.maybe_as()?;
            }
        }
        self.block()?;
        Ok((is_star, takes_all))
    }

    /// Whether `match` starts a statement here, and isn't a name.
    fn is_match(&mut self) -> bool {
        let (start, depth) = (self.at, self.depth);
        self.at += 1;
        let is_it = self.parts(Kind::Colon).is_ok()
            && self.is(Kind::Colon)
            && self.kind_at(self.at + 1) == Kind::Newline
            && self.kind_at(self.at + 2) == Kind::Indent;
        (self.at, self.depth) = (start, depth);
        is_it
    }

    fn match_statement(&mut self) -> Read {
        self.at += 1;
        self.parts(Kind::Colon)?;
        // The `:`, the end of the line and the start of the block.
        self.at += 3;
        self.inside(|grammar| {
            while !matches!(grammar.kind(), Kind::Dedent | Kind::End) {
                if grammar.text() != "case" {
                    return Err(grammar.at);
                }
                grammar.at += 1;
                grammar.sequence(&[Kind::Colon, Kind::If], true)?;
                if grammar.eat(Kind::If) {
                    grammar.named()?;
                }
                grammar.block()?;
            }
            Ok(())
        })?;
        self.at += 1;
        while self.eat(Kind::Newline) {}
        Ok(())
    }

    /// Patterns with commas between them, of which one can be `*rest`.
    fn sequence(&mut self, end: &[Kind], needs_comma: bool) -> Read {
        let (first, mut last, mut has_rest) = (self.at, self.at, false);
        self.list(end, &mut |grammar| {
            last = grammar.at;
            if !grammar.is(Kind::Star) {
                return grammar.pattern();
            }
            if std::mem::replace(&mut has_rest, true) {
                return Err(grammar.at);
            }
            grammar.at += 1;
            grammar.name().map(|_| ())
        })?;
        if needs_comma { self.is_no_lone_rest(first, last) } else { Ok(()) }
    }

    fn pattern(&mut self) -> Read {
        loop {
            self.inside(Self::closed_pattern)?;
            if !self.eat(Kind::Bar) {
                return self.maybe_as();
            }
        }
    }

    fn closed_pattern(&mut self) -> Read {
        match self.kind() {
            Kind::Name => {
                self.dotted()?;
                if self.eat(Kind::OpenParen) {
                    let mut has_names = false;
                    self.patterns(Kind::CloseParen, |grammar| {
                        if grammar.kind_at(grammar.at + 1) == Kind::Assign {
                            grammar.name()?;
                            grammar.at += 1;
                            has_names = true;
                        } else if has_names {
                            return Err(grammar.at);
                        }
                        grammar.pattern()
                    })?;
                }
                Ok(())
            }
            Kind::OpenParen | Kind::OpenBracket => {
                let end = if self.is(Kind::OpenParen) { Kind::CloseParen } else { Kind::CloseBracket };
                self.at += 1;
                if !self.is(end) {
                    self.sequence(&[end], end == Kind::CloseParen)?;
                }
                self.expect(end)
            }
            Kind::OpenBrace => {
                self.at += 1;
                let mut has_rest = false;
                self.patterns(Kind::CloseBrace, |grammar| {
                    if has_rest {
                        return Err(grammar.at);
                    }
                    if grammar.eat(Kind::StarStar) {
                        has_rest = true;
                        return grammar.name().map(|_| ());
                    }
                    grammar.operation()?;
                    grammar.expect(Kind::Colon)?;
                    grammar.pattern()
                })
            }
            Kind::Format | Kind::Template => Err(self.at),
            Kind::Str | Kind::Bytes | Kind::True | Kind::False | Kind::NoneValue => self.atom().map(|_| ()),
            // `-1` and `1 + 2j`.
            _ => {
                self.at += usize::from(matches!(self.kind(), Kind::Plus | Kind::Minus));
                let mut has_more = true;
                while has_more {
                    if !self.eat(Kind::Int) && !self.eat(Kind::Float) {
                        return Err(self.at);
                    }
                    has_more = self.eat(Kind::Plus) || self.eat(Kind::Minus);
                }
                Ok(())
            }
        }
    }

    /// Patterns with commas between them, up to this bracket and with it.
    fn patterns(&mut self, end: Kind, mut read: impl FnMut(&mut Self) -> Read) -> Read {
        if !self.is(end) {
            self.list(&[end], &mut read)?;
        }
        self.expect(end)
    }
}

/// What a tuple or a list of these is.
fn together(shapes: &[Shape]) -> Shape {
    let rests = shapes.iter().filter(|&&shape| shape == Shape::Rest).count();
    if rests > 1 || shapes.contains(&Shape::Value) { Shape::Value } else { Shape::Several }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_are_judged_like_python_does() {
        let mut others = vec![];
        for line in include_str!("grammar/pieces.txt").lines().skip(1) {
            let (answer, code) = line.split_at(6);
            let source = Source::new("main.py", code.replace("\\n", "\n"));
            // A mistake can already be in how the words are written.
            let is_wrong = crate::words(&source, Source::MAIN).is_none_or(|words| mistake(&source, &words).is_some());
            if is_wrong != (answer.trim() == "wrong") {
                others.push(line);
            }
        }
        assert!(others.is_empty(), "{others:#?}");
    }
}
