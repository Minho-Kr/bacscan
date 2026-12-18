//! BACnet/IP wire encoding written from the protocol description (ASHRAE 135):
//! BVLC (Annex J), NPDU (clause 6), APDU (clause 20) and application/context tags.

use anyhow::{anyhow, bail, ensure, Result};
use std::net::{Ipv4Addr, SocketAddrV4};

// ---------------------------------------------------------------- object ids

/// BACnet object identifier: 10-bit type + 22-bit instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectId {
    pub obj_type: u16,
    pub instance: u32,
}

pub const MAX_INSTANCE: u32 = 0x3F_FFFF;

impl ObjectId {
    pub fn new(obj_type: u16, instance: u32) -> Self {
        ObjectId { obj_type, instance }
    }
    pub fn to_u32(self) -> u32 {
        ((self.obj_type as u32 & 0x3FF) << 22) | (self.instance & MAX_INSTANCE)
    }
    pub fn from_u32(v: u32) -> Self {
        ObjectId { obj_type: (v >> 22) as u16, instance: v & MAX_INSTANCE }
    }
}

impl std::fmt::Display for ObjectId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", crate::names::object_type_name(self.obj_type), self.instance)
    }
}

/// BACnet Date. 255 in any field means "unspecified". `year` is years since 1900.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: u8,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
}

/// BACnet Time. 255 in any field means "unspecified".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub hundredths: u8,
}

/// A decoded BACnet value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Unsigned(u64),
    Signed(i64),
    Real(f32),
    Double(f64),
    OctetString(Vec<u8>),
    CharString(String),
    BitString(Vec<bool>),
    Enumerated(u64),
    Date(Date),
    Time(Time),
    ObjectId(ObjectId),
    /// Context-tagged primitive we do not interpret (tag number, raw bytes).
    Context { tag: u8, data: Vec<u8> },
    /// Constructed value between an opening and closing tag.
    Constructed { tag: u8, items: Vec<Value> },
}

impl Value {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Unsigned(v) | Value::Enumerated(v) => Some(*v as f64),
            Value::Signed(v) => Some(*v as f64),
            Value::Real(v) => Some(*v as f64),
            Value::Double(v) => Some(*v),
            Value::Bool(b) => Some(*b as u8 as f64),
            _ => None,
        }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Value::Unsigned(v) | Value::Enumerated(v) => Some(*v),
            _ => None,
        }
    }
}

const DOW: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

fn field(v: u8, width: usize) -> String {
    if v == 255 {
        "*".repeat(width.min(2))
    } else {
        format!("{:0width$}", v, width = width)
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Null => write!(f, "null"),
            Value::Bool(b) => write!(f, "{}", b),
            Value::Unsigned(v) | Value::Enumerated(v) => write!(f, "{}", v),
            Value::Signed(v) => write!(f, "{}", v),
            Value::Real(v) => write!(f, "{}", crate::util::fmt_float(*v as f64, true)),
            Value::Double(v) => write!(f, "{}", crate::util::fmt_float(*v, false)),
            Value::OctetString(b) => write!(f, "0x{}", crate::util::hex(b)),
            Value::CharString(s) => write!(f, "{}", s),
            Value::BitString(bits) => {
                let s: String = bits.iter().map(|b| if *b { '1' } else { '0' }).collect();
                write!(f, "{{{}}}", s)
            }
            Value::Date(d) => {
                let y = if d.year == 255 { "****".to_string() } else { (1900 + d.year as u32).to_string() };
                write!(f, "{}-{}-{}", y, field(d.month, 2), field(d.day, 2))?;
                if (1..=7).contains(&d.weekday) {
                    write!(f, " ({})", DOW[d.weekday as usize - 1])?;
                }
                Ok(())
            }
            Value::Time(t) => write!(
                f,
                "{}:{}:{}.{}",
                field(t.hour, 2),
                field(t.minute, 2),
                field(t.second, 2),
                field(t.hundredths, 2)
            ),
            Value::ObjectId(o) => write!(f, "{}", o),
            Value::Context { tag, data } => write!(f, "[{}]0x{}", tag, crate::util::hex(data)),
            Value::Constructed { tag, items } => {
                write!(f, "[{}]{{", tag)?;
                for (i, it) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", it)?;
                }
                write!(f, "}}")
            }
        }
    }
}

