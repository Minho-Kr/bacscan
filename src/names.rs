//! Name tables for object types, properties, engineering units, vendors and
//! error/abort/reject reasons, plus parsers for command-line object/property specs.

use crate::codec::{ObjectId, MAX_INSTANCE};
use anyhow::{anyhow, bail, Result};

pub const OBJ_ANALOG_INPUT: u16 = 0;
pub const OBJ_ANALOG_OUTPUT: u16 = 1;
pub const OBJ_ANALOG_VALUE: u16 = 2;
pub const OBJ_BINARY_INPUT: u16 = 3;
pub const OBJ_BINARY_OUTPUT: u16 = 4;
pub const OBJ_BINARY_VALUE: u16 = 5;
pub const OBJ_DEVICE: u16 = 8;
pub const OBJ_MULTI_STATE_INPUT: u16 = 13;
pub const OBJ_MULTI_STATE_OUTPUT: u16 = 14;
pub const OBJ_MULTI_STATE_VALUE: u16 = 19;

pub const PROP_DESCRIPTION: u32 = 28;
pub const PROP_OBJECT_IDENTIFIER: u32 = 75;
pub const PROP_OBJECT_LIST: u32 = 76;
pub const PROP_OBJECT_NAME: u32 = 77;
pub const PROP_OBJECT_TYPE: u32 = 79;
pub const PROP_PRESENT_VALUE: u32 = 85;
pub const PROP_STATE_TEXT: u32 = 110;
pub const PROP_UNITS: u32 = 117;
pub const PROP_SEGMENTATION_SUPPORTED: u32 = 107;

const OBJECT_TYPES: &[&str] = &[
    "analog-input", "analog-output", "analog-value", "binary-input", "binary-output", "binary-value",
    "calendar", "command", "device", "event-enrollment", "file", "group", "loop", "multi-state-input",
    "multi-state-output", "notification-class", "program", "schedule", "averaging", "multi-state-value",
    "trend-log", "life-safety-point", "life-safety-zone", "accumulator", "pulse-converter", "event-log",
    "global-group", "trend-log-multiple", "load-control", "structured-view", "access-door", "timer",
    "access-credential", "access-point", "access-rights", "access-user", "access-zone",
    "credential-data-input", "network-security", "bitstring-value", "characterstring-value",
    "date-pattern-value", "date-value", "datetime-pattern-value", "datetime-value", "integer-value",
    "large-analog-value", "octetstring-value", "positive-integer-value", "time-pattern-value",
    "time-value", "notification-forwarder", "alert-enrollment", "channel", "lighting-output",
    "binary-lighting-output", "network-port",
];

const OBJECT_ALIASES: &[(&str, u16)] = &[
    ("ai", 0), ("ao", 1), ("av", 2), ("bi", 3), ("bo", 4), ("bv", 5), ("dev", 8), ("msi", 13),
    ("mso", 14), ("msv", 19), ("tl", 20), ("sched", 17), ("nc", 15), ("iv", 45), ("csv", 40),
];

const PROPERTIES: &[(u32, &str)] = &[
    (4, "active-text"), (8, "all"), (12, "application-software-version"), (22, "cov-increment"),
    (28, "description"), (30, "device-address-binding"), (36, "event-state"), (44, "firmware-revision"),
    (45, "high-limit"), (46, "inactive-text"), (56, "local-date"), (57, "local-time"), (58, "location"),
    (59, "low-limit"), (62, "max-apdu-length-accepted"), (65, "max-pres-value"), (69, "min-pres-value"),
    (70, "model-name"), (74, "number-of-states"), (75, "object-identifier"), (76, "object-list"),
    (77, "object-name"), (79, "object-type"), (81, "out-of-service"), (84, "polarity"),
    (85, "present-value"), (87, "priority-array"), (96, "protocol-object-types-supported"),
    (97, "protocol-services-supported"), (98, "protocol-version"), (103, "reliability"),
    (104, "relinquish-default"), (107, "segmentation-supported"), (110, "state-text"),
    (111, "status-flags"), (112, "system-status"), (117, "units"), (119, "utc-offset"),
    (120, "vendor-identifier"), (121, "vendor-name"), (139, "protocol-revision"),
    (155, "database-revision"), (209, "structured-object-list"), (371, "property-list"),
];

