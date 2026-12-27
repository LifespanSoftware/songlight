//! Sends DMX over USB or the network.
use crate::model::{Output, OutputKind};
use serialport::{ClearBuffer, DataBits, FlowControl, Parity, SerialPort, StopBits};
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Status {
    #[default]
    Preview,
    Sending(String),
    Problem(String),
}

#[derive(Default)]
pub struct Sender {
    current: Option<Output>,
    link: Option<Link>,
    problem: String,
    retry_at: Option<Instant>,
    sequence: u8,
    cid: [u8; 16],
}

enum Link {
    Serial(Box<dyn SerialPort>),
    Net(UdpSocket, SocketAddr),
}

impl Sender {
    pub fn send(&mut self, out: &Output, data: &[u8; 512]) -> Status {
        if self.current.as_ref() != Some(out) {
            self.let_go();
            self.current = Some(out.clone());
            self.retry_at = None;
        }
        if out.kind == OutputKind::Preview {
            return Status::Preview;
        }
        if self.link.is_none() {
            if self.retry_at.is_some_and(|t| Instant::now() < t) {
                return Status::Problem(self.problem.clone());
            }
            match open(out) {
                Ok(l) => self.link = Some(l),
                Err(e) => return self.fail(e),
            }
        }
        self.sequence = self.sequence.wrapping_add(1);
        match self.write(out, data) {
            Ok(where_to) => Status::Sending(where_to),
            Err(e) => {
                self.link = None;
                self.fail(e)
            }
        }
    }

    /// Turns the lights off on the device being left. They would hold their last colour.
    fn let_go(&mut self) {
        if let Some(old) = self.current.take() {
            for _ in 0..2 {
                if self.link.is_none() {
                    break;
                }
                self.sequence = self.sequence.wrapping_add(1);
                if self.write(&old, &[0; 512]).is_err() {
                    break;
                }
            }
        }
        self.link = None;
    }

    fn fail(&mut self, e: String) -> Status {
        self.problem = e.clone();
        self.retry_at = Some(Instant::now() + Duration::from_secs(2));
        Status::Problem(e)
    }

    fn write(&mut self, out: &Output, data: &[u8; 512]) -> Result<String, String> {
        match self.link.as_mut().unwrap() {
            Link::Serial(port) => {
                let sent = if out.kind == OutputKind::DmxPro {
                    port.write_all(&pro_packet(data)).map_err(|e| e.to_string())
                } else {
                    open_dmx_frame(port.as_mut(), data)
                };
                sent.map_err(|e| format!("Lost the USB adapter on {} ({e})", out.port))?;
                Ok(out.port.clone())
            }
            Link::Net(sock, to) => {
                let packet = if out.kind == OutputKind::ArtNet {
                    artnet_packet(data, out.universe, self.sequence)
                } else {
                    if self.cid == [0; 16] {
                        self.cid = make_cid();
                    }
                    sacn_packet(data, out.universe, self.sequence, &self.cid)
                };
                sock.send_to(&packet, *to).map_err(|e| format!("Network send failed ({e})"))?;
                Ok(format!("{}, universe {}", to.ip(), out.universe))
            }
        }
    }
}

fn open(out: &Output) -> Result<Link, String> {
    match out.kind {
        OutputKind::OpenDmx | OutputKind::DmxPro => {
            if out.port.is_empty() {
                return Err("Choose which USB port the adapter is on".into());
            }
            let baud = if out.kind == OutputKind::OpenDmx { 250_000 } else { 57_600 };
            let port = serialport::new(&out.port, baud)
                .data_bits(DataBits::Eight)
                .parity(Parity::None)
                .stop_bits(StopBits::Two)
                .flow_control(FlowControl::None)
                .timeout(Duration::from_millis(500))
                .open()
                .map_err(|e| format!("Could not open {} ({e})", out.port))?;
            let _ = port.clear(ClearBuffer::All);
            Ok(Link::Serial(port))
        }
        OutputKind::ArtNet | OutputKind::Sacn => {
            let to = destination(out)?;
            let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("Could not use the network ({e})"))?;
            let _ = sock.set_broadcast(true);
            Ok(Link::Net(sock, to))
        }
        OutputKind::Preview => unreachable!(),
    }
}

fn destination(out: &Output) -> Result<SocketAddr, String> {
    let host = out.host.trim();
    let port = if out.kind == OutputKind::ArtNet { 6454 } else { 5568 };
    if host.is_empty() {
        let [hi, lo] = out.universe.to_be_bytes();
        let ip = if out.kind == OutputKind::ArtNet { Ipv4Addr::BROADCAST } else { Ipv4Addr::new(239, 255, hi, lo) };
        return Ok(SocketAddr::from((ip, port)));
    }
    (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.find(|a| a.is_ipv4()))
        .ok_or_else(|| format!("Could not find \"{host}\" on the network"))
}