// ---------------------------------------------------------------- tag encoding

pub const TAG_NULL: u8 = 0;
pub const TAG_BOOL: u8 = 1;
pub const TAG_UNSIGNED: u8 = 2;
pub const TAG_SIGNED: u8 = 3;
pub const TAG_REAL: u8 = 4;
pub const TAG_DOUBLE: u8 = 5;
pub const TAG_OCTET: u8 = 6;
pub const TAG_CHARSTR: u8 = 7;
pub const TAG_BITSTR: u8 = 8;
pub const TAG_ENUM: u8 = 9;
pub const TAG_DATE: u8 = 10;
pub const TAG_TIME: u8 = 11;
pub const TAG_OBJID: u8 = 12;

fn push_tag_head(out: &mut Vec<u8>, num: u8, context: bool, lvt: u8) {
    let class = if context { 0x08 } else { 0 };
    if num >= 15 {
        out.push(0xF0 | class | lvt);
        out.push(num);
    } else {
        out.push((num << 4) | class | lvt);
    }
}

/// Write a tag header with a length/value/type field (lengths >4 use the extended form).
pub fn write_tag(out: &mut Vec<u8>, num: u8, context: bool, len: u32) {
    if len <= 4 {
        push_tag_head(out, num, context, len as u8);
    } else {
        push_tag_head(out, num, context, 5);
        if len < 254 {
            out.push(len as u8);
        } else if len <= 0xFFFF {
            out.push(254);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            out.push(255);
            out.extend_from_slice(&len.to_be_bytes());
        }
    }
}

pub fn write_open(out: &mut Vec<u8>, num: u8) {
    push_tag_head(out, num, true, 6);
}

pub fn write_close(out: &mut Vec<u8>, num: u8) {
    push_tag_head(out, num, true, 7);
}

/// Minimal big-endian bytes of an unsigned integer (at least one byte).
pub fn uint_bytes(v: u64) -> Vec<u8> {
    let b = v.to_be_bytes();
    let skip = b.iter().take(7).take_while(|x| **x == 0).count();
    b[skip..].to_vec()
}

/// Minimal two's-complement big-endian bytes of a signed integer.
pub fn sint_bytes(v: i64) -> Vec<u8> {
    let b = v.to_be_bytes();
    let mut i = 0;
    while i < 7 {
        let (cur, next) = (b[i], b[i + 1]);
        if (cur == 0 && next & 0x80 == 0) || (cur == 0xFF && next & 0x80 != 0) {
            i += 1;
        } else {
            break;
        }
    }
    b[i..].to_vec()
}

fn put(out: &mut Vec<u8>, num: u8, context: bool, data: &[u8]) {
    write_tag(out, num, context, data.len() as u32);
    out.extend_from_slice(data);
}

