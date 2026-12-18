//! A tiny simulated BACnet/IP device: answers Who-Is and ReadProperty for a
//! demo air-handler point set whose values change over time.

use crate::codec::*;
use crate::names::*;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum SimKind {
    Device,
    Analog { base: f32, amp: f32, period: f32 },
    Binary { period: f32 },
    MultiState { states: Vec<String>, period: f32 },
}

#[derive(Debug, Clone)]
pub struct SimObject {
    pub id: ObjectId,
    pub name: String,
    pub description: String,
    pub units: Option<u32>,
    pub kind: SimKind,
}

#[derive(Debug, Clone)]
pub struct SimDevice {
    pub instance: u32,
    pub name: String,
    pub vendor_id: u32,
    pub max_apdu: u32,
    pub objects: Vec<SimObject>,
    start: Instant,
}

const ERR_OBJECT: u32 = 1;
const ERR_PROPERTY: u32 = 2;
const UNKNOWN_OBJECT: u32 = 31;
const UNKNOWN_PROPERTY: u32 = 32;
const INVALID_ARRAY_INDEX: u32 = 42;

fn obj(t: u16, i: u32, name: &str, desc: &str, units: Option<u32>, kind: SimKind) -> SimObject {
    SimObject { id: ObjectId::new(t, i), name: name.into(), description: desc.into(), units, kind }
}

fn analog(base: f32, amp: f32, period: f32) -> SimKind {
    SimKind::Analog { base, amp, period }
}

impl SimDevice {
    /// Demo air-handling unit.
    pub fn demo(instance: u32) -> Self {
        let objects = vec![
            obj(OBJ_DEVICE, instance, "bacscan-sim", "Simulated AHU controller", None, SimKind::Device),
            obj(OBJ_ANALOG_INPUT, 1, "AHU1-ZN-T", "Zone temperature", Some(62), analog(22.0, 1.5, 60.0)),
            obj(OBJ_ANALOG_INPUT, 2, "AHU1-SA-T", "Supply air temperature", Some(62), analog(14.0, 0.8, 45.0)),
            obj(OBJ_ANALOG_INPUT, 3, "AHU1-SA-P", "Supply duct static pressure", Some(53), analog(250.0, 20.0, 30.0)),
            obj(OBJ_ANALOG_OUTPUT, 1, "AHU1-CLG-VLV", "Cooling valve command", Some(98), analog(45.0, 25.0, 90.0)),
            obj(OBJ_ANALOG_VALUE, 1, "AHU1-ZN-SP", "Zone temperature setpoint", Some(62), analog(22.5, 0.0, 1.0)),
            obj(OBJ_BINARY_INPUT, 1, "AHU1-SF-S", "Supply fan status", None, SimKind::Binary { period: 20.0 }),
            obj(OBJ_BINARY_OUTPUT, 1, "AHU1-SF-C", "Supply fan command", None, SimKind::Binary { period: 0.0 }),
            obj(
                OBJ_MULTI_STATE_VALUE,
                1,
                "AHU1-MODE",
                "Operating mode",
                None,
                SimKind::MultiState { states: ["Off", "Cool", "Heat", "Fan only"].map(String::from).to_vec(), period: 15.0 },
            ),
        ];
        SimDevice { instance, name: "bacscan-sim".into(), vendor_id: 0, max_apdu: 1476, objects, start: Instant::now() }
    }