const PROPERTY_ALIASES: &[(&str, u32)] = &[("pv", 85), ("name", 77), ("desc", 28), ("type", 79), ("objects", 76)];

/// Engineering units 0..=104 (BACnetEngineeringUnits), name and short symbol.
const UNITS: &[(&str, &str)] = &[
    ("square-meters", "m²"), ("square-feet", "ft²"), ("milliamperes", "mA"), ("amperes", "A"),
    ("ohms", "Ω"), ("volts", "V"), ("kilovolts", "kV"), ("megavolts", "MV"), ("volt-amperes", "VA"),
    ("kilovolt-amperes", "kVA"), ("megavolt-amperes", "MVA"), ("volt-amperes-reactive", "var"),
    ("kilovolt-amperes-reactive", "kvar"), ("megavolt-amperes-reactive", "Mvar"),
    ("degrees-phase", "°"), ("power-factor", "PF"), ("joules", "J"), ("kilojoules", "kJ"),
    ("watt-hours", "Wh"), ("kilowatt-hours", "kWh"), ("btus", "BTU"), ("therms", "thm"),
    ("ton-hours", "ton·h"), ("joules-per-kilogram-dry-air", "J/kg"),
    ("btus-per-pound-dry-air", "BTU/lb"), ("cycles-per-hour", "cph"), ("cycles-per-minute", "cpm"),
    ("hertz", "Hz"), ("grams-of-water-per-kilogram-dry-air", "g/kg"),
    ("percent-relative-humidity", "%RH"), ("millimeters", "mm"), ("meters", "m"), ("inches", "in"),
    ("feet", "ft"), ("watts-per-square-foot", "W/ft²"), ("watts-per-square-meter", "W/m²"),
    ("lumens", "lm"), ("luxes", "lx"), ("foot-candles", "fc"), ("kilograms", "kg"),
    ("pounds-mass", "lb"), ("tons", "t"), ("kilograms-per-second", "kg/s"),
    ("kilograms-per-minute", "kg/min"), ("kilograms-per-hour", "kg/h"),
    ("pounds-mass-per-minute", "lb/min"), ("pounds-mass-per-hour", "lb/h"), ("watts", "W"),
    ("kilowatts", "kW"), ("megawatts", "MW"), ("btus-per-hour", "BTU/h"), ("horsepower", "hp"),
    ("tons-refrigeration", "TR"), ("pascals", "Pa"), ("kilopascals", "kPa"), ("bars", "bar"),
    ("pounds-force-per-square-inch", "psi"), ("centimeters-of-water", "cmH₂O"),
    ("inches-of-water", "inH₂O"), ("millimeters-of-mercury", "mmHg"),
    ("centimeters-of-mercury", "cmHg"), ("inches-of-mercury", "inHg"), ("degrees-celsius", "°C"),
    ("degrees-kelvin", "K"), ("degrees-fahrenheit", "°F"), ("degree-days-celsius", "°C·d"),
    ("degree-days-fahrenheit", "°F·d"), ("years", "yr"), ("months", "mo"), ("weeks", "wk"),
    ("days", "d"), ("hours", "h"), ("minutes", "min"), ("seconds", "s"),
    ("meters-per-second", "m/s"), ("kilometers-per-hour", "km/h"), ("feet-per-second", "ft/s"),
    ("feet-per-minute", "ft/min"), ("miles-per-hour", "mph"), ("cubic-feet", "ft³"),
    ("cubic-meters", "m³"), ("imperial-gallons", "imp gal"), ("liters", "L"), ("us-gallons", "gal"),
    ("cubic-feet-per-minute", "CFM"), ("cubic-meters-per-second", "m³/s"),
    ("imperial-gallons-per-minute", "imp gpm"), ("liters-per-second", "L/s"),
    ("liters-per-minute", "L/min"), ("us-gallons-per-minute", "GPM"), ("degrees-angular", "°"),
    ("degrees-celsius-per-hour", "°C/h"), ("degrees-celsius-per-minute", "°C/min"),
    ("degrees-fahrenheit-per-hour", "°F/h"), ("degrees-fahrenheit-per-minute", "°F/min"),
    ("no-units", ""), ("parts-per-million", "ppm"), ("parts-per-billion", "ppb"),
    ("percent", "%"), ("percent-per-second", "%/s"), ("per-minute", "/min"), ("per-second", "/s"),
    ("psi-per-degree-fahrenheit", "psi/°F"), ("radians", "rad"), ("revolutions-per-minute", "rpm"),
];