/// Encode a value with application tags (context/constructed values keep their tags).
pub fn encode_value(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Null => write_tag(out, TAG_NULL, false, 0),
        Value::Bool(b) => write_tag(out, TAG_BOOL, false, *b as u32),
        Value::Unsigned(n) => put(out, TAG_UNSIGNED, false, &uint_bytes(*n)),
        Value::Signed(n) => put(out, TAG_SIGNED, false, &sint_bytes(*n)),
        Value::Real(x) => put(out, TAG_REAL, false, &x.to_be_bytes()),
        Value::Double(x) => put(out, TAG_DOUBLE, false, &x.to_be_bytes()),
        Value::OctetString(b) => put(out, TAG_OCTET, false, b),
        Value::CharString(s) => {
            let mut d = vec![0u8]; // character set 0 = ISO 10646 UTF-8
            d.extend_from_slice(s.as_bytes());
            put(out, TAG_CHARSTR, false, &d)
        }
        Value::BitString(bits) => {
            let nbytes = bits.len().div_ceil(8);
            let mut d = vec![(nbytes * 8 - bits.len()) as u8];
            d.resize(nbytes + 1, 0);
            for (i, b) in bits.iter().enumerate() {
                if *b {
                    d[1 + i / 8] |= 0x80 >> (i % 8);
                }
            }
            put(out, TAG_BITSTR, false, &d)
        }
        Value::Enumerated(n) => put(out, TAG_ENUM, false, &uint_bytes(*n)),
        Value::Date(d) => put(out, TAG_DATE, false, &[d.year, d.month, d.day, d.weekday]),
        Value::Time(t) => put(out, TAG_TIME, false, &[t.hour, t.minute, t.second, t.hundredths]),
        Value::ObjectId(o) => put(out, TAG_OBJID, false, &o.to_u32().to_be_bytes()),
        Value::Context { tag, data } => put(out, *tag, true, data),
        Value::Constructed { tag, items } => {
            write_open(out, *tag);
            for it in items {
                encode_value(out, it);
            }
            write_close(out, *tag);
        }
    }
}

pub fn ctx_unsigned(out: &mut Vec<u8>, tag: u8, v: u64) {
    put(out, tag, true, &uint_bytes(v));
}

pub fn ctx_objid(out: &mut Vec<u8>, tag: u8, o: ObjectId) {
    put(out, tag, true, &o.to_u32().to_be_bytes());
}

fn be_uint(data: &[u8]) -> Result<u64> {
    ensure!(!data.is_empty() && data.len() <= 8, "bad unsigned length {}", data.len());
    Ok(data.iter().fold(0u64, |a, b| (a << 8) | *b as u64))
}

fn be_sint(data: &[u8]) -> Result<i64> {
    ensure!(!data.is_empty() && data.len() <= 8, "bad signed length {}", data.len());
    let neg = data[0] & 0x80 != 0;
    let mut v: i64 = if neg { -1 } else { 0 };
    for b in data {
        v = (v << 8) | *b as i64;
    }
    Ok(v)
}

