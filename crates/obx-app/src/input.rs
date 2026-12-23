//! Turns what the user typed into stored values.
use crate::{Error, Result};
use obx_sql::obx_reader::{Property, PropertyType};
use obx_writer::Field;
use serde::de::DeserializeOwned;

/// Whether the type of a property can be edited.
pub fn is_editable(property: &Property) -> bool {
    !matches!(property.kind, PropertyType::Flex | PropertyType::Unknown(_))
}

/// Numbers, dates (milliseconds or nanoseconds) and IDs as digits, lists as JSON, bytes as hex.
pub fn parse(property: &Property, text: Option<&str>) -> Result<Field<'static>> {
    use PropertyType::*;
    if !is_editable(property) {
        return Err(Error::new("This field cannot be edited."));
    }
    let Some(text) = text else { return Ok(Field::Absent) };
    let trimmed = text.trim();

    macro_rules! int {
        ($signed:ty, $unsigned:ty) => {
            if property.is_unsigned() { int!($unsigned) } else { int!($signed) }
        };
        ($type:ty) => {{
            let value = trimmed.parse::<$type>().map_err(|_| {
                let (min, max) = (<$type>::MIN, <$type>::MAX);
                Error::new(format!("Enter a whole number from {min} to {max}."))
            });
            scalar(&value?.to_le_bytes())
        }};
    }
    macro_rules! real {
        ($type:ty) => {{
            let value = trimmed.parse::<$type>().ok().filter(|value| value.is_finite());
            scalar(&value.ok_or_else(|| Error::new("Enter a number."))?.to_le_bytes())
        }};
    }
    macro_rules! list {
        ($type:ty, $example:literal) => {{
            let items: Vec<$type> = items(trimmed, $example)?;
            let bytes = items.iter().flat_map(|item| item.to_le_bytes()).collect::<Vec<_>>();
            Field::Vector(bytes.into(), size_of::<$type>())
        }};
    }

    Ok(match property.kind {
        Bool => match trimmed {
            "true" | "1" => scalar(&[1]),
            "false" | "0" => scalar(&[0]),
            _ => return Err(Error::new("Enter true or false.")),
        },
        Byte => int!(i8, u8),
        Short => int!(i16, u16),
        Char => int!(u16),
        Int => int!(i32, u32),
        Long | Date | DateNano => int!(i64, u64),
        Relation => {
            let id = trimmed.parse::<i64>().ok().filter(|id| *id >= 0);
            let id = id.ok_or_else(|| Error::new("Enter the ID of a record, or 0 for none."))?;
            scalar(&id.to_le_bytes())
        }
        Float => real!(f32),
        Double => real!(f64),
        String => Field::Text(text.as_bytes().to_vec().into()),
        BoolVector => {
            let items: Vec<bool> = items(trimmed, "[true, false]")?;
            Field::Vector(items.into_iter().map(u8::from).collect::<Vec<_>>().into(), 1)
        }
        ShortVector => list!(i16, "[1, 2]"),
        CharVector => list!(u16, "[1, 2]"),
        IntVector => list!(i32, "[1, 2]"),
        LongVector | DateVector | DateNanoVector => list!(i64, "[1, 2]"),
        FloatVector => {
            let field = list!(f32, "[0.5, 2]");
            if let Field::Vector(bytes, _) = &field
                && bytes
                    .chunks_exact(4)
                    .any(|b| !f32::from_le_bytes(b.try_into().expect("4 bytes")).is_finite())
            {
                return Err(list_error("[0.5, 2]"));
            }
            field
        }
        DoubleVector => list!(f64, "[0.5, 2]"),
        StringVector => {
            let items: Vec<std::string::String> = items(trimmed, r#"["a", "b"]"#)?;
            Field::Texts(items.into_iter().map(|item| item.into_bytes().into()).collect())
        }
        ByteVector => Field::Vector(hex(trimmed)?.into(), 1),
        Flex | Unknown(_) => unreachable!("not editable"),
    })
}

fn scalar(bytes: &[u8]) -> Field<'static> {
    Field::Scalar(bytes.to_vec().into())
}

