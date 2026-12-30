//! What compiled code asks of CPython, where it is a module there. An object of Python is a number
//! in compiled code, and so is one of its own that it hands over.

macro_rules! acts {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Act {
            $($(#[$doc])* $name,)*
        }

        impl Act {
            pub const ALL: &[Act] = &[$(Act::$name),*];
        }
    };
}

// Each takes three numbers. A result is a new object of Python, unless it is a part of another one.
acts! {
    /// What a value is, as one of [`Kind`].
    Kind,
    /// Whether it is one of these: a value, and the number of the type.
    Is,
    /// Fails, because the value has another type.
    Wrong,
    IsTrue,
    /// `None`, `False` or `True`
    Constant,
    /// The size of a list, which nothing else can be.
    ListSize,
    ListItem,
    TupleSize,
    TupleItem,
    /// The place after the next entry of a dictionary, or 0.
    NextEntry,
    /// What that found.
    Key,
    Value,
    /// The items of a set, or of a frozen one if the second number says so.
    SetItems,
    NewList,
    /// Puts something at a place of a new list. It takes over the item.
    SetItem,
    Append,
    /// Leaves only the first items of a list.
    Cut,
    NewTuple,
    SetPart,
    NewDict,
    SetEntry,
    ClearDict,
    NewSet,
    Add,
    ClearSet,
    /// A frozen set instead of this one.
    Freeze,
    /// The object that a value of Python already stands for: the value, and the number of the type.
    Met,
    /// Notes for this call that an object stands for a value: the value, the object, and the
    /// number of the type with the entry of what is around it.
    Meet,
    /// How many of these notes there are, and what is in them.
    Notes,
    NoteValue,
    NoteObject,
    NoteType,
    /// The value for an object that Python has to share, or 0 if nobody else has it: the object,
    /// how many owners are known, and the number of the type.
    Share,
    Owners,
    LetGo,
    /// An object from its value in Python, and the other way round.
    ObjectIn,
    ObjectOut,
    /// The same for the members of an enum, by their places.
    MemberIn,
    MemberOut,
    /// The value of a `Flag`, and one for a value.
    FlagIn,
    FlagOut,
    /// A named tuple from a tuple.
    TupleOut,
    /// A `bytes` for the memory of something in Python, or a `bytearray` if the second number says
    /// that it has to be one that can change. The third one is the note about what it is in.
    Lend,
    /// What the items in there are, as `struct` writes it.
    Format,
}

/// What a value of Python can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Int,
    Bool,
    Float,
    Text,
    Bytes,
    List,
    Tuple,
    Dict,
    Set,
    Frozen,
    /// `bytearray`
    Room,
    None,
    /// No argument.
    Missing,
    Other,
}
