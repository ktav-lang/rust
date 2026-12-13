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
        "{Named: {enabled: true}}",
    ] {
        reject::<Choice>(bad);
    }
    assert!(from_value::<Choice>(parse("Idle: 1").unwrap()).is_err());
}

#[test]
fn fixed_sequences_consume_only_their_own_closer() {
    #[derive(Debug, PartialEq, Deserialize)]
    struct Batch {
        points: Vec<(i16, i16)>,
        empty: [u8; 0],
        tail: bool,
    }
    let src = "points: [[1, 2], [3, 4]]\nempty: []\ntail: true";
    let expected = Batch {
        points: vec![(1, 2), (3, 4)],
        empty: [],
        tail: true,
    };
    assert_eq!(from_str::<Batch>(src).unwrap(), expected);
    assert_eq!(from_value::<Batch>(parse(src).unwrap()).unwrap(), expected);
    for src in ["[1]", "[1, 2, 3]"] {
        reject::<(u8, u8)>(src);
        reject::<[u8; 2]>(src);
        reject::<Choice>(&format!("{{Point: {src}}}"));
        assert!(from_str::<(u8, u8)>(src).is_err());
        assert!(from_value::<(u8, u8)>(parse(src).unwrap()).is_err());
    }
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
