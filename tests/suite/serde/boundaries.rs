//! Независимая проверка текстового и объектного путей Serde.
use ktav::{de::from_value, from_str, parse, ser::to_value, to_string, Error, ReasonCode, Value};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Debug};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Field<T> {
    value: T,
}

fn document<T: Serialize + DeserializeOwned + PartialEq + Debug>(expected: &T) {
    let tree = to_value(expected).unwrap();
    let text = to_string(expected).unwrap();
    assert_eq!(parse(&text).unwrap(), tree, "{text:?}");
    assert_eq!(&from_value::<T>(tree).unwrap(), expected);
    assert_eq!(&from_str::<T>(&text).unwrap(), expected);
}

fn in_contexts<T: Serialize + DeserializeOwned + PartialEq + Debug + Clone>(value: T) {
    document(&vec![value.clone(), value.clone()]);
    document(&Field { value });
}

fn reject<T: DeserializeOwned>(body: &str) {
    let text = format!("value: {body}");
    let tree = parse(&text).unwrap();
    assert!(
        from_value::<Field<T>>(tree).is_err(),
        "accepted tree {body:?}"
    );
    assert!(
        from_str::<Field<T>>(&text).is_err(),
        "accepted text {body:?}"
    );
}

#[test]
fn integer_limits_are_exact_in_both_directions() {
    macro_rules! limits {
        ($($ty:ty),+) => {$(
            for number in [<$ty>::MIN, 0, <$ty>::MAX] {
                in_contexts(number);
                let decimal = number.to_string();
                let expected = if decimal.parse::<i64>().is_ok() {
                    Value::Integer(decimal.as_str().into())
                } else {
                    Value::String(decimal.as_str().into())
                };
                assert_eq!(to_value(&number).unwrap(), expected);
                assert_eq!(from_value::<$ty>(Value::String(decimal.as_str().into())).unwrap(), number);
            }
            reject::<$ty>(&format!("{}0", <$ty>::MAX));
            reject::<$ty>("1.5");
            reject::<$ty>("not-an-integer");
            reject::<$ty>("false");
        )+};
    }
    limits!(i8, i16, i32, i64, i128, u8, u16, u32, u64, u128);
    reject::<u8>("-1");
    reject::<i8>("-129");
    reject::<u16>("65536");
    reject::<i32>("2147483648");
    reject::<u64>("18446744073709551616");
    reject::<i128>("-170141183460469231731687303715884105729");
    reject::<u128>("340282366920938463463374607431768211456");
}

#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
struct Id(u32);
#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
struct Pair(i16, bool);
#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
struct Empty;
#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
enum Choice {
    Idle,
    Count(u16),
    Point(i16, i16),
    Named { name: String, enabled: bool },
}

