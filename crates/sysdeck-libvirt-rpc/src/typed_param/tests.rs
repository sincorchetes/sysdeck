use super::*;
use crate::xdr::Writer;

fn list(build: impl FnOnce(&mut Writer)) -> Result<Vec<Param>> {
    let mut out = Writer::new();
    build(&mut out);
    let bytes = out.into_bytes();
    let mut reader = Reader::new(&bytes);
    let params = read_list(&mut reader)?;
    reader.finish()?;
    Ok(params)
}

#[test]
fn each_of_the_seven_types_is_read() {
    let params = list(|w| {
        w.u32(7);
        w.string("a", "int", 16).unwrap().i32(1).i32(-1);
        w.string("a", "uint", 16).unwrap().i32(2).u32(2);
        w.string("a", "llong", 16).unwrap().i32(3).i64(-3);
        w.string("a", "ullong", 16).unwrap().i32(4).u64(4);
        w.string("a", "double", 16)
            .unwrap()
            .i32(5)
            .u64(1.5f64.to_bits());
        w.string("a", "bool", 16).unwrap().i32(6).u32(1);
        w.string("a", "text", 16)
            .unwrap()
            .i32(7)
            .string("t", "hi", 16)
            .unwrap();
    })
    .unwrap();
    let values: Vec<Value> = params.into_iter().map(|p| p.value).collect();
    assert_eq!(
        values,
        [
            Value::Int(-1),
            Value::UInt(2),
            Value::LLong(-3),
            Value::ULLong(4),
            Value::Double(1.5),
            Value::Bool(true),
            Value::Text("hi".into()),
        ]
    );
}

#[test]
fn a_number_is_unsigned_when_it_is_whole_and_not_negative() {
    assert_eq!(Value::UInt(7).unsigned(), Some(7));
    assert_eq!(Value::ULLong(u64::MAX).unsigned(), Some(u64::MAX));
    assert_eq!(Value::Int(8).unsigned(), Some(8));
    assert_eq!(Value::LLong(9).unsigned(), Some(9));
    assert_eq!(Value::Int(-1).unsigned(), None);
    assert_eq!(Value::LLong(-1).unsigned(), None);
    assert_eq!(Value::Double(1.0).unsigned(), None);
    assert_eq!(Value::Bool(true).unsigned(), None);
    assert_eq!(Value::Text("1".into()).unsigned(), None);
}

#[test]
fn an_unknown_type_a_bad_boolean_and_a_long_name_are_errors() {
    let bad = |kind: i32| {
        list(|w| {
            w.u32(1);
            w.string("a", "x", 16).unwrap().i32(kind).u32(0);
        })
    };
    assert_eq!(bad(0), Err(Error::UnknownType(0)));
    assert_eq!(bad(8), Err(Error::UnknownType(8)));
    let boolean = list(|w| {
        w.u32(1);
        w.string("a", "x", 16).unwrap().i32(6).u32(2);
    });
    assert_eq!(boolean, Err(Error::BadBool(2)));
    let long = "n".repeat(MAX_FIELD_BYTES + 1);
    let name = list(|w| {
        w.u32(1);
        w.string("a", &long, 1024).unwrap().i32(2).u32(0);
    });
    assert!(matches!(name, Err(Error::TooLong { max: 256, .. })));
}

#[test]
fn the_count_is_bounded_and_cannot_promise_more_than_the_data_holds() {
    let over = list(|w| {
        w.u32(MAX_PARAMS as u32 + 1);
    });
    assert!(matches!(
        over,
        Err(Error::TooLong {
            what: "parameters",
            max: 4096,
            ..
        })
    ));
    let lying = list(|w| {
        w.u32(3).i32(0);
    });
    assert_eq!(lying, Err(Error::Truncated));
    assert_eq!(
        list(|w| {
            w.u32(0);
        }),
        Ok(vec![])
    );
}

#[test]
fn a_parameter_is_found_by_its_name_and_the_first_one_wins() {
    let params = [
        Param {
            field: "a".into(),
            value: Value::Int(1),
        },
        Param {
            field: "b".into(),
            value: Value::Int(2),
        },
        Param {
            field: "a".into(),
            value: Value::Int(3),
        },
    ];
    assert_eq!(find(&params, "a"), Some(&Value::Int(1)));
    assert_eq!(find(&params, "b"), Some(&Value::Int(2)));
    assert_eq!(find(&params, "c"), None);
}
