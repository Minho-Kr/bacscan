use anyhow::{anyhow, bail, Context, Result};
use bacscan::client::{format_property, parse_target, Client, Point, DEFAULT_PORT, WILDCARD_DEVICE};
use bacscan::codec::{ObjectId, Value};
use bacscan::names::{self, parse_object, parse_property};
use bacscan::sim::{serve, SimDevice};
use bacscan::util::{csv_field, fmt_float, table, utc_timestamp, Colors};
use clap::{Parser, Subcommand, ValueEnum};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(name = "bacscan", version, about = "BACnet/IP device discovery and point reader in one binary")]
struct Cli {
    /// Disable colored output (NO_COLOR is honored too)
    #[arg(long, global = true)]
    no_color: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args, Clone)]
struct Net {
    /// Local address to bind (ip or ip:port; default 0.0.0.0, any port)
    #[arg(long)]
    bind: Option<String>,
    /// Seconds to wait for each reply
    #[arg(long, default_value_t = 2.0)]
    timeout: f64,
    /// Retries per request
    #[arg(long, default_value_t = 2)]
    retries: u32,
    /// Remote BACnet network number (device behind a router)
    #[arg(long, requires = "dadr")]
    dnet: Option<u16>,
    /// Remote MAC address on that network, hex (e.g. 05 for MS/TP MAC 5)
    #[arg(long)]
    dadr: Option<String>,
}

#[derive(Copy, Clone, ValueEnum, PartialEq)]
enum Format {
    Table,
    Csv,
    Json,
}