    fn elapsed(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    fn present_value(&self, o: &SimObject) -> Option<Value> {
        let t = self.elapsed();
        Some(match &o.kind {
            SimKind::Device => return None,
            SimKind::Analog { base, amp, period } => {
                let v = base + amp * (std::f32::consts::TAU * t / period.max(0.1)).sin();
                Value::Real((v * 100.0).round() / 100.0)
            }
            SimKind::Binary { period } => {
                let on = if *period <= 0.0 { true } else { ((t / period) as u64) % 4 != 3 };
                Value::Enumerated(on as u64)
            }
            SimKind::MultiState { states, period } => {
                Value::Unsigned(1 + ((t / period.max(0.1)) as u64) % states.len() as u64)
            }
        })
    }

    fn find(&self, id: ObjectId) -> Option<&SimObject> {
        let id = if id.obj_type == OBJ_DEVICE && id.instance == MAX_INSTANCE { ObjectId::new(OBJ_DEVICE, self.instance) } else { id };
        self.objects.iter().find(|o| o.id == id)
    }

    fn array(items: Vec<Value>, index: Option<u32>) -> Result<Vec<Value>, (u32, u32)> {
        match index {
            None => Ok(items),
            Some(0) => Ok(vec![Value::Unsigned(items.len() as u64)]),
            Some(i) => items.get(i as usize - 1).cloned().map(|v| vec![v]).ok_or((ERR_PROPERTY, INVALID_ARRAY_INDEX)),
        }
    }

    /// Answer a ReadProperty, or return (error class, error code).
    pub fn read(&self, id: ObjectId, prop: u32, index: Option<u32>) -> Result<Vec<Value>, (u32, u32)> {
        let o = self.find(id).ok_or((ERR_OBJECT, UNKNOWN_OBJECT))?;
        let one = |v: Value| -> Result<Vec<Value>, (u32, u32)> {
            if index.is_some() {
                Err((ERR_PROPERTY, INVALID_ARRAY_INDEX))
            } else {
                Ok(vec![v])
            }
        };
        let text = |s: &str| Value::CharString(s.to_string());
        match prop {
            PROP_OBJECT_IDENTIFIER => return one(Value::ObjectId(o.id)),
            PROP_OBJECT_NAME => return one(text(&o.name)),
            PROP_OBJECT_TYPE => return one(Value::Enumerated(o.id.obj_type as u64)),
            PROP_DESCRIPTION => return one(text(&o.description)),
            _ => {}
        }
        if let SimKind::Device = o.kind {
            let (y, m, d, wd, h, mi, s, ms) = crate::util::utc_now();
            return match prop {
                PROP_OBJECT_LIST => Self::array(self.objects.iter().map(|o| Value::ObjectId(o.id)).collect(), index),
                112 => one(Value::Enumerated(0)), // system-status: operational
                121 => one(text("bacscan simulator")),
                120 => one(Value::Unsigned(self.vendor_id as u64)),
                70 => one(text("bacscan-sim AHU")),
                44 => one(text(env!("CARGO_PKG_VERSION"))),
                12 => one(text(env!("CARGO_PKG_VERSION"))),
                58 => one(text("Plant room / test bench")),
                98 => one(Value::Unsigned(1)),
                139 => one(Value::Unsigned(14)),
                62 => one(Value::Unsigned(self.max_apdu as u64)),
                PROP_SEGMENTATION_SUPPORTED => one(Value::Enumerated(3)),
                155 => one(Value::Unsigned(1)),
                56 => one(Value::Date(Date { year: (y - 1900) as u8, month: m as u8, day: d as u8, weekday: wd as u8 })),
                57 => one(Value::Time(Time { hour: h as u8, minute: mi as u8, second: s as u8, hundredths: (ms / 10) as u8 })),
                _ => Err((ERR_PROPERTY, UNKNOWN_PROPERTY)),
            };
        }
        match prop {
            PROP_PRESENT_VALUE => one(self.present_value(o).unwrap_or(Value::Null)),
            111 => one(Value::BitString(vec![false; 4])), // status-flags
            36 => one(Value::Enumerated(0)),              // event-state normal
            81 => one(Value::Bool(false)),                // out-of-service
            PROP_UNITS if o.units.is_some() => one(Value::Enumerated(o.units.unwrap_or(95) as u64)),
            4 if matches!(o.kind, SimKind::Binary { .. }) => one(text("On")),
            46 if matches!(o.kind, SimKind::Binary { .. }) => one(text("Off")),
            PROP_STATE_TEXT | 74 => match &o.kind {
                SimKind::MultiState { states, .. } if prop == 74 => one(Value::Unsigned(states.len() as u64)),
                SimKind::MultiState { states, .. } => Self::array(states.iter().map(|s| text(s)).collect(), index),
                _ => Err((ERR_PROPERTY, UNKNOWN_PROPERTY)),
            },
            _ => Err((ERR_PROPERTY, UNKNOWN_PROPERTY)),
        }
    }

    /// Handle one received packet; returns the reply packet, if any.
    pub fn handle(&self, pkt: &[u8]) -> Option<Vec<u8>> {
        let frame = parse_frame(pkt).ok()?;
        // Reply back through the router if the request was routed.
        let reply_npdu = Npdu { dest: frame.npdu.src.clone(), hop_count: 255, ..Default::default() };
        match frame.apdu? {
            Apdu::UnconfirmedRequest { service: SVC_WHO_IS, data } => {
                let range = decode_who_is(&data).ok()?;
                if let Some((lo, hi)) = range {
                    if self.instance < lo || self.instance > hi {
                        return None;
                    }
                }
                let iam = IAm { device: self.instance, max_apdu: self.max_apdu, segmentation: 3, vendor_id: self.vendor_id };
                let apdu = Apdu::UnconfirmedRequest { service: SVC_I_AM, data: iam.encode() };
                Some(build_frame(false, &reply_npdu, &apdu))
            }
            Apdu::ConfirmedRequest { invoke_id, service, max_apdu, segmented, data, .. } => {
                let apdu = if segmented {
                    Apdu::Abort { invoke_id, server: true, reason: 4 }
                } else if service != SVC_READ_PROPERTY {
                    Apdu::Reject { invoke_id, reason: 9 } // unrecognized-service
                } else {
                    match ReadPropertyRequest::decode(&data) {
                        Err(_) => Apdu::Reject { invoke_id, reason: 5 },
                        Ok(req) => match self.read(req.object, req.property, req.index) {
                            Err((class, code)) => Apdu::Error { invoke_id, service, class, code },
                            Ok(values) => {
                                let object = if req.object.instance == MAX_INSTANCE && req.object.obj_type == OBJ_DEVICE {
                                    ObjectId::new(OBJ_DEVICE, self.instance)
                                } else {
                                    req.object
                                };
                                let ack = ReadPropertyAck { object, property: req.property, index: req.index, values };
                                let data = ack.encode();
                                // No segmentation support: too big for either side -> abort.
                                if data.len() + 3 > max_apdu.min(self.max_apdu) as usize {
                                    Apdu::Abort { invoke_id, server: true, reason: 4 }
                                } else {
                                    Apdu::ComplexAck { invoke_id, service, segmented: false, data }
                                }
                            }
                        },
                    }
                };
                Some(build_frame(false, &reply_npdu, &apdu))
            }
            _ => None,
        }
    }
}

/// Serve requests on `sock` until `stop` is set.
pub fn serve(sock: &UdpSocket, dev: &SimDevice, stop: &AtomicBool, verbose: bool) -> std::io::Result<()> {
    sock.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut buf = [0u8; 1600];
    while !stop.load(Ordering::Relaxed) {
        let (n, from): (usize, SocketAddr) = match sock.recv_from(&mut buf) {
            Ok(x) => x,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e),
        };
        if let Some(reply) = dev.handle(&buf[..n]) {
            if verbose {
                eprintln!("{} <- {} bytes, -> {} bytes", from, n, reply.len());
            }
            let _ = sock.send_to(&reply, from);
        }
    }
    Ok(())
}