/// Vendor identifiers we are confident about. Others are shown as numbers.
const VENDORS: &[(u32, &str)] = &[
    (0, "ASHRAE"), (1, "NIST"), (2, "Trane"), (3, "McQuay / Daikin Applied"), (4, "PolarSoft"),
    (5, "Johnson Controls"), (6, "American Auto-Matrix"), (7, "Siemens"), (8, "Delta Controls"),
    (9, "Siemens"), (10, "Schneider Electric"), (11, "TAC"), (12, "Orion Analysis"),
    (13, "Teletrol Systems"), (14, "Cimetrics"), (15, "Cornell University"), (16, "Carrier"),
    (17, "Honeywell"), (18, "Alerton"), (24, "Automated Logic"), (36, "Tridium"),
];

const SEGMENTATION: &[&str] = &["segmented-both", "segmented-transmit", "segmented-receive", "no-segmentation"];

const ERROR_CLASSES: &[&str] = &["device", "object", "property", "resources", "security", "services", "vt", "communication"];

const ABORT_REASONS: &[&str] = &[
    "other", "buffer-overflow", "invalid-apdu-in-this-state", "preempted-by-higher-priority-task",
    "segmentation-not-supported",
];

const REJECT_REASONS: &[&str] = &[
    "other", "buffer-overflow", "inconsistent-parameters", "invalid-parameter-data-type", "invalid-tag",
    "missing-required-parameter", "parameter-out-of-range", "too-many-arguments", "undefined-enumeration",
    "unrecognized-service",
];

fn indexed(table: &[&str], v: u32, prefix: &str) -> String {
    table.get(v as usize).map(|s| s.to_string()).unwrap_or_else(|| format!("{}-{}", prefix, v))
}

pub fn object_type_name(t: u16) -> String {
    indexed(OBJECT_TYPES, t as u32, "type")
}

pub fn property_name(p: u32) -> String {
    PROPERTIES.iter().find(|(n, _)| *n == p).map(|(_, s)| s.to_string()).unwrap_or_else(|| format!("property-{}", p))
}

pub fn unit_name(u: u32) -> String {
    UNITS.get(u as usize).map(|(n, _)| n.to_string()).unwrap_or_else(|| format!("units-{}", u))
}

/// Short symbol for display ("°C"), falling back to the name.
pub fn unit_symbol(u: u32) -> String {
    UNITS.get(u as usize).map(|(_, s)| s.to_string()).unwrap_or_else(|| format!("units-{}", u))
}

pub fn vendor_name(id: u32) -> Option<&'static str> {
    VENDORS.iter().find(|(n, _)| *n == id).map(|(_, s)| *s)
}

pub fn vendor_label(id: u32) -> String {
    match vendor_name(id) {
        Some(n) => format!("{} ({})", n, id),
        None => format!("vendor {}", id),
    }
}

pub fn segmentation_name(s: u32) -> String {
    indexed(SEGMENTATION, s, "segmentation")
}

pub fn error_text(class: u32, code: u32) -> String {
    let code_name = match code {
        31 => "unknown-object".to_string(),
        32 => "unknown-property".to_string(),
        42 => "invalid-array-index".to_string(),
        c => format!("code {}", c),
    };
    format!("{} error: {}", indexed(ERROR_CLASSES, class, "class"), code_name)
}

pub fn abort_text(r: u8) -> String {
    indexed(ABORT_REASONS, r as u32, "reason")
}