#[test]
fn enum_payloads_and_nested_structures() {
    for value in [
        Choice::Idle,
        Choice::Count(65535),
        Choice::Point(-2, 3),
        Choice::Named {
            name: "漢字".into(),
            enabled: true,
        },
    ] {
        in_contexts(value);
    }
    in_contexts(Id(42));
    in_contexts(Pair(-12, false));
    in_contexts(("token".to_owned(), 17u32));
    in_contexts(BTreeMap::from([("a.b".to_owned(), Id(9))]));
    in_contexts(vec![Some(false), None]);
    for bad in [
        "{}",
        "[]",
        "false",
        "Unknown",
        "Count",
        "Point",
        "Named",
        "{Count: 1, Point: 2}",
        "{Count: -1}",
        "{Point: [1]}",
        "{Point: [1, 2, 3]}",
        "{Point: [1, 2], extra: 0}",
        "{Named: {name: ok, enabled: true}, extra: 0}",
        "{Point: {x: 1, y: 2}}",
        "{Named: [ok, true]}",
        "{Named: {enabled: true}}",
    ] {
        reject::<Choice>(bad);
    }
    for body in ["1", "false", "null", "text", "[]", "{}", "[{x: 2}]"] {
        let src = format!("Idle: {body}");
        for result in [
            from_str::<Choice>(&src),
            from_value::<Choice>(parse(&src).unwrap()),
        ] {
            assert!(
                matches!(result, Err(Error::Message(ref message)) if message == "expected unit variant"),
                "{src}: {result:?}"
            );
        }
        reject::<Choice>(&format!("{{Idle: {body}}}"));
        reject::<Vec<Choice>>(&format!("[Idle, {{Idle: {body}}}, Idle]"));
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TypedCases {
    batch: String,
    wrong_pair_size: [String; 2],
    maps: String,
    extra_entries: [String; 2],
    nested: String,
    bad_tuple: String,
    missing_field: String,
}

fn typed_cases() -> Option<TypedCases> {
    crate::regressions::load("typed")
}

#[test]
fn fixed_sequences_consume_only_their_own_closer() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Batch {
        points: Vec<(i16, i16)>,
        empty: [u8; 0],
        tail: bool,
    }
    let Some(cases) = typed_cases() else { return };
    let src = cases.batch.as_str();
    let expected = Batch {
        points: vec![(1, 2), (3, 4)],
        empty: [],
        tail: true,
    };
    assert_eq!(from_str::<Batch>(src).unwrap(), expected);
    assert_eq!(from_value::<Batch>(parse(src).unwrap()).unwrap(), expected);
    for src in cases.wrong_pair_size.iter().map(String::as_str) {
        reject::<(u8, u8)>(src);
        reject::<[u8; 2]>(src);
        reject::<Choice>(&format!("{{Point: {src}}}"));
        assert!(from_str::<(u8, u8)>(src).is_err());
        assert!(from_value::<(u8, u8)>(parse(src).unwrap()).is_err());
    }
}

#[test]
fn nested_fixed_sequences_reject_short_and_long_rows() {
    type Rows = Vec<(String, [u8; 2])>;
    let valid: Rows = vec![("雪".into(), [0, 255]), ("##".into(), [1, 2])];
    document(&valid);
    for invalid in ["[]", "[0]", "[0, 1, 2]", "[0, 256]"] {
        reject::<Rows>(&format!("[[ok, [0, 1]], [bad, {invalid}], [tail, [2, 3]]]"));
    }
}

#[test]
fn fixed_rows_inside_maps_preserve_the_following_field() {
    type Rows = BTreeMap<String, Vec<[u8; 2]>>;
    let rows = Rows::from([
        ("雪".into(), vec![[1, 2], [0, 255]]),
        ("tail".into(), vec![]),
    ]);
    document(&(rows, true));
    for bad in ["[1]", "[1,2,3]", "[1,null]", "[1,-1]"] {
        reject::<(Rows, bool)>(&format!("[{{雪: [[1,2], {bad}], tail: []}}, true]"));
    }
}

#[test]
fn fixed_sequences_reject_extra_items() {
    reject::<Pair>("[1, true, false]");
    reject::<[u8; 0]>("[1]");
}

#[test]
fn scalar_types_and_invalid_coercions() {
    in_contexts('😀');
    in_contexts(true);
    in_contexts(Empty);
    in_contexts(());
    in_contexts(Some(Id(0)));
    in_contexts(None::<Id>);
    in_contexts(-1.25f32);
    in_contexts(2.5f64);
    for s in [
        "true",
        "null",
        "001",
        "1.25",
        "a: b",
        "雪",
        "line one\nline two",
    ] {
        in_contexts(s.to_owned());
    }
    for invalid in ["ab", "1", "null", "[]"] {
        reject::<char>(invalid);
    }
    reject::<bool>("maybe");
    reject::<bool>("1");
    reject::<String>("true");
    reject::<()>("1");
    reject::<Vec<u8>>("{}");
    reject::<BTreeMap<String, i32>>("[]");
    reject::<f32>("bad");
    reject::<f64>("bad");
    for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(to_value(&n).is_err());
        assert!(to_string(&[n]).is_err());
        assert!(to_string(&Field { value: n }).is_err());
    }
}

#[test]
fn typed_map_keys_preserve_full_width_and_reject_invalid_text() {
    macro_rules! keys {
        ($($ty:ty),+) => {$(
            let map = BTreeMap::from([(<$ty>::MIN, true), (<$ty>::MAX, false)]);
            document(&map);
            reject::<BTreeMap<$ty, bool>>("{invalid: true}");
        )+};
    }
    keys!(i8, i16, i32, i64, i128, u8, u16, u32, u64, u128);
    document(&BTreeMap::from([('雪', 1), ('😀', 2)]));
    document(&BTreeMap::from([
        (true, "yes".to_owned()),
        (false, "no".to_owned()),
    ]));
    reject::<BTreeMap<char, bool>>("{ab: true}");
    reject::<BTreeMap<bool, bool>>("{ab: true}");
}

struct Entry<K>(K);
impl<K: Serialize> Serialize for Entry<K> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry(&self.0, &true)?;
        map.end()
    }
}

#[test]
fn composite_keys_are_not_silently_stringified() {
    fn invalid<T: Serialize>(key: T) {
        let entry = Entry(key);
        assert!(to_value(&entry).is_err());
        assert!(to_string(&entry).is_err());
    }
    invalid(Empty);
    invalid(());
    invalid(None::<u8>);
    invalid(Bytes(&[1]));
    invalid(vec![1, 2]);
    invalid((1, 2));
    invalid(Pair(1, true));
    invalid(Field { value: 1 });
    invalid(BTreeMap::from([(1, true)]));
    invalid(Choice::Point(1, 2));
    invalid(Choice::Count(7));
    invalid(Choice::Named {
        name: "x".into(),
        enabled: false,
    });
}

