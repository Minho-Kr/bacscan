//! A small blocking BACnet/IP client over UDP: Who-Is discovery and ReadProperty.

use crate::codec::*;
use crate::names::*;
use anyhow::{anyhow, bail, Result};
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 47808;
pub const WILDCARD_DEVICE: u32 = MAX_INSTANCE;

/// Error returned by the remote device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteError {
    Error { class: u32, code: u32 },
    Reject(u8),
    Abort(u8),
    Timeout,
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RemoteError::Error { class, code } => write!(f, "{}", error_text(*class, *code)),
            RemoteError::Reject(r) => write!(f, "rejected: {}", reject_text(*r)),
            RemoteError::Abort(r) => write!(f, "aborted: {}", abort_text(*r)),
            RemoteError::Timeout => write!(f, "no response (timeout)"),
        }
    }
}

impl std::error::Error for RemoteError {}

/// A device that answered Who-Is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub addr: SocketAddr,
    pub iam: IAm,
    /// Source network/MAC when the I-Am came through a BACnet router.
    pub routed: Option<(u16, Vec<u8>)>,
}

/// One row of a point list.
#[derive(Debug, Clone, Default)]
pub struct Point {
    pub object: Option<ObjectId>,
    pub name: String,
    pub value: Option<Value>,
    pub value_text: String,
    pub units: String,
    pub description: String,
    pub error: Option<String>,
}

pub struct Client {
    sock: UdpSocket,
    pub timeout: Duration,
    pub retries: u32,
    invoke: u8,
    /// Remote network/MAC for devices behind a BACnet router.
    pub dest_net: Option<(u16, Vec<u8>)>,
}

/// Parse "ip" or "ip:port" with the BACnet default port.
pub fn parse_target(s: &str) -> Result<SocketAddr> {
    if let Ok(a) = s.parse::<SocketAddr>() {
        return Ok(a);
    }
    let ip: std::net::IpAddr = s.parse().map_err(|_| anyhow!("bad address '{}' (use 192.168.1.20 or 192.168.1.20:47808)", s))?;
    Ok(SocketAddr::new(ip, DEFAULT_PORT))
}

impl Client {
    pub fn bind(addr: SocketAddr, timeout: Duration) -> Result<Self> {
        let sock = UdpSocket::bind(addr).map_err(|e| anyhow!("cannot bind UDP {}: {}", addr, e))?;
        sock.set_broadcast(true)?;
        Ok(Client { sock, timeout, retries: 2, invoke: 0, dest_net: None })
    }

    pub fn local_addr(&self) -> Result<SocketAddr> {
        Ok(self.sock.local_addr()?)
    }

    fn recv_until(&self, deadline: Instant, buf: &mut [u8]) -> Option<(usize, SocketAddr)> {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        let _ = self.sock.set_read_timeout(Some((deadline - now).max(Duration::from_millis(1))));
        self.sock.recv_from(buf).ok()
    }

    /// Send Who-Is to `target` (usually a broadcast address) and collect I-Am replies.
    pub fn discover(&self, target: SocketAddr, range: Option<(u32, u32)>, wait: Duration) -> Result<Vec<Found>> {
        let apdu = Apdu::UnconfirmedRequest { service: SVC_WHO_IS, data: encode_who_is(range) };
        let pkt = build_frame(true, &Npdu::global_broadcast(), &apdu);
        self.sock.send_to(&pkt, target).map_err(|e| anyhow!("cannot send Who-Is to {}: {}", target, e))?;
        let deadline = Instant::now() + wait;
        let mut found: Vec<Found> = Vec::new();
        let mut buf = [0u8; 1600];
        while let Some((n, from)) = self.recv_until(deadline, &mut buf) {
            let Ok(frame) = parse_frame(&buf[..n]) else { continue };
            let Some(Apdu::UnconfirmedRequest { service: SVC_I_AM, data }) = frame.apdu else { continue };
            let Ok(iam) = IAm::decode(&data) else { continue };
            let addr = frame.origin.map(SocketAddr::V4).unwrap_or(from);
            let f = Found { addr, iam, routed: frame.npdu.src.clone() };
            if !found.iter().any(|x| x.addr == f.addr && x.iam.device == f.iam.device && x.routed == f.routed) {
                found.push(f);
            }
        }
        found.sort_by_key(|f| f.iam.device);
        Ok(found)
    }

    /// ReadProperty; returns the decoded values (arrays/lists give several values).
    pub fn read_property(&mut self, addr: SocketAddr, object: ObjectId, property: u32, index: Option<u32>) -> Result<Vec<Value>> {
        self.invoke = self.invoke.wrapping_add(1);
        let invoke_id = self.invoke;
        let req = ReadPropertyRequest { object, property, index };
        let apdu = Apdu::ConfirmedRequest {
            invoke_id,
            service: SVC_READ_PROPERTY,
            max_apdu: 1476,
            segmented_accepted: false,
            segmented: false,
            data: req.encode(),
        };
        let npdu = Npdu { expecting_reply: true, dest: self.dest_net.clone(), hop_count: 255, ..Default::default() };
        let pkt = build_frame(false, &npdu, &apdu);
        let mut buf = [0u8; 1600];
        for _ in 0..=self.retries {
            self.sock.send_to(&pkt, addr)?;
            let deadline = Instant::now() + self.timeout;
            while let Some((n, from)) = self.recv_until(deadline, &mut buf) {
                if from.ip() != addr.ip() {
                    continue;
                }
                let Ok(frame) = parse_frame(&buf[..n]) else { continue };
                match frame.apdu {
                    Some(Apdu::ComplexAck { invoke_id: id, service: SVC_READ_PROPERTY, segmented, data }) if id == invoke_id => {
                        if segmented {
                            bail!(RemoteError::Abort(4));
                        }
                        let ack = ReadPropertyAck::decode(&data)?;
                        return Ok(ack.values);
                    }
                    Some(Apdu::Error { invoke_id: id, class, code, .. }) if id == invoke_id => bail!(RemoteError::Error { class, code }),
                    Some(Apdu::Reject { invoke_id: id, reason }) if id == invoke_id => bail!(RemoteError::Reject(reason)),
                    Some(Apdu::Abort { invoke_id: id, reason, .. }) if id == invoke_id => bail!(RemoteError::Abort(reason)),
                    _ => continue,
                }
            }
        }
        bail!(RemoteError::Timeout)
    }