fn decode_charstring(data: &[u8]) -> Result<String> {
    ensure!(!data.is_empty(), "empty character string");
    let body = &data[1..];
    Ok(match data[0] {
        0 => String::from_utf8_lossy(body).into_owned(),
        4 => {
            // UCS-2 big endian
            let units: Vec<u16> = body.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        5 => body.iter().map(|b| *b as char).collect(), // ISO 8859-1
        cs => format!("(charset {}) {}", cs, String::from_utf8_lossy(body)),
    })
}

/// Decode the content of an application-tagged primitive.
pub fn decode_app(tag: u8, data: &[u8]) -> Result<Value> {
    let fixed = |n: usize| -> Result<()> {
        ensure!(data.len() == n, "tag {} expects {} bytes, got {}", tag, n, data.len());
        Ok(())
    };
    Ok(match tag {
        TAG_NULL => Value::Null,
        TAG_UNSIGNED => Value::Unsigned(be_uint(data)?),
        TAG_SIGNED => Value::Signed(be_sint(data)?),
        TAG_REAL => {
            fixed(4)?;
            Value::Real(f32::from_be_bytes([data[0], data[1], data[2], data[3]]))
        }
        TAG_DOUBLE => {
            fixed(8)?;
            let mut b = [0u8; 8];
            b.copy_from_slice(data);
            Value::Double(f64::from_be_bytes(b))
        }
        TAG_OCTET => Value::OctetString(data.to_vec()),
        TAG_CHARSTR => Value::CharString(decode_charstring(data)?),
        TAG_BITSTR => {
            ensure!(!data.is_empty(), "empty bit string");
            let unused = data[0] as usize;
            let total = (data.len() - 1) * 8;
            ensure!(unused <= 7 && unused <= total, "bad bit string");
            Value::BitString((0..total - unused).map(|i| data[1 + i / 8] & (0x80 >> (i % 8)) != 0).collect())
        }
        TAG_ENUM => Value::Enumerated(be_uint(data)?),
        TAG_DATE => {
            fixed(4)?;
            Value::Date(Date { year: data[0], month: data[1], day: data[2], weekday: data[3] })
        }
        TAG_TIME => {
            fixed(4)?;
            Value::Time(Time { hour: data[0], minute: data[1], second: data[2], hundredths: data[3] })
        }
        TAG_OBJID => {
            fixed(4)?;
            Value::ObjectId(ObjectId::from_u32(u32::from_be_bytes([data[0], data[1], data[2], data[3]])))
        }
        t => bail!("reserved application tag {}", t),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    Len(u32),
    Open,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tag {
    pub num: u8,
    pub context: bool,
    pub kind: TagKind,
}

/// Cursor over tagged BACnet data.
#[derive(Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }
    pub fn is_empty(&self) -> bool {
        self.pos >= self.buf.len()
    }
    fn byte(&mut self) -> Result<u8> {
        let b = *self.buf.get(self.pos).ok_or_else(|| anyhow!("truncated data"))?;
        self.pos += 1;
        Ok(b)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(self.pos + n <= self.buf.len(), "truncated data");
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    pub fn peek_tag(&self) -> Result<Tag> {
        self.clone().read_tag()
    }
    pub fn read_tag(&mut self) -> Result<Tag> {
        let first = self.byte()?;
        let context = first & 0x08 != 0;
        let mut num = first >> 4;
        if num == 15 {
            num = self.byte()?;
        }
        let lvt = first & 7;
        let kind = match lvt {
            0..=4 => TagKind::Len(lvt as u32),
            5 => {
                let b = self.byte()?;
                TagKind::Len(match b {
                    254 => u16::from_be_bytes([self.byte()?, self.byte()?]) as u32,
                    255 => {
                        let d = self.take(4)?;
                        u32::from_be_bytes([d[0], d[1], d[2], d[3]])
                    }
                    n => n as u32,
                })
            }
            6 if context => TagKind::Open,
            7 if context => TagKind::Close,
            _ => bail!("invalid application tag header 0x{:02X}", first),
        };
        Ok(Tag { num, context, kind })
    }

    /// Read one value of any kind (application, context primitive or constructed).
    pub fn read_value(&mut self) -> Result<Value> {
        let tag = self.read_tag()?;
        match tag.kind {
            TagKind::Open => {
                let mut items = Vec::new();
                loop {
                    let t = self.peek_tag()?;
                    if t.kind == TagKind::Close {
                        ensure!(t.num == tag.num, "mismatched closing tag {} for {}", t.num, tag.num);
                        self.read_tag()?;
                        break;
                    }
                    items.push(self.read_value()?);
                }
                Ok(Value::Constructed { tag: tag.num, items })
            }
            TagKind::Close => bail!("unexpected closing tag {}", tag.num),
            TagKind::Len(len) => {
                if !tag.context && tag.num == TAG_BOOL {
                    return Ok(Value::Bool(len != 0));
                }
                let data = self.take(len as usize)?;
                if tag.context {
                    Ok(Value::Context { tag: tag.num, data: data.to_vec() })
                } else {
                    decode_app(tag.num, data)
                }
            }
        }
    }

    fn ctx_data(&mut self, num: u8) -> Result<&'a [u8]> {
        let t = self.read_tag()?;
        match t.kind {
            TagKind::Len(len) if t.context && t.num == num => self.take(len as usize),
            _ => bail!("expected context tag {}, found {:?}", num, t),
        }
    }
    pub fn ctx_unsigned(&mut self, num: u8) -> Result<u64> {
        be_uint(self.ctx_data(num)?)
    }
    pub fn ctx_objid(&mut self, num: u8) -> Result<ObjectId> {
        let d = self.ctx_data(num)?;
        ensure!(d.len() == 4, "object id must be 4 bytes");
        Ok(ObjectId::from_u32(u32::from_be_bytes([d[0], d[1], d[2], d[3]])))
    }
    /// True if the next tag is the given context tag (primitive or opening).
    pub fn next_is_ctx(&self, num: u8) -> bool {
        matches!(self.peek_tag(), Ok(t) if t.context && t.num == num && t.kind != TagKind::Close)
    }
    pub fn expect_open(&mut self, num: u8) -> Result<()> {
        let t = self.read_tag()?;
        ensure!(t.context && t.num == num && t.kind == TagKind::Open, "expected opening tag {}", num);
        Ok(())
    }
}

// ---------------------------------------------------------------- BVLC

pub const BVLC_TYPE: u8 = 0x81;
pub const BVLC_FORWARDED: u8 = 0x04;
pub const BVLC_UNICAST: u8 = 0x0A;
pub const BVLC_BROADCAST: u8 = 0x0B;

pub fn encode_bvlc(function: u8, payload: &[u8]) -> Vec<u8> {
    let len = (payload.len() + 4) as u16;
    let mut out = vec![BVLC_TYPE, function];
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// Returns (function, originating address for Forwarded-NPDU, NPDU bytes).
pub fn decode_bvlc(buf: &[u8]) -> Result<(u8, Option<SocketAddrV4>, &[u8])> {
    ensure!(buf.len() >= 4 && buf[0] == BVLC_TYPE, "not a BACnet/IP (BVLC) packet");
    let len = u16::from_be_bytes([buf[2], buf[3]]) as usize;
    ensure!(len >= 4 && len <= buf.len(), "BVLC length {} does not match packet {}", len, buf.len());
    let func = buf[1];
    let body = &buf[4..len];
    if func == BVLC_FORWARDED {
        ensure!(body.len() >= 6, "short Forwarded-NPDU");
        let ip = Ipv4Addr::new(body[0], body[1], body[2], body[3]);
        let port = u16::from_be_bytes([body[4], body[5]]);
        return Ok((func, Some(SocketAddrV4::new(ip, port)), &body[6..]));
    }
    Ok((func, None, body))
}

// ---------------------------------------------------------------- NPDU

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Npdu {
    pub expecting_reply: bool,
    pub priority: u8,
    /// Destination network and MAC (empty MAC = broadcast on that network).
    pub dest: Option<(u16, Vec<u8>)>,
    /// Source network and MAC (set by routers).
    pub src: Option<(u16, Vec<u8>)>,
    pub hop_count: u8,
    /// Network-layer message type, if this is not an APDU.
    pub network_msg: Option<u8>,
}

impl Npdu {
    pub fn global_broadcast() -> Self {
        Npdu { dest: Some((0xFFFF, vec![])), hop_count: 255, ..Default::default() }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(1);
        let mut ctl = self.priority & 3;
        if self.network_msg.is_some() {
            ctl |= 0x80;
        }
        if self.dest.is_some() {
            ctl |= 0x20;
        }
        if self.src.is_some() {
            ctl |= 0x08;
        }
        if self.expecting_reply {
            ctl |= 0x04;
        }
        out.push(ctl);
        for (net, mac) in [&self.dest, &self.src].into_iter().flatten() {
            out.extend_from_slice(&net.to_be_bytes());
            out.push(mac.len() as u8);
            out.extend_from_slice(mac);
        }
        if self.dest.is_some() {
            out.push(self.hop_count);
        }
        if let Some(t) = self.network_msg {
            out.push(t);
        }
    }

    /// Decode an NPDU header; returns the header and the number of bytes used.
    pub fn decode(buf: &[u8]) -> Result<(Npdu, usize)> {
        ensure!(buf.len() >= 2, "short NPDU");
        ensure!(buf[0] == 1, "unsupported NPDU version {}", buf[0]);
        let ctl = buf[1];
        let mut pos = 2;
        let addr = |pos: &mut usize| -> Result<(u16, Vec<u8>)> {
            ensure!(buf.len() >= *pos + 3, "short NPDU address");
            let net = u16::from_be_bytes([buf[*pos], buf[*pos + 1]]);
            let len = buf[*pos + 2] as usize;
            *pos += 3;
            ensure!(buf.len() >= *pos + len, "short NPDU address");
            let mac = buf[*pos..*pos + len].to_vec();
            *pos += len;
            Ok((net, mac))
        };
        let mut n = Npdu { expecting_reply: ctl & 0x04 != 0, priority: ctl & 3, ..Default::default() };
        if ctl & 0x20 != 0 {
            n.dest = Some(addr(&mut pos)?);
        }
        if ctl & 0x08 != 0 {
            n.src = Some(addr(&mut pos)?);
        }
        if n.dest.is_some() {
            n.hop_count = *buf.get(pos).ok_or_else(|| anyhow!("short NPDU"))?;
            pos += 1;
        }
        if ctl & 0x80 != 0 {
            let t = *buf.get(pos).ok_or_else(|| anyhow!("short NPDU"))?;
            pos += 1;
            if t >= 0x80 {
                pos += 2; // vendor id
            }
            n.network_msg = Some(t);
        }
        ensure!(pos <= buf.len(), "short NPDU");
        Ok((n, pos))
    }
}

// ---------------------------------------------------------------- APDU

pub const SVC_I_AM: u8 = 0;
pub const SVC_WHO_IS: u8 = 8;
pub const SVC_READ_PROPERTY: u8 = 12;

#[derive(Debug, Clone, PartialEq)]
pub enum Apdu {
    ConfirmedRequest { invoke_id: u8, service: u8, max_apdu: u32, segmented_accepted: bool, segmented: bool, data: Vec<u8> },
    UnconfirmedRequest { service: u8, data: Vec<u8> },
    SimpleAck { invoke_id: u8, service: u8 },
    ComplexAck { invoke_id: u8, service: u8, segmented: bool, data: Vec<u8> },
    Error { invoke_id: u8, service: u8, class: u32, code: u32 },
    Reject { invoke_id: u8, reason: u8 },
    Abort { invoke_id: u8, server: bool, reason: u8 },
    Other { pdu_type: u8 },
}

const MAX_APDU_TABLE: [u32; 6] = [50, 128, 206, 480, 1024, 1476];

pub fn max_apdu_code(len: u32) -> u8 {
    MAX_APDU_TABLE.iter().rposition(|v| *v <= len).unwrap_or(0) as u8
}

pub fn max_apdu_from_code(code: u8) -> u32 {
    MAX_APDU_TABLE.get(code as usize).copied().unwrap_or(50)
}

impl Apdu {
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Apdu::ConfirmedRequest { invoke_id, service, max_apdu, segmented_accepted, data, .. } => {
                out.push(if *segmented_accepted { 0x02 } else { 0x00 });
                out.push(max_apdu_code(*max_apdu));
                out.extend_from_slice(&[*invoke_id, *service]);
                out.extend_from_slice(data);
            }
            Apdu::UnconfirmedRequest { service, data } => {
                out.extend_from_slice(&[0x10, *service]);
                out.extend_from_slice(data);
            }
            Apdu::SimpleAck { invoke_id, service } => out.extend_from_slice(&[0x20, *invoke_id, *service]),
            Apdu::ComplexAck { invoke_id, service, data, .. } => {
                out.extend_from_slice(&[0x30, *invoke_id, *service]);
                out.extend_from_slice(data);
            }
            Apdu::Error { invoke_id, service, class, code } => {
                out.extend_from_slice(&[0x50, *invoke_id, *service]);
                encode_value(out, &Value::Enumerated(*class as u64));
                encode_value(out, &Value::Enumerated(*code as u64));
            }
            Apdu::Reject { invoke_id, reason } => out.extend_from_slice(&[0x60, *invoke_id, *reason]),
            Apdu::Abort { invoke_id, server, reason } => out.extend_from_slice(&[0x70 | *server as u8, *invoke_id, *reason]),
            Apdu::Other { pdu_type } => out.push(pdu_type << 4),
        }
    }

    pub fn decode(buf: &[u8]) -> Result<Apdu> {
        ensure!(!buf.is_empty(), "empty APDU");
        let b0 = buf[0];
        let need = |n: usize| -> Result<()> {
            ensure!(buf.len() >= n, "short APDU");
            Ok(())
        };
        Ok(match b0 >> 4 {
            0 => {
                need(4)?;
                let segmented = b0 & 0x08 != 0;
                let start = if segmented { 6 } else { 4 };
                need(start)?;
                Apdu::ConfirmedRequest {
                    invoke_id: buf[2],
                    service: buf[start - 1],
                    max_apdu: max_apdu_from_code(buf[1] & 0x0F),
                    segmented_accepted: b0 & 0x02 != 0,
                    segmented,
                    data: buf[start..].to_vec(),
                }
            }
            1 => {
                need(2)?;
                Apdu::UnconfirmedRequest { service: buf[1], data: buf[2..].to_vec() }
            }
            2 => {
                need(3)?;
                Apdu::SimpleAck { invoke_id: buf[1], service: buf[2] }
            }
            3 => {
                let segmented = b0 & 0x08 != 0;
                let start = if segmented { 5 } else { 3 };
                need(start)?;
                Apdu::ComplexAck { invoke_id: buf[1], service: buf[start - 1], segmented, data: buf[start..].to_vec() }
            }
            5 => {
                need(3)?;
                let mut r = Reader::new(&buf[3..]);
                if matches!(r.peek_tag(), Ok(t) if t.kind == TagKind::Open) {
                    r.read_tag()?;
                }
                let class = r.read_value()?.as_u64().ok_or_else(|| anyhow!("bad error class"))? as u32;
                let code = r.read_value()?.as_u64().ok_or_else(|| anyhow!("bad error code"))? as u32;
                Apdu::Error { invoke_id: buf[1], service: buf[2], class, code }
            }
            6 => {
                need(3)?;
                Apdu::Reject { invoke_id: buf[1], reason: buf[2] }
            }
            7 => {
                need(3)?;
                Apdu::Abort { invoke_id: buf[1], server: b0 & 1 != 0, reason: buf[2] }
            }
            t => Apdu::Other { pdu_type: t },
        })
    }
}

// ---------------------------------------------------------------- frames

/// Build a complete BACnet/IP packet.
pub fn build_frame(broadcast: bool, npdu: &Npdu, apdu: &Apdu) -> Vec<u8> {
    let mut body = Vec::new();
    npdu.encode(&mut body);
    apdu.encode(&mut body);
    encode_bvlc(if broadcast { BVLC_BROADCAST } else { BVLC_UNICAST }, &body)
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub bvlc_function: u8,
    pub origin: Option<SocketAddrV4>,
    pub npdu: Npdu,
    pub apdu: Option<Apdu>,
}

pub fn parse_frame(buf: &[u8]) -> Result<Frame> {
    let (bvlc_function, origin, body) = decode_bvlc(buf)?;
    ensure!(
        matches!(bvlc_function, BVLC_FORWARDED | BVLC_UNICAST | BVLC_BROADCAST),
        "BVLC function 0x{:02X} carries no NPDU",
        bvlc_function
    );
    let (npdu, used) = Npdu::decode(body)?;
    let apdu = if npdu.network_msg.is_some() { None } else { Some(Apdu::decode(&body[used..])?) };
    Ok(Frame { bvlc_function, origin, npdu, apdu })
}

// ---------------------------------------------------------------- services

pub fn encode_who_is(range: Option<(u32, u32)>) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some((lo, hi)) = range {
        ctx_unsigned(&mut out, 0, lo as u64);
        ctx_unsigned(&mut out, 1, hi as u64);
    }
    out
}

pub fn decode_who_is(data: &[u8]) -> Result<Option<(u32, u32)>> {
    if data.is_empty() {
        return Ok(None);
    }
    let mut r = Reader::new(data);
    let lo = r.ctx_unsigned(0)? as u32;
    let hi = r.ctx_unsigned(1)? as u32;
    Ok(Some((lo, hi)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IAm {
    pub device: u32,
    pub max_apdu: u32,
    pub segmentation: u32,
    pub vendor_id: u32,
}

impl IAm {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        encode_value(&mut out, &Value::ObjectId(ObjectId::new(crate::names::OBJ_DEVICE, self.device)));
        encode_value(&mut out, &Value::Unsigned(self.max_apdu as u64));
        encode_value(&mut out, &Value::Enumerated(self.segmentation as u64));
        encode_value(&mut out, &Value::Unsigned(self.vendor_id as u64));
        out
    }
    pub fn decode(data: &[u8]) -> Result<IAm> {
        let mut r = Reader::new(data);
        let dev = match r.read_value()? {
            Value::ObjectId(o) if o.obj_type == crate::names::OBJ_DEVICE => o.instance,
            v => bail!("I-Am: expected device object id, got {}", v),
        };
        let mut num = |what: &str| -> Result<u32> {
            r.read_value()?.as_u64().map(|v| v as u32).ok_or_else(|| anyhow!("I-Am: bad {}", what))
        };
        Ok(IAm { device: dev, max_apdu: num("max APDU")?, segmentation: num("segmentation")?, vendor_id: num("vendor id")? })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPropertyRequest {
    pub object: ObjectId,
    pub property: u32,
    pub index: Option<u32>,
}

impl ReadPropertyRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        ctx_objid(&mut out, 0, self.object);
        ctx_unsigned(&mut out, 1, self.property as u64);
        if let Some(i) = self.index {
            ctx_unsigned(&mut out, 2, i as u64);
        }
        out
    }
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        let object = r.ctx_objid(0)?;
        let property = r.ctx_unsigned(1)? as u32;
        let index = if r.next_is_ctx(2) { Some(r.ctx_unsigned(2)? as u32) } else { None };
        Ok(ReadPropertyRequest { object, property, index })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadPropertyAck {
    pub object: ObjectId,
    pub property: u32,
    pub index: Option<u32>,
    pub values: Vec<Value>,
}

impl ReadPropertyAck {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = ReadPropertyRequest { object: self.object, property: self.property, index: self.index }.encode();
        write_open(&mut out, 3);
        for v in &self.values {
            encode_value(&mut out, v);
        }
        write_close(&mut out, 3);
        out
    }
    pub fn decode(data: &[u8]) -> Result<Self> {
        let mut r = Reader::new(data);
        let object = r.ctx_objid(0)?;
        let property = r.ctx_unsigned(1)? as u32;
        let index = if r.next_is_ctx(2) && r.peek_tag()?.kind != TagKind::Open {
            Some(r.ctx_unsigned(2)? as u32)
        } else {
            None
        };
        r.expect_open(3)?;
        let mut values = Vec::new();
        loop {
            let t = r.peek_tag()?;
            if t.kind == TagKind::Close && t.num == 3 {
                break;
            }
            values.push(r.read_value()?);
        }
        Ok(ReadPropertyAck { object, property, index, values })
    }
}