pub fn reject_text(r: u8) -> String {
    indexed(REJECT_REASONS, r as u32, "reason")
}

/// True for object types that carry an engineering `units` property.
pub fn has_units(t: u16) -> bool {
    matches!(t, 0..=2 | 12 | 18 | 23 | 24 | 45 | 46 | 48)
}

pub fn is_binary(t: u16) -> bool {
    matches!(t, 3..=5)
}

pub fn is_multistate(t: u16) -> bool {
    matches!(t, 13 | 14 | 19)
}

/// Parse an object type name, alias or number.
pub fn parse_object_type(s: &str) -> Result<u16> {
    let s = s.trim().to_ascii_lowercase().replace('_', "-");
    if let Ok(n) = s.parse::<u16>() {
        if n < 1024 {
            return Ok(n);
        }
    }
    if let Some(i) = OBJECT_TYPES.iter().position(|t| *t == s) {
        return Ok(i as u16);
    }
    OBJECT_ALIASES
        .iter()
        .find(|(a, _)| *a == s)
        .map(|(_, t)| *t)
        .ok_or_else(|| anyhow!("unknown object type '{}' (try analog-input, ai, binary-value, device, or a number)", s))
}

/// Parse "analog-input:1", "ai:1", "ai1" or "0:1".
pub fn parse_object(s: &str) -> Result<ObjectId> {
    let s = s.trim();
    let (t, i) = match s.rsplit_once(':') {
        Some(p) => p,
        None => {
            let split = s.find(|c: char| c.is_ascii_digit()).ok_or_else(|| anyhow!("object '{}' needs an instance, e.g. analog-input:1", s))?;
            (&s[..split], &s[split..])
        }
    };
    let obj_type = parse_object_type(t)?;
    let instance: u32 = i.parse().map_err(|_| anyhow!("bad instance '{}' in '{}'", i, s))?;
    if instance > MAX_INSTANCE {
        bail!("instance {} is above the BACnet maximum {}", instance, MAX_INSTANCE);
    }
    Ok(ObjectId::new(obj_type, instance))
}

/// Parse "present-value", "pv", "85" or "object-list[3]" -> (property, array index).
pub fn parse_property(s: &str) -> Result<(u32, Option<u32>)> {
    let s = s.trim().to_ascii_lowercase().replace('_', "-");
    let (name, index) = match s.split_once('[') {
        Some((n, rest)) => {
            let idx = rest.trim_end_matches(']').parse::<u32>().map_err(|_| anyhow!("bad array index in '{}'", s))?;
            (n.to_string(), Some(idx))
        }
        None => (s.clone(), None),
    };
    let prop = if let Ok(n) = name.parse::<u32>() {
        n
    } else if let Some((n, _)) = PROPERTIES.iter().find(|(_, p)| *p == name) {
        *n
    } else if let Some((_, n)) = PROPERTY_ALIASES.iter().find(|(a, _)| *a == name) {
        *n
    } else {
        bail!("unknown property '{}' (use a name like present-value or a number)", name)
    };
    Ok((prop, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_object_specs() {
        assert_eq!(parse_object("analog-input:1").unwrap(), ObjectId::new(0, 1));
        assert_eq!(parse_object("AI3").unwrap(), ObjectId::new(0, 3));
        assert_eq!(parse_object("msv:7").unwrap(), ObjectId::new(19, 7));
        assert_eq!(parse_object("130:5").unwrap(), ObjectId::new(130, 5));
        assert!(parse_object("ai:5000000").is_err());
        assert_eq!(parse_property("pv").unwrap(), (85, None));
        assert_eq!(parse_property("object-list[0]").unwrap(), (76, Some(0)));
        assert_eq!(parse_property("371").unwrap(), (371, None));
        assert_eq!(unit_name(62), "degrees-celsius");
        assert_eq!(unit_symbol(98), "%");
        assert_eq!(unit_name(95), "no-units");
        assert_eq!(unit_name(104), "revolutions-per-minute");
        assert_eq!(object_type_name(56), "network-port");
    }
}
