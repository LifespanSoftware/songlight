//! Finds DMX adapters plugged into this PC and Art-Net boxes on the network.
use crate::model::{Output, OutputKind};
use crate::{lock, Shared};
use serialport::{SerialPort, SerialPortType};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ARTNET: u16 = 6454;
/// Makes the chip in nearly every USB DMX adapter.
const FTDI: u16 = 0x0403;

/// A serial port on this PC.
#[derive(Clone, PartialEq, Debug)]
pub struct Port {
    pub id: String,
    /// What it calls itself. Empty for ports that aren't USB.
    pub name: String,
    pub usb: bool,
    /// Has the chip DMX adapters use, or says it is one.
    pub likely: bool,
}

impl Port {
    fn new(id: String, kind: SerialPortType) -> Port {
        let SerialPortType::UsbPort(u) = kind else {
            return Port { id, name: String::new(), usb: false, likely: false };
        };
        // Windows adds the port to the name, as in "USB Serial Port (COM3)".
        let name = u.product.or(u.manufacturer).unwrap_or_default().replace(&format!("({id})"), "");
        let name = clean(name.as_bytes());
        let likely = u.vid == FTDI || name.to_uppercase().contains("DMX");
        Port { id, name: if name.is_empty() { "USB serial".into() } else { name }, usb: true, likely }
    }

    pub fn label(&self) -> String {
        format!("{}  {}", self.id, self.name).trim_end().into()
    }
}

/// An Art-Net box that answered.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct NetBox {
    pub host: String,
    pub name: String,
    pub universe: u16,
}

#[derive(Default)]
pub struct Found {
    /// DMX adapters first, then other USB devices, then the PC's own ports.
    pub ports: Vec<Port>,
    pub boxes: Vec<NetBox>,
    pub searching: bool,
    /// The last network search finished, or why it could not.
    pub searched: Option<Result<(), String>>,
    /// A USB port someone chose, until its kind is known.
    asked: Option<String>,
    answer: Option<Output>,
}

impl Found {
    /// Starts finding out which kind of adapter is on this port.
    pub fn choose(&mut self, port: &str) {
        self.asked = Some(port.into());
        self.answer = None;
    }
    pub fn checking(&self) -> Option<&str> {
        self.asked.as_deref()
    }
    /// The chosen adapter, once, when its kind is known.
    pub fn take_answer(&mut self) -> Option<Output> {
        self.answer.take()
    }
}