struct Bytes<'a>(&'a [u8]);
impl Serialize for Bytes<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(self.0)
    }
}

#[test]
fn serialized_bytes_are_integer_arrays_even_when_empty() {
    for bytes in [&[][..], &[0, 127, 128, 255][..]] {
        let values = [Bytes(bytes), Bytes(bytes)];
        let expected = vec![bytes.to_vec(), bytes.to_vec()];
        assert_eq!(
            from_str::<Vec<Vec<u8>>>(&to_string(&values).unwrap()).unwrap(),
            expected
        );
        assert_eq!(to_value(&values).unwrap(), to_value(&expected).unwrap());
        let object = Field {
            value: Bytes(bytes),
        };
        let decoded: Field<Vec<u8>> = from_str(&to_string(&object).unwrap()).unwrap();
        assert_eq!(decoded.value, bytes);
        assert!(to_string(&Bytes(bytes)).is_err());
    }
}

#[derive(Debug, PartialEq)]
struct Utf8Bytes<const OWNED: bool>(Vec<u8>);
impl<'de, const OWNED: bool> Deserialize<'de> for Utf8Bytes<OWNED> {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Reader;
        impl serde::de::Visitor<'_> for Reader {
            type Value = Vec<u8>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("UTF-8 bytes")
            }
            fn visit_bytes<E: serde::de::Error>(self, value: &[u8]) -> Result<Vec<u8>, E> {
                Ok(value.to_vec())
            }
        }
        if OWNED {
            de.deserialize_byte_buf(Reader).map(Self)
        } else {
            de.deserialize_bytes(Reader).map(Self)
        }
    }
}

#[test]
fn string_bytes_are_utf8_and_non_strings_are_rejected() {
    fn check<const OWNED: bool>() {
        let src = "value: 你好😀";
        let expected = Field {
            value: Utf8Bytes::<OWNED>("你好😀".as_bytes().to_vec()),
        };
        assert_eq!(from_str::<Field<Utf8Bytes<OWNED>>>(src).unwrap(), expected);
        assert_eq!(
            from_value::<Field<Utf8Bytes<OWNED>>>(parse(src).unwrap()).unwrap(),
            expected
        );
        reject::<Utf8Bytes<OWNED>>("42");
        reject::<Utf8Bytes<OWNED>>("[1, 2]");
    }
    check::<true>();
    check::<false>();
}

#[test]
fn ignored_subtrees_do_not_swallow_following_fields() {
    let text = "before: {a: [true, null, {b: [1, 2]}]}\nflag: false\nvalue: 42\nafter: [[], {}]";
    let tree = parse(text).unwrap();
    let expected = Field { value: 42u32 };
    assert_eq!(from_value::<Field<u32>>(tree.clone()).unwrap(), expected);
    assert_eq!(from_str::<Field<u32>>(text).unwrap(), expected);
    let json = serde_json::json!({"before":{"a":[true,null,{"b":[1,2]}]},"flag":false,"value":42,"after":[[],{}]});
    assert_eq!(from_value::<serde_json::Value>(tree).unwrap(), json);
    assert_eq!(from_str::<serde_json::Value>(text).unwrap(), json);
}

#[test]
fn scalar_roots_fail_with_the_documented_reason() {
    fn scalar<T: Serialize>(v: T) {
        assert!(matches!(
            to_string(&v),
            Err(Error::Unrepresentable(ReasonCode::ScalarRoot))
        ));
    }
    scalar(false);
    scalar(0i8);
    scalar(0i16);
    scalar(0i32);
    scalar(0i64);
    scalar(0u8);
    scalar(0u16);
    scalar(0u32);
    scalar(0u64);
    scalar(i128::MIN);
    scalar(u128::MAX);
    scalar(1.0f32);
    scalar(1.0f64);
    scalar('a');
    scalar("text");
    scalar(None::<bool>);
    scalar(Some(1));
    scalar(());
    scalar(Empty);
    scalar(Id(9));
    scalar(Choice::Idle);
}

// Читает ровно одну запись без завершающего next_key().
#[derive(Debug, PartialEq)]
struct OneEntry<const ANY: bool>(String, u32);

impl<'de, const ANY: bool> Deserialize<'de> for OneEntry<ANY> {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> serde::de::Visitor<'de> for Reader {
            type Value = (String, u32);
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("one entry")
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut map: M,
            ) -> Result<Self::Value, M::Error> {
                map.next_entry()?
                    .ok_or_else(|| serde::de::Error::custom("missing entry"))
            }
        }
        let (key, value) = if ANY {
            de.deserialize_any(Reader)?
        } else {
            de.deserialize_map(Reader)?
        };
        Ok(Self(key, value))
    }
}

