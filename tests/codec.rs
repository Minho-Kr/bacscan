use bacscan::codec::*;
use bacscan::util::parse_hex;

fn rt(v: Value) -> Vec<u8> {
    let mut out = Vec::new();
    encode_value(&mut out, &v);
    let mut r = Reader::new(&out);
    let back = r.read_value().unwrap();
    assert!(r.is_empty(), "trailing bytes for {:?}", v);
    match (&v, &back) {
        (Value::Real(a), Value::Real(b)) => assert!(a.to_bits() == b.to_bits()),
        (Value::Double(a), Value::Double(b)) => assert!(a.to_bits() == b.to_bits()),
        _ => assert_eq!(v, back),
    }
    out
}

fn hx(s: &str) -> Vec<u8> {
    parse_hex(s).unwrap()
}

#[test]
fn every_application_tag_round_trips_with_spec_bytes() {
    assert_eq!(rt(Value::Null), hx("00"));
    assert_eq!(rt(Value::Bool(false)), hx("10"));
    assert_eq!(rt(Value::Bool(true)), hx("11"));
    assert_eq!(rt(Value::Unsigned(0)), hx("21 00"));
    assert_eq!(rt(Value::Unsigned(72)), hx("21 48"));
    assert_eq!(rt(Value::Unsigned(1476)), hx("22 05 C4"));
    assert_eq!(rt(Value::Unsigned(u64::MAX)).len(), 1 + 1 + 8);
    assert_eq!(rt(Value::Signed(-1)), hx("31 FF"));
    assert_eq!(rt(Value::Signed(72)), hx("31 48"));
    assert_eq!(rt(Value::Signed(-200)), hx("32 FF 38"));
    assert_eq!(rt(Value::Signed(128)), hx("32 00 80"));
    assert_eq!(rt(Value::Signed(i64::MIN)).len(), 1 + 1 + 8);
    assert_eq!(rt(Value::Real(72.0)), hx("44 42 90 00 00"));
    assert_eq!(rt(Value::Double(72.0)), hx("55 08 40 52 00 00 00 00 00 00"));
    assert_eq!(rt(Value::OctetString(vec![0x43, 0x21])), hx("62 43 21"));
    assert_eq!(rt(Value::CharString("AHU-1".into())), hx("75 06 00 41 48 55 2D 31"));
    assert_eq!(rt(Value::BitString(vec![true, false, true, false, false])), hx("82 03 A0"));
    assert_eq!(rt(Value::BitString(vec![])), hx("81 00"));
    assert_eq!(rt(Value::Enumerated(0)), hx("91 00"));
    assert_eq!(rt(Value::Enumerated(62)), hx("91 3E"));
    let date = Date { year: 126, month: 12, day: 18, weekday: 5 };
    assert_eq!(rt(Value::Date(date)), hx("A4 7E 0C 12 05"));
    assert_eq!(Value::Date(date).to_string(), "2026-12-18 (Fri)");
    let time = Time { hour: 17, minute: 35, second: 45, hundredths: 17 };
    assert_eq!(rt(Value::Time(time)), hx("B4 11 23 2D 11"));
    assert_eq!(rt(Value::ObjectId(ObjectId::new(0, 1))), hx("C4 00 00 00 01"));
    assert_eq!(rt(Value::ObjectId(ObjectId::new(8, 1234))), hx("C4 02 00 04 D2"));
}

#[test]
fn long_strings_context_and_constructed_values() {
    // extended length (>253 bytes) uses 0xFE + 2-byte length
    let long = "x".repeat(300);
    let enc = rt(Value::CharString(long));
    assert_eq!(&enc[..4], &[0x75, 0xFE, 0x01, 0x2D]);
    // UCS-2 and ISO 8859-1 character sets decode
    assert_eq!(decode_app(7, &[4, 0x00, 0x41, 0xAC, 0x00]).unwrap(), Value::CharString("A가".into()));
    assert_eq!(decode_app(7, &[5, 0xE9]).unwrap(), Value::CharString("é".into()));
    rt(Value::Context { tag: 3, data: vec![1, 2] });
    rt(Value::Context { tag: 20, data: vec![9] }); // extended tag number
    rt(Value::Constructed { tag: 0, items: vec![Value::Real(1.5), Value::Null, Value::Constructed { tag: 1, items: vec![] }] });
    assert!(Reader::new(&[0x44, 0x00]).read_value().is_err(), "truncated REAL must fail");
}

#[test]
fn who_is_packets_match_spec_bytes() {
    let apdu = Apdu::UnconfirmedRequest { service: SVC_WHO_IS, data: encode_who_is(None) };
    let pkt = build_frame(true, &Npdu::global_broadcast(), &apdu);
    assert_eq!(pkt, hx("81 0B 00 0C 01 20 FF FF 00 FF 10 08"));
    let apdu = Apdu::UnconfirmedRequest { service: SVC_WHO_IS, data: encode_who_is(Some((1, 100))) };
    let pkt = build_frame(true, &Npdu::default(), &apdu);
    assert_eq!(pkt, hx("81 0B 00 0C 01 00 10 08 09 01 19 64"));
    let f = parse_frame(&pkt).unwrap();
    match f.apdu.unwrap() {
        Apdu::UnconfirmedRequest { service: 8, data } => assert_eq!(decode_who_is(&data).unwrap(), Some((1, 100))),
        other => panic!("{:?}", other),
    }
}