/// Keeps the list of ports up to date, and checks the ones people choose.
pub fn run(shared: Arc<Shared>) {
    let mut looked: Option<Instant> = None;
    while !shared.stopping() {
        if looked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            let ports = ports();
            lock(&shared.devices).ports = ports;
            looked = Some(Instant::now());
        }
        let asked = lock(&shared.devices).asked.clone();
        if let Some(port) = asked {
            let kind = if is_pro(&port) { OutputKind::DmxPro } else { OutputKind::OpenDmx };
            let mut d = lock(&shared.devices);
            // Someone may have chosen another one meanwhile.
            if d.asked.as_ref() == Some(&port) {
                d.asked = None;
                d.answer = Some(Output { kind, port, ..Default::default() });
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ports() -> Vec<Port> {
    let mut found: Vec<Port> =
        serialport::available_ports().unwrap_or_default().into_iter().map(|p| Port::new(p.port_name, p.port_type)).collect();
    // COM10 comes after COM9.
    found.sort_by_key(|p| (!p.likely, !p.usb, p.id.len(), p.id.clone()));
    found
}

/// Both kinds of adapter look the same to Windows, but only a Pro answers questions.
fn is_pro(port: &str) -> bool {
    let open = serialport::new(port, 57_600).timeout(Duration::from_millis(50)).open();
    open.is_ok_and(|mut p| answers(p.as_mut()))
}

fn answers(port: &mut dyn SerialPort) -> bool {
    let _ = port.clear(serialport::ClearBuffer::All);
    // "What are your settings?"
    if port.write_all(&[0x7E, 3, 2, 0, 0, 0, 0xE7]).is_err() {
        return false;
    }
    let (mut heard, mut buf) = (vec![], [0u8; 256]);
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(400) && heard.len() < 4096 {
        if let Ok(n) = port.read(&mut buf) {
            heard.extend_from_slice(&buf[..n]);
            if has_reply(&heard) {
                return true;
            }
        }
    }
    false
}

/// A settings reply has at least five bytes inside, so an echo of the question is not one.
fn has_reply(b: &[u8]) -> bool {
    (0..b.len()).any(|i| {
        let b = &b[i..];
        if b.len() < 10 || b[0] != 0x7E || b[1] != 3 {
            return false;
        }
        let len = u16::from_le_bytes([b[2], b[3]]) as usize;
        (5..=600).contains(&len) && b.get(4 + len) == Some(&0xE7)
    })
}

/// Asks every Art-Net box on the network to say who it is. Takes three seconds.
pub fn search(shared: &Arc<Shared>) {
    {
        let mut d = lock(&shared.devices);
        if std::mem::replace(&mut d.searching, true) {
            return;
        }
        d.boxes.clear();
        d.searched = None;
    }
    let shared = shared.clone();
    std::thread::spawn(move || {
        let from = SocketAddr::from((Ipv4Addr::UNSPECIFIED, ARTNET));
        let to = SocketAddr::from((Ipv4Addr::BROADCAST, ARTNET));
        let result = search_on(from, to, Duration::from_secs(3), |b| {
            let boxes = &mut lock(&shared.devices).boxes;
            if boxes.len() < 32 && !boxes.contains(&b) {
                boxes.push(b);
                boxes.sort();
            }
        });
        let mut d = lock(&shared.devices);
        d.searching = false;
        d.searched = Some(result);
    });
}

pub(crate) fn search_on(from: SocketAddr, to: SocketAddr, time: Duration, mut found: impl FnMut(NetBox)) -> Result<(), String> {
    // Boxes reply to this port whichever one asked, so it has to be free.
    let sock = UdpSocket::bind(from).map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => "Another lighting program is using Art-Net. Close it and search again.".to_string(),
        _ => format!("Could not use the network ({e})"),
    })?;
    let failed = |e: std::io::Error| format!("Could not search the network ({e})");
    sock.set_broadcast(true).map_err(failed)?;
    sock.set_read_timeout(Some(Duration::from_millis(100))).map_err(failed)?;
    let start = Instant::now();
    let mut asked = 0;
    let mut buf = [0u8; 1500];
    while start.elapsed() < time {
        // Ask twice, in case the first is lost.
        if asked < 2 && start.elapsed() >= time / 3 * asked {
            asked += 1;
            sock.send_to(b"Art-Net\0\x00\x20\x00\x0e\x00\x00", to).map_err(failed)?;
        }
        if let Ok((n, who)) = sock.recv_from(&mut buf) {
            if let Some(b) = read_reply(&buf[..n], who) {
                found(b);
            }
        }
    }
    Ok(())
}

fn read_reply(p: &[u8], who: SocketAddr) -> Option<NetBox> {
    if p.len() < 194 || !p.starts_with(b"Art-Net\0\x00\x21") {
        return None;
    }
    let (short, long) = (clean(&p[26..44]), clean(&p[44..108]));
    let name = [long, short].into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| "Art-Net box".into());
    // The first socket that sends DMX out.
    let socket = (0..4).find(|i| p[174 + i] & 0x80 != 0)?;
    let universe = u16::from(p[18] & 0x7F) << 8 | u16::from(p[19] & 0x0F) << 4 | u16::from(p[190 + socket] & 0x0F);
    Some(NetBox { host: who.ip().to_string(), name, universe })
}