#[test]
fn fixed_maps_consume_only_their_own_closer() {
    fn check<const ANY: bool>() {
        type Batch<const MODE: bool> = (OneEntry<MODE>, OneEntry<MODE>, bool);
        reject::<OneEntry<ANY>>("{}");
        reject::<OneEntry<ANY>>("{a: 1, b: 2}");
        let Some(cases) = typed_cases() else { return };
        let src = cases.maps.as_str();
        let expected: Batch<ANY> = (OneEntry("a".into(), 1), OneEntry("b".into(), 2), true);
        assert_eq!(from_str::<Batch<ANY>>(src).unwrap(), expected);
        assert_eq!(
            from_value::<Batch<ANY>>(parse(src).unwrap()).unwrap(),
            expected
        );
        for src in cases.extra_entries.iter().map(String::as_str) {
            for result in [
                from_str::<OneEntry<ANY>>(src),
                from_value::<OneEntry<ANY>>(parse(src).unwrap()),
            ] {
                assert!(
                    matches!(result, Err(Error::Message(ref msg)) if msg == "unexpected trailing object entries"),
                    "{result:?}"
                );
            }
        }
    }
    check::<false>();
    check::<true>();
}

#[test]
fn a_key_without_its_value_is_not_a_complete_map() {
    struct KeyOnly;
    impl<'de> serde::de::Visitor<'de> for KeyOnly {
        type Value = Self;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a key")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<Self, M::Error> {
            let _ = map.next_key::<String>()?;
            Ok(self)
        }
    }
    impl<'de> Deserialize<'de> for KeyOnly {
        fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
            de.deserialize_map(KeyOnly)
        }
    }
    reject::<KeyOnly>("{a: [1, 2]}");
}

struct MapProbe<const MODE: u8>;
impl<'de, const MODE: u8> Deserialize<'de> for MapProbe<MODE> {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_map(Self)
    }
}
impl<'de, const MODE: u8> serde::de::Visitor<'de> for MapProbe<MODE> {
    type Value = Self;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("map")
    }
    fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<Self, M::Error> {
        use serde::de::IgnoredAny;
        match MODE {
            0 => {}
            1 => {
                let _ = map.next_value::<IgnoredAny>()?;
            }
            2 => {
                let _ = map.next_key::<String>()?;
                let _ = map.next_key::<String>()?;
            }
            _ => {
                for remaining in [2, 1] {
                    if let Some(n) = map.size_hint() {
                        assert_eq!(n, remaining);
                    }
                    assert!(map.next_entry::<String, IgnoredAny>()?.is_some());
                }
                if let Some(n) = map.size_hint() {
                    assert_eq!(n, 0);
                }
                assert!(map.next_key::<String>()?.is_none());
                assert!(map.next_key::<String>()?.is_none());
            }
        }
        Ok(self)
    }
}

#[test]
fn map_protocol_and_nested_closers() {
    reject::<MapProbe<0>>("{a: 1}");
    reject::<MapProbe<1>>("{a: 1}");
    reject::<MapProbe<2>>("{a: 1}");
    #[derive(Deserialize)]
    enum Nested {
        Data(MapProbe<3>),
    }
    type Batch = (MapProbe<0>, Nested, bool);
    let Some(cases) = typed_cases() else { return };
    let src = cases.nested.as_str();
    for result in [
        from_str::<Batch>(src),
        from_value::<Batch>(parse(src).unwrap()),
    ] {
        assert!(matches!(
            result,
            Ok((MapProbe, Nested::Data(MapProbe), true))
        ));
    }
}

#[test]
fn raw_numeric_coercions_match_rust_parsing() {
    for token in [
        "+0",
        "-0",
        "0001",
        "+",
        "-",
        "18446744073709551616",
        "-9223372036854775809",
        "1e-45",
        "1e-324",
        "3.4028235e38",
        "1.7976931348623157e308",
        "1e400",
        "１２",
    ] {
        let src = format!("value:: {token}");
        macro_rules! compare {
            ($ty:ty, $convert:expr) => {{
                let expected = token.parse::<$ty>().ok().map($convert);
                for result in [
                    from_str::<Field<$ty>>(&src),
                    from_value::<Field<$ty>>(parse(&src).unwrap()),
                ] {
                    assert_eq!(
                        result.ok().map(|field| field.value).map($convert),
                        expected,
                        "{token} {}",
                        stringify!($ty)
                    );
                }
            }};
        }
        compare!(i64, std::convert::identity);
        compare!(u64, std::convert::identity);
        compare!(f32, f32::to_bits);
        compare!(f64, f64::to_bits);
    }
}

