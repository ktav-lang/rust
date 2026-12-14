//! Shared typed-map-key deserializer used by BOTH read paths — the owned
//! `Value` tree (`de::from_value`) and the thin event stream (`from_str`).
//!
//! Policy (R15-F1): a key name is converted to a non-string type ONLY when
//! the target type asks for it through a specific `deserialize_*` method;
//! `deserialize_any` and the string methods always yield the original text,
//! so a numeric-looking name into a `String` target stays verbatim.
//!
//! Option keys (R16-F1): `deserialize_option` always yields `visit_some` — a
//! key name always exists (§5), so the literal name `null` stays a string and
//! never becomes `None`; the writer's rejection of `None`/`Some(None)` keys is
//! unchanged.
//!
//! Owned buffers (R16-F3, R17-F1): in the owned branch the adapter owns the
//! key Scalar. `deserialize_string` is an explicit ownership request and
//! always yields `visit_string`; `deserialize_str` moves an existing heap
//! buffer through `visit_string` but hands an inline name over as a
//! `visit_str` slice — no heap round-trip when the target does not need
//! ownership. Numeric methods keep parsing the borrowed slice; the borrowed
//! event branch keeps `visit_borrowed_str` and never lends a locally owned
//! buffer as a long-lived borrow.

use std::str::FromStr;

use serde::de::{self, DeserializeSeed, Deserializer, EnumAccess, VariantAccess, Visitor};

use crate::error::{Error, Result};
use crate::value::Scalar;

#[derive(Clone)]
enum KeyText<'de> {
    /// Event-path key, borrowed straight from the document buffer.
    Borrowed(&'de str),
    /// Owned-tree key; the scalar moves out of the map iteration and is
    /// owned here so its heap buffer can be handed to a String target
    /// (R16-F3) instead of being copied.
    Local(Scalar),
}

pub(crate) struct KeyDeserializer<'de> {
    text: KeyText<'de>,
}

impl<'de> KeyDeserializer<'de> {
    pub(crate) fn borrowed(value: &'de str) -> Self {
        Self {
            text: KeyText::Borrowed(value),
        }
    }

    pub(crate) fn local(value: Scalar) -> Self {
        Self {
            text: KeyText::Local(value),
        }
    }

    fn text(&self) -> &str {
        match &self.text {
            KeyText::Borrowed(s) => s,
            KeyText::Local(s) => s.as_str(),
        }
    }

    fn visit_text<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.text {
            KeyText::Borrowed(s) => visitor.visit_borrowed_str(s),
            KeyText::Local(s) => visitor.visit_str(&s),
        }
    }

    fn parse<T: FromStr>(&self, type_name: &'static str) -> Result<T> {
        let s = self.text();
        s.parse::<T>().map_err(|_| {
            <Error as de::Error>::custom(format!("failed to parse map key '{s}' as {type_name}"))
        })
    }
}