    fn read_one(&mut self, addr: SocketAddr, object: ObjectId, property: u32) -> Result<Value> {
        let mut v = self.read_property(addr, object, property, None)?;
        if v.is_empty() {
            bail!("empty value");
        }
        Ok(v.swap_remove(0))
    }

    /// Read a BACnet array completely. If the whole read fails (too big without
    /// segmentation, or the device refuses it), read element 0 (the length) and
    /// then each element by index. Returns (values, used_index_fallback).
    pub fn read_array(&mut self, addr: SocketAddr, object: ObjectId, property: u32) -> Result<(Vec<Value>, bool)> {
        let first_err = match self.read_property(addr, object, property, None) {
            Ok(v) => return Ok((v, false)),
            Err(e) => e,
        };
        if matches!(first_err.downcast_ref::<RemoteError>(), Some(RemoteError::Error { code: 31 | 32, .. })) {
            return Err(first_err);
        }
        let len = match self.read_property(addr, object, property, Some(0)) {
            Ok(v) => v.first().and_then(|x| x.as_u64()).ok_or_else(|| anyhow!("array length is not unsigned"))?,
            Err(_) => return Err(first_err),
        };
        let mut out = Vec::with_capacity(len as usize);
        for i in 1..=len as u32 {
            out.extend(self.read_property(addr, object, property, Some(i))?);
        }
        Ok((out, true))
    }

    /// Read the device's object-list, then name / present-value / units for every object.
    pub fn read_points(&mut self, addr: SocketAddr, device: u32, with_description: bool) -> Result<(ObjectId, Vec<Point>, bool)> {
        let dev = ObjectId::new(OBJ_DEVICE, device);
        let (list, fallback) = self.read_array(addr, dev, PROP_OBJECT_LIST)?;
        // With the wildcard instance, learn the real device id from the list.
        let real_dev = list
            .iter()
            .find_map(|v| match v {
                Value::ObjectId(o) if o.obj_type == OBJ_DEVICE => Some(*o),
                _ => None,
            })
            .unwrap_or(dev);
        let mut points = Vec::new();
        for v in list {
            let Value::ObjectId(obj) = v else { continue };
            points.push(self.read_point(addr, obj, with_description));
        }
        Ok((real_dev, points, fallback))
    }

    pub fn read_point(&mut self, addr: SocketAddr, obj: ObjectId, with_description: bool) -> Point {
        let mut p = Point { object: Some(obj), ..Default::default() };
        match self.read_one(addr, obj, PROP_OBJECT_NAME) {
            Ok(Value::CharString(s)) => p.name = s,
            Ok(v) => p.name = v.to_string(),
            Err(e) => p.error = Some(format!("object-name: {}", e)),
        }
        if obj.obj_type != OBJ_DEVICE {
            match self.read_one(addr, obj, PROP_PRESENT_VALUE) {
                Ok(v) => {
                    p.value_text = self.describe_value(addr, obj, &v);
                    p.value = Some(v);
                }
                Err(e) => {
                    if !matches!(e.downcast_ref::<RemoteError>(), Some(RemoteError::Error { code: 32, .. })) {
                        p.error = Some(format!("present-value: {}", e));
                    }
                }
            }
        }
        if has_units(obj.obj_type) {
            if let Ok(v) = self.read_one(addr, obj, PROP_UNITS) {
                if let Some(u) = v.as_u64() {
                    p.units = unit_symbol(u as u32);
                }
            }
        }
        if with_description {
            if let Ok(Value::CharString(s)) = self.read_one(addr, obj, PROP_DESCRIPTION) {
                p.description = s;
            }
        }
        p
    }

    /// Human text for a present-value: binary -> active/inactive, multi-state -> state text.
    pub fn describe_value(&mut self, addr: SocketAddr, obj: ObjectId, v: &Value) -> String {
        if is_binary(obj.obj_type) {
            if let Some(n) = v.as_u64() {
                return if n == 0 { "inactive".into() } else { "active".into() };
            }
        }
        if is_multistate(obj.obj_type) {
            if let Some(n) = v.as_u64() {
                if let Ok(texts) = self.read_property(addr, obj, PROP_STATE_TEXT, Some(n as u32)) {
                    if let Some(Value::CharString(t)) = texts.first() {
                        return format!("{} ({})", n, t);
                    }
                }
            }
        }
        v.to_string()
    }
}

/// Pretty text for a property value, using name tables where they apply.
pub fn format_property(prop: u32, v: &Value) -> String {
    match (prop, v) {
        (PROP_UNITS, Value::Enumerated(u)) => format!("{} ({})", unit_name(*u as u32), unit_symbol(*u as u32)),
        (PROP_OBJECT_TYPE, Value::Enumerated(t)) => object_type_name(*t as u16),
        (PROP_SEGMENTATION_SUPPORTED, Value::Enumerated(s)) => segmentation_name(*s as u32),
        (120, Value::Unsigned(id)) => vendor_label(*id as u32),
        _ => v.to_string(),
    }
}