#[test]
fn collect_str_key_failure_never_publishes_a_partial_name() {
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    struct Name(bool);
    impl std::fmt::Display for Name {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("雪.")?;
            if self.0 {
                return Err(std::fmt::Error);
            }
            f.write_str("key")
        }
    }
    impl Serialize for Name {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.collect_str(self)
        }
    }
    let mut map = BTreeMap::from([(Name(false), true)]);
    let tree = to_value(&map).unwrap();
    assert_eq!(tree.as_object().unwrap()["雪.key"], Value::Bool(true));
    assert_eq!(parse(&to_string(&map).unwrap()).unwrap(), tree);
    map.insert(Name(true), false);
    fn check(value: &impl Serialize) {
        for err in [to_value(value).unwrap_err(), to_string(value).unwrap_err()] {
            assert!(
                matches!(err, Error::Message(ref message) if message == "fmt error"),
                "{err:?}"
            );
        }
    }
    check(&map);
    check(&Field { value: vec![map] });
    check(&Name(true));
    check(&Field { value: Name(true) });
    check(&[Name(true)]);
    check(&[Name(false), Name(true)]);
    check(&Field {
        value: vec![Name(true)],
    });
    for value in [vec![Name(false)], vec![Name(false), Name(false)]] {
        assert_eq!(
            parse(&to_string(&value).unwrap()).unwrap(),
            to_value(&value).unwrap()
        );
    }
    let path = std::env::temp_dir().join(format!("ktav-display-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let file = path.join("doc");
    std::fs::write(&file, "original").unwrap();
    assert!(
        matches!(ktav::to_file(&[Name(true)], &file), Err(Error::Message(m)) if m == "fmt error")
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "original");
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(path).unwrap();
}

#[test]
fn serialized_key_collisions_fail_on_both_paths() {
    fn collision(value: impl Serialize) {
        for error in [
            to_value(&value).unwrap_err(),
            to_string(&value).unwrap_err(),
        ] {
            assert!(
                matches!(error, Error::Message(ref msg) if msg == "duplicate serialized key: \"x\""),
                "{error:?}"
            );
        }
    }
    #[derive(Serialize)]
    struct Flat {
        x: u8,
        #[serde(flatten)]
        extra: BTreeMap<String, u8>,
    }
    #[derive(Serialize)]
    struct Fields {
        x: u8,
        #[serde(rename = "x")]
        y: u8,
    }
    #[derive(Serialize)]
    enum Variant {
        Record {
            x: u8,
            #[serde(rename = "x")]
            y: u8,
        },
    }
    collision(Flat {
        x: 1,
        extra: BTreeMap::from([("x".into(), 2)]),
    });
    collision(Fields { x: 1, y: 2 });
    collision(Field {
        value: Variant::Record { x: 1, y: 2 },
    });
    collision(vec![Variant::Record { x: 1, y: 2 }]);
    document(&vec![Field { value: 1 }, Field { value: 2 }]);
}

#[test]
fn serialize_map_requires_unique_names_and_complete_pairs() {
    struct Probe(u8);
    impl Serialize for Probe {
        fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeMap;
            let mut map = ser.serialize_map(None)?;
            match self.0 {
                0 => {
                    map.serialize_entry(&1u8, &true)?;
                    map.serialize_entry("1", &false)?;
                }
                1 => {
                    map.serialize_key("x")?;
                    map.serialize_key("y")?;
                    map.serialize_value(&1)?;
                }
                2 => map.serialize_key("x")?,
                4 => {
                    map.serialize_entry("first", &1)?;
                    map.serialize_entry("second", &2)?;
                    map.serialize_entry("second", &3)?;
                }
                _ => map.serialize_value(&1)?,
            }
            map.end()
        }
    }
    for (mode, expected) in [
        (0, "duplicate serialized key"),
        (1, "serialize_key before previous value"),
        (2, "map ended without a value"),
        (3, "serialize_value"),
        (4, "duplicate serialized key"),
    ] {
        for err in [
            to_string(&Probe(mode)).unwrap_err(),
            to_value(&Probe(mode)).unwrap_err(),
        ] {
            assert!(
                matches!(err, Error::Message(ref reason) if reason.starts_with(expected)),
                "{err:?}"
            );
        }
    }
}

