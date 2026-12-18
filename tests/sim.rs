//! End-to-end: discover + read + points against the built-in simulator on 127.0.0.1.

use bacscan::client::{Client, RemoteError, WILDCARD_DEVICE};
use bacscan::codec::{ObjectId, Value};
use bacscan::sim::{serve, SimDevice};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

struct Sim {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Sim {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn start_sim(instance: u32, max_apdu: u32) -> Sim {
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = sock.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let s2 = stop.clone();
    let handle = std::thread::spawn(move || {
        let mut dev = SimDevice::demo(instance);
        dev.max_apdu = max_apdu;
        serve(&sock, &dev, &s2, false).unwrap();
    });
    Sim { addr, stop, handle: Some(handle) }
}

fn client() -> Client {
    let mut c = Client::bind("127.0.0.1:0".parse().unwrap(), Duration::from_millis(500)).unwrap();
    c.retries = 1;
    c
}

#[test]
fn discover_finds_simulated_device_and_honors_range() {
    let sim = start_sim(4321, 1476);
    let c = client();
    let found = c.discover(sim.addr, None, Duration::from_millis(400)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].iam.device, 4321);
    assert_eq!(found[0].iam.max_apdu, 1476);
    assert_eq!(found[0].iam.segmentation, 3);
    assert_eq!(found[0].addr, sim.addr);
    let none = c.discover(sim.addr, Some((1, 100)), Duration::from_millis(300)).unwrap();
    assert!(none.is_empty());
    let some = c.discover(sim.addr, Some((4000, 5000)), Duration::from_millis(300)).unwrap();
    assert_eq!(some.len(), 1);
}

#[test]
fn read_property_values_and_errors() {
    let sim = start_sim(77, 1476);
    let mut c = client();
    let pv = c.read_property(sim.addr, ObjectId::new(0, 1), 85, None).unwrap();
    match pv[0] {
        Value::Real(v) => assert!((20.0..=24.0).contains(&v), "zone temp {}", v),
        ref other => panic!("{:?}", other),
    }
    let name = c.read_property(sim.addr, ObjectId::new(0, 1), 77, None).unwrap();
    assert_eq!(name, vec![Value::CharString("AHU1-ZN-T".into())]);
    let units = c.read_property(sim.addr, ObjectId::new(0, 1), 117, None).unwrap();
    assert_eq!(units, vec![Value::Enumerated(62)]);
    // wildcard device instance resolves to the real device
    let id = c.read_property(sim.addr, ObjectId::new(8, WILDCARD_DEVICE), 75, None).unwrap();
    assert_eq!(id, vec![Value::ObjectId(ObjectId::new(8, 77))]);
    assert!(matches!(c.read_property(sim.addr, ObjectId::new(8, 77), 56, None).unwrap()[0], Value::Date(_)));
    let err = c.read_property(sim.addr, ObjectId::new(0, 99), 85, None).unwrap_err();
    assert_eq!(err.downcast_ref::<RemoteError>(), Some(&RemoteError::Error { class: 1, code: 31 }));
    let err = c.read_property(sim.addr, ObjectId::new(3, 1), 117, None).unwrap_err();
    assert_eq!(err.downcast_ref::<RemoteError>(), Some(&RemoteError::Error { class: 2, code: 32 }));
}

#[test]
fn points_list_with_and_without_index_fallback() {
    for (max_apdu, expect_fallback) in [(1476, false), (50, true)] {
        let sim = start_sim(900, max_apdu);
        let mut c = client();
        let (dev, points, fallback) = c.read_points(sim.addr, WILDCARD_DEVICE, true).unwrap();
        assert_eq!(dev, ObjectId::new(8, 900));
        assert_eq!(fallback, expect_fallback, "max_apdu {}", max_apdu);
        assert_eq!(points.len(), 9);
        let zt = points.iter().find(|p| p.name == "AHU1-ZN-T").unwrap();
        assert_eq!(zt.units, "°C");
        assert_eq!(zt.description, "Zone temperature");
        let fan = points.iter().find(|p| p.name == "AHU1-SF-C").unwrap();
        assert_eq!(fan.value_text, "active");
        let mode = points.iter().find(|p| p.name == "AHU1-MODE").unwrap();
        assert!(mode.value_text.contains('('), "state text expected: {}", mode.value_text);
        assert!(points.iter().all(|p| p.error.is_none()), "{:?}", points);
    }
}

#[test]
fn timeout_when_nothing_answers() {
    let quiet = UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut c = Client::bind("127.0.0.1:0".parse().unwrap(), Duration::from_millis(100)).unwrap();
    c.retries = 0;
    let err = c.read_property(quiet.local_addr().unwrap(), ObjectId::new(0, 1), 85, None).unwrap_err();
    assert_eq!(err.downcast_ref::<RemoteError>(), Some(&RemoteError::Timeout));
}