fn items<T: DeserializeOwned>(text: &str, example: &str) -> Result<Vec<T>> {
    let list = serde_json::from_str(text);
    list.map_err(|_| list_error(example))
}

fn list_error(example: &str) -> Error {
    Error::new(format!("Enter a list such as {example}."))
}

fn hex(text: &str) -> Result<Vec<u8>> {
    let digits: Vec<_> = text.chars().filter(|c| !c.is_whitespace()).collect();
    let byte = |pair: &[char]| {
        let [high, low] = pair else { return None };
        Some((high.to_digit(16)? * 16 + low.to_digit(16)?) as u8)
    };
    let bytes = digits.chunks(2).map(byte).collect::<Option<Vec<_>>>();
    bytes.ok_or_else(|| Error::new("Enter bytes as pairs of hexadecimal digits, such as 0a ff."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use obx_sql::obx_reader::{Value, decode};

    /// Stores the text in a record and reads it back.
    fn round_trip(kind: PropertyType, flags: u32, text: &str) -> Result<String> {
        let property = Property { name: "x".into(), kind, flags, slot: 6, target: None };
        let entity = obx_sql::obx_reader::Entity {
            id: 1,
            name: "E".into(),
            flags: 0,
            properties: vec![property.clone()],
        };
        let record = obx_writer::encode(&entity, &[parse(&property, Some(text))?]);
        Ok(match decode(&property, &record)? {
            Value::Int(i) => i.to_string(),
            Value::Real(f) => f.to_string(),
            Value::Text(t) => std::string::String::from_utf8_lossy(t).into_owned(),
            Value::Json(t) => t,
            Value::Blob(b) => format!("{b:?}"),
            Value::Null => "null".into(),
        })
    }

    #[test]
    fn stores_what_was_typed() {
        use PropertyType::*;
        let cases = [
            (Bool, 0, "true", "1"),
            (Byte, 0, "-128", "-128"),
            (Byte, 8192, "255", "255"),
            (Short, 0, " 300 ", "300"),
            (Char, 0, "65535", "65535"),
            (Int, 0, "-2147483648", "-2147483648"),
            (Long, 0, "9007199254740993", "9007199254740993"),
            (Long, 8192, "18446744073709551615", "-1"),
            (Date, 0, "1750000000123", "1750000000123"),
            (Relation, 0, "0", "0"),
            (Float, 0, "0.5", "0.5"),
            (Double, 0, "1e3", "1000"),
            (String, 0, "  Tiếng Việt ", "  Tiếng Việt "),
            (String, 0, "", ""),
            (BoolVector, 0, "[true,false]", "[true,false]"),
            (ShortVector, 0, "[-1, 2]", "[-1,2]"),
            (LongVector, 0, "[]", "[]"),
            (FloatVector, 0, "[1, 0.5]", "[1.0,0.5]"),
            (StringVector, 0, r#"["a", ""]"#, r#"["a",""]"#),
            (ByteVector, 0, "0a FF", "[10, 255]"),
        ];
        for (kind, flags, text, stored) in cases {
            assert_eq!(round_trip(kind, flags, text).unwrap(), stored, "{kind:?} {text}");
        }
    }

    #[test]
    fn refuses_other_input() {
        use PropertyType::*;
        let cases = [
            (Bool, 0, "yes"),
            (Byte, 0, "128"),
            (Byte, 8192, "-1"),
            (Int, 0, "1.5"),
            (Int, 0, ""),
            (Long, 0, "9223372036854775808"),
            (Relation, 0, "-1"),
            (Float, 0, "1e39"),
            (Double, 0, "NaN"),
            (ShortVector, 0, "[40000]"),
            (IntVector, 0, "[1, null]"),
            (FloatVector, 0, "[1e39]"),
            (StringVector, 0, "[1]"),
            (ByteVector, 0, "0a f"),
            (Flex, 0, "00"),
        ];
        for (kind, flags, text) in cases {
            assert!(round_trip(kind, flags, text).is_err(), "{kind:?} {text}");
        }
        let error = round_trip(Byte, 0, "x").unwrap_err();
        assert_eq!(error.message, "Enter a whole number from -128 to 127.");
    }
}