/// Text from a device, up to its first zero, without anything odd in it.
fn clean(b: &[u8]) -> String {
    let b = b.split(|&c| c == 0).next().unwrap_or_default();
    String::from_utf8_lossy(b).chars().filter(|c| !c.is_control() && *c != '\u{FFFD}').take(48).collect::<String>().trim().into()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Pretends these adapters are plugged in, and no others.
    pub(crate) fn plug_in(shared: &Shared, ports: &[&str]) {
        lock(&shared.devices).ports = ports.iter().map(|id| Port { id: id.to_string(), name: "FT232R USB UART".into(), usb: true, likely: true }).collect();
    }
    use serialport::UsbPortInfo;
    #[cfg(unix)]
    use std::io::{Read, Write};

    fn usb(vid: u16, product: &str) -> Port {
        let info = UsbPortInfo { vid, pid: 0x6001, serial_number: None, manufacturer: None, product: Some(product.into()) };
        Port::new("COM3".into(), SerialPortType::UsbPort(info))
    }

    #[test]
    fn adapters_are_told_from_other_devices() {
        let p = usb(FTDI, "USB Serial Port (COM3)");
        assert_eq!((p.likely, p.label().as_str()), (true, "COM3  USB Serial Port"));
        assert!(usb(0x1234, "My DMX thing").likely);
        assert!(!usb(0x2341, "Arduino Uno").likely);
        let own = Port::new("COM1".into(), SerialPortType::Unknown);
        assert_eq!((own.usb, own.likely, own.label().as_str()), (false, false, "COM1"));
    }

    #[test]
    fn only_a_real_answer_counts_as_a_pro() {
        let reply = [0x7E, 3, 5, 0, 44, 1, 9, 1, 40, 0xE7];
        assert!(has_reply(&reply));
        assert!(has_reply(&[&[0, 0x7E, 9][..], &reply].concat()));
        assert!(!has_reply(&reply[..9]));
        assert!(!has_reply(&[0x7E, 3, 2, 0, 0, 0, 0xE7, 0, 0, 0, 0]), "an echo");
        assert!(!has_reply(&[0; 64]));
    }

    #[cfg(unix)]
    #[test]
    fn a_pro_is_recognised_and_a_silent_adapter_is_not() {
        let (mut pc, mut adapter) = serialport::TTYPort::pair().unwrap();
        assert!(!answers(&mut pc));
        adapter.set_timeout(Duration::from_secs(2)).unwrap();
        // Whatever the first question left behind.
        let mut q = [0; 7];
        adapter.read_exact(&mut q).unwrap();
        let t = std::thread::spawn(move || {
            adapter.read_exact(&mut q).unwrap();
            adapter.write_all(&[0x7E, 3, 5, 0, 44, 1, 9, 1, 40, 0xE7]).unwrap();
            adapter
        });
        assert!(answers(&mut pc));
        t.join().unwrap();
    }

    fn reply() -> Vec<u8> {
        let mut p = vec![0; 239];
        p[..10].copy_from_slice(b"Art-Net\0\x00\x21");
        (p[18], p[19]) = (1, 2);
        p[26..30].copy_from_slice(b"Node");
        p[44..56].copy_from_slice(b"Stage\x07 left\0");
        (p[173], p[175], p[191]) = (2, 0x80, 3);
        p
    }

    #[test]
    fn boxes_answer_a_search() {
        let node = UdpSocket::bind("127.0.0.1:0").unwrap();
        let to = node.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut b = [0; 100];
            let (n, who) = node.recv_from(&mut b).unwrap();
            assert_eq!(&b[..n], b"Art-Net\0\x00\x20\x00\x0e\x00\x00");
            node.send_to(b"rubbish", who).unwrap();
            node.send_to(&reply(), who).unwrap();
        });
        let mut found = vec![];
        search_on("127.0.0.1:0".parse().unwrap(), to, Duration::from_millis(600), |b| found.push(b)).unwrap();
        assert_eq!(found, [NetBox { host: "127.0.0.1".into(), name: "Stage left".into(), universe: 0x123 }]);
    }

    #[test]
    fn odd_replies_are_ignored() {
        let who = "10.0.0.9:6454".parse().unwrap();
        assert_eq!(read_reply(&reply()[..193], who), None);
        let mut inputs_only = reply();
        inputs_only[175] = 0x40;
        assert_eq!(read_reply(&inputs_only, who), None);
    }
}