impl<'de> Deserializer<'de> for KeyDeserializer<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.visit_text(visitor)
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.text {
            KeyText::Borrowed(s) => visitor.visit_borrowed_str(s),
            KeyText::Local(s) => {
                if s.is_heap_allocated() {
                    // R16-F3: an existing heap buffer moves into the target
                    // String instead of being copied.
                    visitor.visit_string(s.into_string())
                } else {
                    // R17-F1: an inline name needs no heap round-trip — hand
                    // over a slice so inline-capable targets (compact_str,
                    // FromStr visitors) read it allocation-free; `visit_str`
                    // still copies once when a target truly wants an owned
                    // buffer.
                    visitor.visit_str(&s)
                }
            }
        }
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        match self.text {
            KeyText::Borrowed(s) => visitor.visit_borrowed_str(s),
            // Explicit ownership request (R16-F3): materialize the String
            // even from an inline Scalar.
            KeyText::Local(s) => visitor.visit_string(s.into_string()),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_bool(self.parse("bool")?)
    }

    fn deserialize_i8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_i8(self.parse("i8")?)
    }

    fn deserialize_i16<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_i16(self.parse("i16")?)
    }

    fn deserialize_i32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_i32(self.parse("i32")?)
    }

    fn deserialize_i64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_i64(self.parse("i64")?)
    }

    fn deserialize_i128<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        // Exact 128-bit parse — no 64-bit/f64 hop (would lose range/precision).
        visitor.visit_i128(self.parse("i128")?)
    }

    fn deserialize_u8<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u8(self.parse("u8")?)
    }

    fn deserialize_u16<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u16(self.parse("u16")?)
    }

    fn deserialize_u32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u32(self.parse("u32")?)
    }

    fn deserialize_u64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_u64(self.parse("u64")?)
    }

    fn deserialize_u128<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        // Exact 128-bit parse — no 64-bit/f64 hop (would lose range/precision).
        visitor.visit_u128(self.parse("u128")?)
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_f32(self.parse("f32")?)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_f64(self.parse("f64")?)
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        let s = self.text();
        let mut chars = s.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => visitor.visit_char(c),
            _ => Err(<Error as de::Error>::custom(format!(
                "expected single character map key, got '{s}'"
            ))),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value> {
        visitor.visit_enum(KeyEnum { text: self.text })
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        self.visit_text(visitor)
    }

    // A map key name always exists (§5: Object names are strings, not scalar
    // values), so an Option key is always `Some`: the inner type deserializes
    // from the same name, and a literal name `null` stays the string "null"
    // rather than becoming `None` (R16-F1).
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value> {
        visitor.visit_some(self)
    }

    serde::forward_to_deserialize_any! {
        bytes byte_buf unit unit_struct seq tuple tuple_struct map
        struct ignored_any
    }
}

struct KeyEnum<'de> {
    text: KeyText<'de>,
}

impl<'de> EnumAccess<'de> for KeyEnum<'de> {
    type Error = Error;
    type Variant = KeyUnitVariant;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self::Variant)> {
        let variant = seed.deserialize(KeyDeserializer { text: self.text })?;
        Ok((variant, KeyUnitVariant))
    }
}

/// A bare key name carries no variant payload — mirrors serde's own
/// `UnitOnly` variant access used by its string deserializers.
struct KeyUnitVariant;

impl<'de> VariantAccess<'de> for KeyUnitVariant {
    type Error = Error;

    fn unit_variant(self) -> Result<()> {
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, _seed: T) -> Result<T::Value> {
        Err(<Error as de::Error>::invalid_type(
            de::Unexpected::UnitVariant,
            &"newtype variant",
        ))
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value> {
        Err(<Error as de::Error>::invalid_type(
            de::Unexpected::UnitVariant,
            &"tuple variant",
        ))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value> {
        Err(<Error as de::Error>::invalid_type(
            de::Unexpected::UnitVariant,
            &"struct variant",
        ))
    }
}

#[cfg(test)]
mod key_boundaries {
    use super::*;
    use serde::Deserialize;

    #[test]
    fn floating_keys_and_payload_variants() {
        #[derive(Deserialize, Debug, PartialEq)]
        enum Key {
            Plain,
            Pair(u8, u8),
            Named { n: u8 },
        }
        for make in [KeyDeserializer::borrowed, |key| {
            KeyDeserializer::local(Scalar::from(key))
        }] {
            assert_eq!(
                f32::deserialize(make("-1.25")).unwrap().to_bits(),
                (-1.25f32).to_bits()
            );
            assert_eq!(
                f64::deserialize(make("2.5e2")).unwrap().to_bits(),
                250f64.to_bits()
            );
            assert!(f32::deserialize(make("1_0")).is_err());
            assert!(f64::deserialize(make("雪")).is_err());
            assert_eq!(Key::deserialize(make("Plain")).unwrap(), Key::Plain);
            assert!(Key::deserialize(make("Pair"))
                .unwrap_err()
                .to_string()
                .contains("tuple variant"));
            assert!(Key::deserialize(make("Named"))
                .unwrap_err()
                .to_string()
                .contains("struct variant"));
        }
    }
}