/// Simple adapters have no processor, so the PC makes the DMX signal itself:
/// a break, a short gap, then the start code and 512 channels.
fn open_dmx_frame(port: &mut dyn SerialPort, data: &[u8; 512]) -> Result<(), String> {
    let e = |e: serialport::Error| e.to_string();
    port.set_break().map_err(e)?;
    std::thread::sleep(Duration::from_micros(200));
    port.clear_break().map_err(e)?;
    std::thread::sleep(Duration::from_micros(20));
    let mut frame = [0u8; 513];
    frame[1..].copy_from_slice(data);
    let start = Instant::now();
    port.write_all(&frame).map_err(|e| e.to_string())?;
    // 513 slots of 44 microseconds. The next break must not cut this frame short.
    if let Some(rest) = Duration::from_micros(24_000).checked_sub(start.elapsed()) {
        std::thread::sleep(rest);
    }
    Ok(())
}

pub fn pro_packet(data: &[u8; 512]) -> Vec<u8> {
    let len = 513u16.to_le_bytes();
    let mut p = vec![0x7E, 6, len[0], len[1], 0];
    p.extend_from_slice(data);
    p.push(0xE7);
    p
}

pub fn artnet_packet(data: &[u8; 512], universe: u16, sequence: u8) -> Vec<u8> {
    let mut p = b"Art-Net\0".to_vec();
    p.extend([0x00, 0x50, 0, 14, sequence.max(1), 0]);
    p.extend((universe & 0x7FFF).to_le_bytes());
    p.extend(512u16.to_be_bytes());
    p.extend_from_slice(data);
    p
}

pub fn sacn_packet(data: &[u8; 512], universe: u16, sequence: u8, cid: &[u8; 16]) -> Vec<u8> {
    let flags = |len: usize| (0x7000u16 | len as u16).to_be_bytes();
    let mut p = Vec::with_capacity(638);
    // Root layer
    p.extend([0x00, 0x10, 0x00, 0x00]);
    p.extend(b"ASC-E1.17\0\0\0");
    p.extend(flags(638 - 16));
    p.extend([0, 0, 0, 4]);
    p.extend(cid);
    // Framing layer
    p.extend(flags(638 - 38));
    p.extend([0, 0, 0, 2]);
    let mut name = [0u8; 64];
    name[..9].copy_from_slice(b"SongLight");
    p.extend(name);
    p.extend([100, 0, 0, sequence, 0]);
    p.extend(universe.to_be_bytes());
    // Data layer
    p.extend(flags(638 - 115));
    p.extend([0x02, 0xA1, 0, 0, 0, 1]);
    p.extend(513u16.to_be_bytes());
    p.push(0);
    p.extend_from_slice(data);
    p
}

fn make_cid() -> [u8; 16] {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1);
    let mut id = (t ^ ((std::process::id() as u128) << 96)).to_be_bytes();
    id[6] = id[6] & 0x0F | 0x40;
    id[8] = id[8] & 0x3F | 0x80;
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> [u8; 512] {
        let mut d = [0; 512];
        d[0] = 11;
        d[511] = 99;
        d
    }

    #[test]
    fn packets_match_their_specs() {
        let pro = pro_packet(&data());
        assert_eq!((pro.len(), &pro[..6], pro[516], pro[517]), (518, &[0x7E, 6, 1, 2, 0, 11][..], 99, 0xE7));

        let art = artnet_packet(&data(), 0x0102, 5);
        assert_eq!(art.len(), 530);
        assert_eq!(&art[8..19], &[0, 0x50, 0, 14, 5, 0, 2, 1, 2, 0, 11]);

        let s = sacn_packet(&data(), 7, 9, &[1; 16]);
        assert_eq!(s.len(), 638);
        assert_eq!(&s[16..18], &[0x72, 0x6E]);
        assert_eq!(&s[38..40], &[0x72, 0x58]);
        assert_eq!((s[108], s[111], &s[113..115]), (100, 9, &[0, 7][..]));
        assert_eq!(&s[115..118], &[0x72, 0x0B, 0x02]);
        assert_eq!((&s[123..125], s[125], s[126], s[637]), (&[2, 1][..], 0, 11, 99));
    }

    #[test]
    fn network_frames_arrive() {
        let rx = UdpSocket::bind("127.0.0.1:6454").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let out = Output { kind: OutputKind::ArtNet, host: "127.0.0.1".into(), universe: 3, ..Default::default() };
        let st = Sender::default().send(&out, &data());
        assert!(matches!(st, Status::Sending(_)), "{st:?}");
        let mut buf = [0; 1000];
        let n = rx.recv(&mut buf).unwrap();
        assert_eq!((n, buf[14], buf[18]), (530, 3, 11));
    }

    #[test]
    fn changing_device_turns_the_old_one_off() {
        let [a, b] = ["127.0.0.2", "127.0.0.3"].map(|ip| {
            let rx = UdpSocket::bind((ip, 6454)).unwrap();
            rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            (rx, Output { kind: OutputKind::ArtNet, host: ip.into(), ..Default::default() })
        });
        let level = |rx: &UdpSocket| {
            let mut buf = [0; 1000];
            rx.recv(&mut buf).map(|_| buf[18]).unwrap()
        };
        let mut s = Sender::default();
        s.send(&a.1, &data());
        assert_eq!(level(&a.0), 11);
        s.send(&b.1, &data());
        assert_eq!((level(&a.0), level(&b.0)), (0, 11));
    }

    #[test]
    fn missing_adapter_is_reported() {
        let out = Output { kind: OutputKind::DmxPro, port: "COM_NOPE".into(), ..Default::default() };
        assert!(matches!(Sender::default().send(&out, &data()), Status::Problem(_)));
    }
}