#[derive(Subcommand)]
enum Cmd {
    /// Broadcast Who-Is and list devices that answer with I-Am
    Discover {
        /// Local address to bind (default 0.0.0.0:47808, falls back to any port)
        #[arg(long)]
        bind: Option<String>,
        /// Broadcast (or unicast) address to send Who-Is to
        #[arg(long, default_value = "255.255.255.255")]
        broadcast: String,
        /// UDP port of the BACnet network
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Seconds to listen for I-Am replies
        #[arg(long, default_value_t = 3.0)]
        timeout: f64,
        /// Device instance range, e.g. 1000-1999
        #[arg(long)]
        range: Option<String>,
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// ReadProperty: bacscan read 192.168.1.20 analog-input:1 present-value
    Read {
        /// Device address: ip or ip:port
        target: String,
        /// Object(s), comma separated: analog-input:1,ai:2,bv:3
        objects: String,
        /// Property name or number, optionally with [index]
        #[arg(default_value = "present-value")]
        property: String,
        /// Poll every N seconds and highlight changes
        #[arg(long, value_name = "N")]
        watch: Option<f64>,
        /// Stop after this many polls in watch mode (0 = forever)
        #[arg(long, default_value_t = 0)]
        count: u64,
        #[command(flatten)]
        net: Net,
    },
    /// Read the object-list and build a point list (name, value, units)
    Points {
        /// Device address: ip or ip:port
        target: String,
        /// Device instance (default: wildcard 4194303)
        device: Option<u32>,
        /// Output format
        #[arg(long, value_enum, default_value_t = Format::Table)]
        format: Format,
        /// Write to a file instead of stdout
        #[arg(short, long)]
        output: Option<String>,
        /// Also read each object's description
        #[arg(long)]
        desc: bool,
        #[command(flatten)]
        net: Net,
    },
    /// Run a simulated BACnet device (AHU demo points) for tests and demos
    Sim {
        /// Address to listen on
        #[arg(long, default_value = "0.0.0.0")]
        bind: String,
        #[arg(long, default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Device instance
        #[arg(long, default_value_t = 1234)]
        instance: u32,
        /// Max APDU the simulated device accepts (use 128 to force index reads)
        #[arg(long, default_value_t = 1476)]
        max_apdu: u32,
        /// Vendor id reported in I-Am
        #[arg(long, default_value_t = 0)]
        vendor_id: u32,
        /// Log each request
        #[arg(short, long)]
        verbose: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let colors = Colors::new(cli.no_color);
    if let Err(e) = run(cli, colors) {
        eprintln!("{} {:#}", colors.err("error:"), e);
        std::process::exit(1);
    }
}

fn bind_addr(s: Option<&str>, default_port: u16) -> Result<SocketAddr> {
    match s {
        None => Ok(SocketAddr::new([0, 0, 0, 0].into(), default_port)),
        Some(s) => {
            if let Ok(a) = s.parse::<SocketAddr>() {
                return Ok(a);
            }
            let ip: IpAddr = s.parse().map_err(|_| anyhow!("bad bind address '{}'", s))?;
            Ok(SocketAddr::new(ip, default_port))
        }
    }
}

fn make_client(net: &Net) -> Result<Client> {
    let mut c = Client::bind(bind_addr(net.bind.as_deref(), 0)?, Duration::from_secs_f64(net.timeout))?;
    c.retries = net.retries;
    if let (Some(n), Some(a)) = (net.dnet, &net.dadr) {
        let mac = bacscan::util::parse_hex(a).ok_or_else(|| anyhow!("--dadr must be hex"))?;
        c.dest_net = Some((n, mac));
    }
    Ok(c)
}

fn run(cli: Cli, colors: Colors) -> Result<()> {
    match cli.cmd {
        Cmd::Discover { bind, broadcast, port, timeout, range, json } => {
            let range = range
                .map(|r| -> Result<(u32, u32)> {
                    let (a, b) = r.split_once('-').ok_or_else(|| anyhow!("range must look like 100-200"))?;
                    Ok((a.trim().parse()?, b.trim().parse()?))
                })
                .transpose()
                .context("bad --range")?;
            let wait = Duration::from_secs_f64(timeout);
            // Bind to 47808 to also hear broadcast I-Ams; fall back to any port.
            let client = match Client::bind(bind_addr(bind.as_deref(), DEFAULT_PORT)?, wait) {
                Ok(c) => c,
                Err(e) if bind.as_deref().map(|b| b.parse::<SocketAddr>().is_err()).unwrap_or(true) => {
                    let a = bind_addr(bind.as_deref(), 0)?;
                    let a = SocketAddr::new(a.ip(), 0);
                    eprintln!("{}", colors.dim(&format!("note: {}; using a random port (broadcast I-Am replies may be missed)", e)));
                    Client::bind(a, wait)?
                }
                Err(e) => return Err(e),
            };
            let ip: IpAddr = broadcast.parse().map_err(|_| anyhow!("bad --broadcast address"))?;
            let started = Instant::now();
            let found = client.discover(SocketAddr::new(ip, port), range, wait)?;
            if json {
                let arr: Vec<_> = found
                    .iter()
                    .map(|f| {
                        serde_json::json!({
                            "device": f.iam.device,
                            "address": f.addr.to_string(),
                            "network": f.routed.as_ref().map(|r| r.0),
                            "mac": f.routed.as_ref().map(|r| bacscan::util::hex(&r.1)),
                            "max_apdu": f.iam.max_apdu,
                            "segmentation": names::segmentation_name(f.iam.segmentation),
                            "vendor_id": f.iam.vendor_id,
                            "vendor": names::vendor_name(f.iam.vendor_id),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&arr)?);
                return Ok(());
            }
            let rows: Vec<Vec<String>> = found
                .iter()
                .map(|f| {
                    let addr = match &f.routed {
                        Some((n, mac)) => format!("{} via net {} mac {}", f.addr, n, bacscan::util::hex(mac)),
                        None => f.addr.to_string(),
                    };
                    vec![
                        f.iam.device.to_string(),
                        addr,
                        f.iam.max_apdu.to_string(),
                        names::segmentation_name(f.iam.segmentation),
                        names::vendor_label(f.iam.vendor_id),
                    ]
                })
                .collect();
            print!("{}", table(&["Device", "Address", "Max APDU", "Segmentation", "Vendor"], &rows));
            println!(
                "{}",
                colors.dim(&format!("{} device(s) in {:.1}s", found.len(), started.elapsed().as_secs_f64()))
            );
            Ok(())
        }
        Cmd::Read { target, objects, property, watch, count, net } => {
            let addr = parse_target(&target)?;
            let objs: Vec<ObjectId> = objects.split(',').filter(|s| !s.trim().is_empty()).map(parse_object).collect::<Result<_>>()?;
            if objs.is_empty() {
                bail!("no objects given");
            }
            let (prop, index) = parse_property(&property)?;
            let mut client = make_client(&net)?;
            match watch {
                None => {
                    for o in &objs {
                        match client.read_property(addr, *o, prop, index) {
                            Ok(values) => print_values(&mut client, addr, *o, prop, index, &values, objs.len() > 1),
                            Err(e) => {
                                println!("{} {}: {}", o, names::property_name(prop), colors.err(&e.to_string()));
                                if objs.len() == 1 {
                                    std::process::exit(2);
                                }
                            }
                        }
                    }
                    Ok(())
                }
                Some(secs) => watch_loop(&mut client, addr, &objs, prop, index, secs, count, colors),
            }
        }
        Cmd::Points { target, device, format, output, desc, net } => {
            let addr = parse_target(&target)?;
            let mut client = make_client(&net)?;
            let started = Instant::now();
            let (dev, points, fallback) = client.read_points(addr, device.unwrap_or(WILDCARD_DEVICE), desc)?;
            let text = render_points(&points, format, desc);
            match output {
                Some(path) => {
                    std::fs::write(&path, &text).with_context(|| format!("cannot write {}", path))?;
                    eprintln!("wrote {} points to {}", points.len(), path);
                }
                None => print!("{}", text),
            }
            eprintln!(
                "{}",
                colors.dim(&format!(
                    "{}: {} objects in {:.2}s{}",
                    dev,
                    points.len(),
                    started.elapsed().as_secs_f64(),
                    if fallback { " (object-list read element by element: device can't send it in one piece)" } else { "" }
                ))
            );
            Ok(())
        }
        Cmd::Sim { bind, port, instance, max_apdu, vendor_id, verbose } => {
            let ip: IpAddr = bind.parse().map_err(|_| anyhow!("bad --bind address"))?;
            let sock = UdpSocket::bind(SocketAddr::new(ip, port)).with_context(|| format!("cannot bind {}:{}", ip, port))?;
            let mut dev = SimDevice::demo(instance);
            dev.max_apdu = max_apdu;
            dev.vendor_id = vendor_id;
            eprintln!(
                "bacscan sim: device {} with {} objects listening on {} (Ctrl+C to stop)",
                instance,
                dev.objects.len(),
                sock.local_addr()?
            );
            serve(&sock, &dev, &AtomicBool::new(false), verbose)?;
            Ok(())
        }
    }
}

fn print_values(client: &mut Client, addr: SocketAddr, o: ObjectId, prop: u32, index: Option<u32>, values: &[Value], prefix: bool) {
    let head = if prefix { format!("{} ", o) } else { String::new() };
    if values.len() == 1 {
        let v = &values[0];
        let mut s = format_property(prop, v);
        if prop == names::PROP_PRESENT_VALUE {
            let d = client.describe_value(addr, o, v);
            if d != s {
                s = d;
            }
        }
        println!("{}{}", head, s);
    } else {
        let label = match index {
            Some(i) => format!("{}[{}]", names::property_name(prop), i),
            None => names::property_name(prop),
        };
        println!("{}{} ({} items)", head, label, values.len());
        for (i, v) in values.iter().enumerate() {
            println!("  [{}] {}", i + 1, format_property(prop, v));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn watch_loop(
    client: &mut Client,
    addr: SocketAddr,
    objs: &[ObjectId],
    prop: u32,
    index: Option<u32>,
    secs: f64,
    count: u64,
    colors: Colors,
) -> Result<()> {
    let period = Duration::from_secs_f64(secs.max(0.1));
    let mut last: Vec<Option<String>> = vec![None; objs.len()];
    let mut last_num: Vec<Option<f64>> = vec![None; objs.len()];
    let width = objs.iter().map(|o| o.to_string().len()).max().unwrap_or(10);
    let mut n = 0u64;
    loop {
        let tick = Instant::now();
        n += 1;
        println!("{}", colors.bold(&format!("── poll {} at {}", n, utc_timestamp())));
        for (i, o) in objs.iter().enumerate() {
            let (text, num) = match client.read_property(addr, *o, prop, index) {
                Ok(v) if !v.is_empty() => {
                    let t = if prop == names::PROP_PRESENT_VALUE {
                        client.describe_value(addr, *o, &v[0])
                    } else {
                        v.iter().map(|x| format_property(prop, x)).collect::<Vec<_>>().join(", ")
                    };
                    let num = t.parse::<f64>().ok().or_else(|| v[0].as_f64());
                    (t, num)
                }
                Ok(_) => ("(empty)".to_string(), None),
                Err(e) => (format!("ERROR {}", e), None),
            };
            let changed = last[i].as_ref().map(|p| *p != text).unwrap_or(false);
            let delta = match (changed, num, last_num[i]) {
                (true, Some(a), Some(b)) if a != b => {
                    let d = a - b;
                    let dec = |s: &str| s.split_once('.').map(|(_, f)| f.len()).unwrap_or(0);
                    let places = dec(&text).max(last[i].as_deref().map(dec).unwrap_or(0));
                    format!("  {} {:+.*}", if d > 0.0 { "▲" } else { "▼" }, places, d)
                }
                _ => String::new(),
            };
            let shown = if changed { colors.changed(&format!("{}{}", text, delta)) } else { text.clone() };
            println!("  {:width$}  {}", o.to_string(), shown, width = width);
            last[i] = Some(text);
            last_num[i] = num;
        }
        if count > 0 && n >= count {
            return Ok(());
        }
        let spent = tick.elapsed();
        if spent < period {
            std::thread::sleep(period - spent);
        }
    }
}

fn render_points(points: &[Point], format: Format, desc: bool) -> String {
    match format {
        Format::Table => {
            let rows: Vec<Vec<String>> = points
                .iter()
                .map(|p| {
                    let mut r = vec![
                        p.object.map(|o| o.to_string()).unwrap_or_default(),
                        p.name.clone(),
                        if p.error.is_some() && p.value.is_none() { "?".into() } else { p.value_text.clone() },
                        p.units.clone(),
                    ];
                    if desc {
                        r.push(p.description.clone());
                    }
                    r
                })
                .collect();
            let mut h = vec!["Object", "Name", "Present value", "Units"];
            if desc {
                h.push("Description");
            }
            table(&h, &rows)
        }
        Format::Csv => {
            let mut out = String::from("object,type,instance,name,present_value,units,description,error\n");
            for p in points {
                let o = p.object.unwrap_or(ObjectId::new(0, 0));
                let fields = [
                    o.to_string(),
                    names::object_type_name(o.obj_type),
                    o.instance.to_string(),
                    p.name.clone(),
                    p.value_text.clone(),
                    p.units.clone(),
                    p.description.clone(),
                    p.error.clone().unwrap_or_default(),
                ];
                out.push_str(&fields.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
                out.push('\n');
            }
            out
        }
        Format::Json => {
            let arr: Vec<_> = points
                .iter()
                .map(|p| {
                    let o = p.object.unwrap_or(ObjectId::new(0, 0));
                    let raw = match &p.value {
                        Some(Value::Real(v)) => serde_json::json!(fmt_float(*v as f64, true).parse::<f64>().unwrap_or(0.0)),
                        Some(Value::Double(v)) => serde_json::json!(v),
                        Some(Value::Unsigned(v)) | Some(Value::Enumerated(v)) => serde_json::json!(v),
                        Some(Value::Signed(v)) => serde_json::json!(v),
                        Some(Value::Bool(v)) => serde_json::json!(v),
                        Some(v) => serde_json::json!(v.to_string()),
                        None => serde_json::Value::Null,
                    };
                    serde_json::json!({
                        "object": o.to_string(),
                        "type": names::object_type_name(o.obj_type),
                        "instance": o.instance,
                        "name": p.name,
                        "present_value": raw,
                        "present_value_text": p.value_text,
                        "units": p.units,
                        "description": p.description,
                        "error": p.error,
                    })
                })
                .collect();
            serde_json::to_string_pretty(&arr).unwrap_or_default() + "\n"
        }
    }
}