#[test]
fn enum_names_in_root_pair_and_array_positions() {
    use serde::ser::{SerializeStructVariant, SerializeTupleVariant};
    struct Named(&'static str, u8);
    impl Serialize for Named {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            match self.1 {
                0 => s.serialize_unit_variant("E", 0, self.0),
                1 => s.serialize_newtype_variant("E", 1, self.0, &true),
                2 => {
                    let mut v = s.serialize_tuple_variant("E", 2, self.0, 2)?;
                    v.serialize_field(&1)?;
                    v.serialize_field(&2)?;
                    v.end()
                }
                mode => {
                    let (variant, key) = if mode == 3 {
                        (self.0, "field")
                    } else {
                        ("V", self.0)
                    };
                    let mut v = s.serialize_struct_variant("E", 3, variant, 1)?;
                    v.serialize_field(key, &true)?;
                    v.end()
                }
            }
        }
    }
    fn check(v: impl Serialize, empty_path: Option<&[&str]>) {
        let tree = to_value(&v).unwrap();
        let direct = to_string(&v);
        let owned = ktav::render::render(&tree);
        if let Some(expected) = empty_path {
            assert_eq!(
                direct.unwrap_err().reason_code(),
                Some(ReasonCode::EmptyKeyName)
            );
            let err = owned.unwrap_err();
            assert_eq!(err.reason_code(), Some(ReasonCode::EmptyKeyName));
            assert!(
                matches!(&err, Error::UnrepresentableAt { path, .. } if path.as_slice() == expected),
                "{err:?}"
            );
        } else {
            for result in [direct, owned] {
                assert_eq!(parse(&result.unwrap()).unwrap(), tree);
            }
        }
    }
    for name in [
        "V",
        "",
        "a.b",
        "a:b",
        r"a\b",
        "\"V\"",
        "\u{feff}V",
        "雪😀",
        " x ",
        "x\ny",
    ] {
        for mode in 0..=4 {
            let v = Named(name, mode);
            let empty_key = name.is_empty() && mode != 0;
            let path: &[&str] = if mode == 4 {
                &["value", "V", ""]
            } else {
                &["value", ""]
            };
            check(Field { value: &v }, empty_key.then_some(path));
            check([&v], empty_key.then_some(&path[1..]));
            match mode {
                2 => check(&v, empty_key.then_some(&[""])),
                0 => assert!(matches!(
                    to_string(&v),
                    Err(Error::Unrepresentable(ReasonCode::ScalarRoot))
                )),
                _ => assert!(matches!(to_string(&v), Err(Error::Message(_)))),
            }
        }
    }
}

#[test]
fn finite_float_edges_preserve_bits_on_both_paths() {
    macro_rules! edges {
        ($ty:ty) => {
            for value in [
                0.0,
                -0.0,
                <$ty>::from_bits(1),
                -<$ty>::from_bits(1),
                <$ty>::MIN_POSITIVE,
                <$ty>::MIN,
                <$ty>::MAX,
                1e-7,
                1e20,
            ] {
                let src = to_string(&Field { value }).unwrap();
                let tree = parse(&src).unwrap();
                for decoded in [
                    from_str::<Field<$ty>>(&src).unwrap(),
                    from_value::<Field<$ty>>(tree).unwrap(),
                ] {
                    assert_eq!(decoded.value.to_bits(), value.to_bits(), "{src}");
                }
            }
        };
    }
    edges!(f32);
    edges!(f64);
}

impl<const OWNED: bool> Serialize for Utf8Bytes<OWNED> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(&self.0)
    }
}

#[test]
fn specialized_bytes_write_arrays_but_read_utf8_strings() {
    fn check<const OWNED: bool>() {
        for bytes in [vec![], vec![0, 128, 255], "雪😀".as_bytes().to_vec()] {
            let src = Field {
                value: Utf8Bytes::<OWNED>(bytes.clone()),
            };
            let text = to_string(&src).unwrap();
            let tree = to_value(&src).unwrap();
            assert_eq!(parse(&text).unwrap(), tree);
            assert_eq!(from_str::<Field<Vec<u8>>>(&text).unwrap().value, bytes);
            assert_eq!(
                from_value::<Field<Vec<u8>>>(tree.clone()).unwrap().value,
                bytes
            );
            assert!(from_str::<Field<Utf8Bytes<OWNED>>>(&text).is_err());
            assert!(from_value::<Field<Utf8Bytes<OWNED>>>(tree).is_err());
        }
    }
    check::<true>();
    check::<false>();
}

#[test]
fn nested_order_and_marker_strings_round_trip() {
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Ordered {
        z: String,
        a: Vec<String>,
    }
    let Some(strings) = crate::regressions::load::<[String; 8]>("strings") else {
        return;
    };
    for text in strings.iter().map(String::as_str) {
        let item = Ordered {
            z: text.into(),
            a: vec![text.into(), "true".into()],
        };
        let direct = to_string(&item).unwrap();
        let owned = ktav::render::render(&to_value(&item).unwrap()).unwrap();
        for doc in [direct, owned] {
            assert!(doc.starts_with("z:"));
            assert!(doc.contains("\na: ["));
            assert_eq!(from_str::<Ordered>(&doc).unwrap(), item);
        }
        in_contexts(item);
    }
    let cases = typed_cases().unwrap();
    reject::<Vec<(String, bool)>>(&cases.bad_tuple);
    reject::<Vec<Ordered>>(&cases.missing_field);
}