#[test]
fn i_am_matches_spec_bytes_and_decodes() {
    let iam = IAm { device: 1234, max_apdu: 1476, segmentation: 3, vendor_id: 15 };
    let apdu = Apdu::UnconfirmedRequest { service: SVC_I_AM, data: iam.encode() };
    let pkt = build_frame(false, &Npdu::default(), &apdu);
    assert_eq!(pkt, hx("81 0A 00 14 01 00 10 00 C4 02 00 04 D2 22 05 C4 91 03 21 0F"));
    // A forwarded I-Am from a BBMD, routed from network 5 MAC 0x07
    let mut body = Vec::new();
    Npdu { src: Some((5, vec![7])), ..Default::default() }.encode(&mut body);
    apdu.encode(&mut body);
    let mut fwd = vec![0x81, 0x04, 0, 0, 192, 168, 1, 20, 0xBA, 0xC0];
    fwd.extend_from_slice(&body);
    let len = fwd.len() as u16;
    fwd[2..4].copy_from_slice(&len.to_be_bytes());
    let f = parse_frame(&fwd).unwrap();
    assert_eq!(f.origin.unwrap().to_string(), "192.168.1.20:47808");
    assert_eq!(f.npdu.src, Some((5, vec![7])));
    match f.apdu.unwrap() {
        Apdu::UnconfirmedRequest { service: 0, data } => assert_eq!(IAm::decode(&data).unwrap(), iam),
        other => panic!("{:?}", other),
    }
}

#[test]
fn read_property_request_and_ack() {
    let req = ReadPropertyRequest { object: ObjectId::new(0, 1), property: 85, index: None };
    let apdu = Apdu::ConfirmedRequest {
        invoke_id: 1,
        service: SVC_READ_PROPERTY,
        max_apdu: 1476,
        segmented_accepted: false,
        segmented: false,
        data: req.encode(),
    };
    let npdu = Npdu { expecting_reply: true, ..Default::default() };
    let pkt = build_frame(false, &npdu, &apdu);
    assert_eq!(pkt, hx("81 0A 00 11 01 04 00 05 01 0C 0C 00 00 00 01 19 55"));
    match parse_frame(&pkt).unwrap().apdu.unwrap() {
        Apdu::ConfirmedRequest { invoke_id: 1, service: 12, max_apdu: 1476, data, .. } => {
            assert_eq!(ReadPropertyRequest::decode(&data).unwrap(), req)
        }
        other => panic!("{:?}", other),
    }
    // ComplexACK: analog-input:1 present-value = 72.3 (example from the standard's style)
    let ack = ReadPropertyAck { object: ObjectId::new(0, 1), property: 85, index: None, values: vec![Value::Real(72.3)] };
    let data = ack.encode();
    assert_eq!(data, hx("0C 00 00 00 01 19 55 3E 44 42 90 99 9A 3F"));
    assert_eq!(ReadPropertyAck::decode(&data).unwrap(), ack);
    let ack = ReadPropertyAck { object: ObjectId::new(8, 5), property: 76, index: Some(0), values: vec![Value::Unsigned(9)] };
    assert_eq!(ReadPropertyAck::decode(&ack.encode()).unwrap(), ack);
}

#[test]
fn npdu_routing_and_error_apdus() {
    let n = Npdu { expecting_reply: true, priority: 2, dest: Some((10, vec![5])), src: Some((20, vec![1, 2, 3, 4, 0xBA, 0xC0])), hop_count: 254, network_msg: None };
    let mut out = Vec::new();
    n.encode(&mut out);
    assert_eq!(&out[..2], &[0x01, 0x2E]);
    let (back, used) = Npdu::decode(&out).unwrap();
    assert_eq!((back, used), (n, out.len()));
    // Error: property / unknown-property
    let e = Apdu::decode(&hx("50 07 0C 91 02 91 20")).unwrap();
    assert_eq!(e, Apdu::Error { invoke_id: 7, service: 12, class: 2, code: 32 });
    let mut out = Vec::new();
    e.encode(&mut out);
    assert_eq!(out, hx("50 07 0C 91 02 91 20"));
    assert_eq!(Apdu::decode(&hx("71 03 04")).unwrap(), Apdu::Abort { invoke_id: 3, server: true, reason: 4 });
    assert_eq!(Apdu::decode(&hx("60 03 09")).unwrap(), Apdu::Reject { invoke_id: 3, reason: 9 });
    assert_eq!(max_apdu_code(1476), 5);
    assert_eq!(max_apdu_code(480), 3);
    assert!(parse_frame(&hx("81 0A 00 20 01 00")).is_err(), "length mismatch must fail");
}
