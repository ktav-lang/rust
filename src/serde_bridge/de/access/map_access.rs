//! `MapAccess` over a `Value::Object`.

use serde::de::{self, DeserializeSeed, MapAccess, Visitor};

use crate::error::{Error, Result};
use crate::value::{ObjectMap, Scalar, Value};

use super::value_deserializer::ValueDeserializer;
use super::KeyDeserializer;

pub(super) struct MapDe {
    iter: indexmap::map::IntoIter<Scalar, Value>,
    next_value: Option<Value>,
}

impl MapDe {
    pub(super) fn visit<'de, V: Visitor<'de>>(obj: ObjectMap, visitor: V) -> Result<V::Value> {
        let mut map = Self {
            iter: obj.into_iter(),
            next_value: None,
        };
        let value = visitor.visit_map(&mut map)?;
        if map.next_value.is_some() || map.iter.len() != 0 {
            return Err(<Error as de::Error>::custom(
                "unexpected trailing object entries",
            ));
        }
        Ok(value)
    }
}

impl<'de> MapAccess<'de> for MapDe {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>> {
        if self.next_value.is_some() {
            return Err(<Error as de::Error>::custom(
                "expected a value before the next key",
            ));
        }
        match self.iter.next() {
            Some((key, value)) => {
                self.next_value = Some(value);
                seed.deserialize(KeyDeserializer::local(key)).map(Some)
            }
            None => Ok(None),
        }
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value> {
        let value = self
            .next_value
            .take()
            .ok_or_else(|| <Error as de::Error>::custom("next_value called without a key"))?;
        seed.deserialize(ValueDeserializer::new(value))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.iter.len())
    }
}