#[test]
fn owned_any_and_numeric_strings_use_lossless_fallbacks() {
    let values = Value::Array(vec![
        Value::Integer(u64::MAX.to_string().into()),
        Value::Integer("18446744073709551616".into()),
        Value::Float("1.25".into()),
        Value::Float("bad".into()),
        Value::String("雪".into()),
    ]);
    let actual = from_value::<serde_json::Value>(values).unwrap();
    assert_eq!(
        actual,
        serde_json::json!([u64::MAX, "18446744073709551616", 1.25, "bad", "雪"])
    );
    assert_eq!(
        from_value::<String>(Value::Float("1.25".into())).unwrap(),
        "1.25"
    );
    for v in [Value::Null, Value::Bool(true), Value::Array(vec![])] {
        assert!(from_value::<String>(v).is_err());
    }
}

#[test]
fn empty_map_and_struct_positions_round_trip() {
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct Empty {}
    in_contexts(BTreeMap::<String, bool>::new());
    document(&vec![Empty {}]);
    document(&Field { value: Empty {} });
    assert!(to_string(&vec!["x\ry"]).is_err());
    assert!(to_string(&vec![f32::INFINITY]).is_err());
}

#[test]
fn file_replacement_preserves_mode_and_refuses_unsafe_targets() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("ktav-library-save-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("данные.ktav");
    let value = Field { value: true };
    assert!(matches!(
        ktav::to_file(&value, dir.join("missing/child")),
        Err(Error::Io(_))
    ));
    fs::write(&path, [0xff, 0x01]).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    }
    ktav::to_file(&value, &path).unwrap();
    let expected = to_string(&value).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    let mode = fs::metadata(&path).unwrap().permissions();
    let mut readonly = mode.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    let refused = ktav::to_file(&Field { value: false }, &path);
    fs::set_permissions(&path, mode).unwrap();
    assert!(matches!(refused, Err(Error::Io(_))));
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::{symlink, PermissionsExt};
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        let alias = dir.join("alias");
        symlink(&path, &alias).unwrap();
        assert!(ktav::to_file(&Field { value: false }, &alias).is_err());
        assert!(alias.is_symlink());
        fs::remove_file(&alias).unwrap();
        fs::hard_link(&path, &alias).unwrap();
        assert!(ktav::to_file(&Field { value: false }, &path).is_err());
        fs::remove_file(alias).unwrap();
        let native = dir.join(std::ffi::OsStr::from_bytes(b"file-\xff"));
        match ktav::to_file(&value, &native) {
            #[cfg(target_os = "macos")]
            Err(Error::Io(e)) if e.raw_os_error() == Some(92) => (),
            result => {
                result.unwrap();
                ktav::to_file(&Field { value: false }, &native).unwrap();
                assert_eq!(
                    ktav::from_file::<Field<bool>, _>(&native).unwrap(),
                    Field { value: false }
                );
                fs::remove_file(native).unwrap();
            }
        }
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn relative_path_survives_serializer_changing_directory() {
    use std::{env, fs, process};
    const CHILD: &str = "KTAV_CWD_TEST_CHILD";
    if env::var_os(CHILD).is_some() {
        struct Move;
        impl Serialize for Move {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                env::set_current_dir("other").unwrap();
                Field { value: true }.serialize(s)
            }
        }
        for name in ["new", "existing"] {
            ktav::to_file(&Move, name).unwrap();
            env::set_current_dir("..").unwrap();
        }
        return;
    }
    let dir = env::temp_dir().join(format!("ktav-cwd-{}", process::id()));
    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("other")).unwrap();
    fs::write(dir.join("existing"), "original").unwrap();
    let status = process::Command::new(env::current_exe().unwrap())
        .current_dir(&dir)
        .env(CHILD, "1")
        .arg("relative_path_survives_serializer_changing_directory")
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read_dir(dir.join("other")).unwrap().count(), 0);
    for name in ["new", "existing"] {
        let file = dir.join(name);
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            to_string(&Field { value: true }).unwrap()
        );
        fs::remove_file(file).unwrap();
    }
    fs::remove_dir(dir.join("other")).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn new_file_respects_reserved_names_and_exhaustion() {
    use std::{fs, process};
    let dir = std::env::temp_dir().join(format!("ktav-reserve-{}", process::id()));
    fs::create_dir(&dir).unwrap();
    let name = |i| dir.join(format!(".ktav-fmt-{}-{i}.tmp", process::id()));
    let value = Field { value: true };
    ktav::to_file(&value, name(0)).unwrap();
    assert_eq!(
        fs::read_to_string(name(0)).unwrap(),
        to_string(&value).unwrap()
    );
    assert!(!name(1).exists());
    for i in 1..64 {
        fs::write(name(i), "occupied").unwrap();
    }
    let target = dir.join("new");
    assert!(
        matches!(ktav::to_file(&value, &target), Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists)
    );
    assert!(!target.exists());
    for i in 1..64 {
        assert_eq!(fs::read_to_string(name(i)).unwrap(), "occupied");
        fs::remove_file(name(i)).unwrap();
    }
    fs::remove_file(name(0)).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn file_round_trip_and_io_envelope() {
    let dir = std::env::temp_dir().join(format!("ktav-file-roundtrip-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("雪.ktav");
    let value = Field {
        value: vec!["first".to_owned(), "雪".to_owned()],
    };
    ktav::to_file(&value, &file).unwrap();
    assert_eq!(
        ktav::from_file::<Field<Vec<String>>, _>(&file).unwrap(),
        value
    );
    let original = std::fs::read(&file).unwrap();
    assert!(ktav::to_file(&vec![f64::INFINITY], &file).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), original);
    let error = ktav::to_file(&value, &dir).unwrap_err();
    assert!(matches!(error, Error::Io(_)));
    let envelope = ktav::ErrorEnvelope::from_error(&error, "");
    let json: serde_json::Value = serde_json::from_str(&envelope.to_json()).unwrap();
    assert_eq!(json["error"], "Io");
    assert!(json["line"].is_null());
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn typed_key_conflicts_and_empty_stripped_data() {
    for body in ["null", "true", "1.25", "[]", "[1, 2]", "word"] {
        for source in [
            format!("a: {body}\na: {{x: 1}}"),
            format!("{{a: {body}, a: {{x: 1}}}}"),
            format!("a: {body}\na.x: 1"),
        ] {
            for err in [
                parse(&source).unwrap_err(),
                ktav::format_str(&source).unwrap_err(),
                from_str::<serde_json::Value>(&source).unwrap_err(),
            ] {
                assert!(
                    matches!(
                        err,
                        Error::Structured(ktav::ErrorKind::KeyPathConflict { .. })
                    ),
                    "{source}: {err}"
                );
            }
        }
    }
    for eol in ["\r", "\n", "\r\n"] {
        let source = format!("value: ({eol}\t\u{3000}{eol})");
        assert_eq!(from_str::<Field<String>>(&source).unwrap().value, "");
        assert_eq!(
            from_value::<Field<String>>(parse(&source).unwrap())
                .unwrap()
                .value,
            ""
        );
    }
}

#[test]
fn control_characters_in_map_keys_round_trip_on_both_writers() {
    for key in [
        "x.\u{7f}",
        "a\u{1f}:b",
        "a\t\\b",
        "x\\\u{3000}y",
        "\u{b}edge\u{c}",
    ] {
        let map = BTreeMap::from([(key.to_owned(), true)]);
        document(&map);
        let canonical = ktav::emit_canonical(&to_value(&map).unwrap()).unwrap();
        assert_eq!(from_str::<BTreeMap<String, bool>>(&canonical).unwrap(), map);
    }
}

#[test]
fn identifiers_and_non_string_enum_inputs_agree() {
    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(field_identifier)]
    enum Identifier {
        First,
        Second,
    }
    for (name, id) in [("First", Identifier::First), ("Second", Identifier::Second)] {
        let src = format!("value: {name}");
        assert_eq!(from_str::<Field<Identifier>>(&src).unwrap().value, id);
        assert_eq!(
            from_value::<Field<Identifier>>(parse(&src).unwrap())
                .unwrap()
                .value,
            id
        );
    }
    for invalid in ["true", "null", "[1]", "2.5"] {
        reject::<Identifier>(invalid);
        reject::<Choice>(invalid);
    }
    for value in [Value::String("no".into()), Value::Float("1.25".into())] {
        assert!(from_value::<Vec<bool>>(value).is_err());
    }
}

#[test]
fn to_file_preserves_concurrent_creation_and_edits_during_serialize() {
    struct Concurrent<'a>(&'a std::path::Path);
    impl Serialize for Concurrent<'_> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            std::fs::write(self.0, "new data").unwrap();
            Field { value: true }.serialize(serializer)
        }
    }
    let dir = std::env::temp_dir().join(format!("ktav-conflict-library-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("input");
    for existing in [false, true] {
        if existing {
            std::fs::write(&path, "old data").unwrap();
        }
        assert!(matches!(
            ktav::to_file(&Concurrent(&path), &path),
            Err(Error::Io(_))
        ));
        assert_eq!(std::fs::read(&path).unwrap(), b"new data");
        std::fs::remove_file(&path).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}
