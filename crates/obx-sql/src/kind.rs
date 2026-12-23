use obx_reader::PropertyType;

/// How a column is presented. SQLite only knows integers, reals, text and bytes, so the kind
/// travels in the declared column type and survives any query that returns the column unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Int,
    /// 64-bit integer stored without a sign. SQL sees large values as negative.
    Unsigned,
    Real,
    Bool,
    /// Milliseconds since 1970.
    Date,
    /// Nanoseconds since 1970.
    DateNano,
    Text,
    /// Vectors and lists as JSON text.
    List,
    Bytes,
}

impl Kind {
    pub fn of(property: PropertyType, unsigned: bool) -> Kind {
        use PropertyType::*;
        match property {
            Long if unsigned => Kind::Unsigned,
            Byte | Short | Char | Int | Long | Relation => Kind::Int,
            Bool => Kind::Bool,
            Date => Kind::Date,
            DateNano => Kind::DateNano,
            Float | Double => Kind::Real,
            String => Kind::Text,
            ByteVector | Flex | Unknown(_) => Kind::Bytes,
            _ => Kind::List,
        }
    }

    /// SQLite derives the affinity from the letters INT, TEXT, REAL and BLOB in the name.
    pub(crate) fn declaration(self) -> &'static str {
        match self {
            Kind::Int => "INTEGER",
            Kind::Unsigned => "UNSIGNED_INT",
            Kind::Real => "REAL",
            Kind::Bool => "BOOL_INT",
            Kind::Date => "DATE_INT",
            Kind::DateNano => "DATENANO_INT",
            Kind::Text => "TEXT",
            Kind::List => "LIST_TEXT",
            Kind::Bytes => "BLOB",
        }
    }

    pub fn from_declaration(name: &str) -> Option<Kind> {
        use Kind::*;
        [Int, Unsigned, Real, Bool, Date, DateNano, Text, List, Bytes]
            .into_iter()
            .find(|kind| kind.declaration() == name)
    }

    /// Vectors and bytes cannot be looked up.
    pub(crate) fn is_scalar(self) -> bool {
        !matches!(self, Kind::List | Kind::Bytes)
    }
}
