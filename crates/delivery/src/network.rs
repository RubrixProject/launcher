//! Discovery never chooses a download URL or an executable. A direct link
//! authenticates the offer, including its QUIC certificate and package pin.
use super::*;
use std::io::BufReader;
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::AtomicUsize;

#[derive(Clone, Debug)]
pub struct Room {
    pub address: SocketAddrV4,
    pub invite: String,
    pub count: u16,
    pub capacity: u16,
    pub manifest_hash: String,
}
fn request(addr: SocketAddrV4, what: &str, limit: usize) -> Result<(TcpStream, usize)> {
    let mut s = TcpStream::connect_timeout(&addr.into(), TIMEOUT)?;
    s.set_read_timeout(Some(TIMEOUT))?;
    s.set_write_timeout(Some(TIMEOUT))?;
    writeln!(s, "RBIX0 {what}")?;
    let mut size = [0; 4];
    s.read_exact(&mut size)?;
    let n = u32::from_le_bytes(size) as usize;
    if n == 0 || n > limit {
        return Err("Invalid response size from host.".into());
    }
    Ok((s, n))
}
fn record(addr: SocketAddrV4, what: &str, limit: usize) -> Result<Vec<u8>> {
    let (mut s, n) = request(addr, what, limit)?;
    let mut bytes = vec![0; n];
    let deadline = Instant::now() + TIMEOUT;
    let mut dst = bytes.as_mut_slice();
    while !dst.is_empty() {
        let left = deadline.checked_duration_since(Instant::now()).ok_or("The host timed out.")?;
        s.set_read_timeout(Some(left))?;
        let n = s.read(dst)?;
        if n == 0 {
            return Err("The host sent an incomplete record.".into());
        }
        dst = &mut dst[n..];
    }
    Ok(bytes)
}
impl Room {
    pub fn fetch(address: SocketAddrV4, pin: &str) -> Result<Self> {
        let data = record(address, "OFFER", 256)?;
        if hash(&data) != pin {
            return Err("The session changed. Ask the host for a new invitation.".into());
        }
        let parts: Vec<_> = std::str::from_utf8(&data)?.split(' ').collect();
        let ["RBIX0", port, cert, rooms, seats, manifest] = parts.as_slice() else {
            return Err("Unknown session version.".into());
        };
        let (port, count, capacity) = (port.parse::<u16>()?, rooms.parse()?, seats.parse()?);
        if port == 0
            || !digest(cert)
            || !digest(manifest)
            || !(1..=64).contains(&count)
            || !(1..=64).contains(&capacity)
        {
            return Err("Invalid room information.".into());
        }
        Ok(Self {
            address,
            invite: format!("{}:{port}#{cert}", address.ip()),
            count,
            capacity,
            manifest_hash: manifest.to_string(),
        })
    }
    pub fn manifest(&self) -> Result<Release> {
        let bytes = record(self.address, "MANIFEST", package_format::LIMIT)?;
        if hash(&bytes) != self.manifest_hash {
            return Err("The host changed the game. Request a fresh invitation.".into());
        }
        Ok(Release::parse(&bytes)?)
    }
    pub(crate) fn reader(&self, blob: &Blob, offset: u64) -> Result<Box<dyn Read>> {
        let size = blob.1 as usize - offset as usize;
        let (s, n) = request(self.address, &format!("GET {} {offset}", blob.0), size)?;
        if n != size {
            return Err("The host offered only part of a file.".into());
        }
        Ok(Box::new(s))
    }
}
/// Ask only on explicit request. No automatic connections to responders.
pub fn discover(target: SocketAddrV4) -> Result<Vec<(String, String)>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    socket.send_to(b"RBIX0?", target)?;
    let until = Instant::now() + Duration::from_millis(850);
    let mut result = std::collections::BTreeMap::new();
    let mut buf = [0; 256];
    while Instant::now() < until && result.len() < 64 {
        socket.set_read_timeout(Some(until.saturating_duration_since(Instant::now()).max(Duration::from_millis(1))))?;
        let (n, from) = match socket.recv_from(&mut buf) {
            Ok(v) => v,
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => break,
            Err(e) => return Err(e.into()),
        };
        let Ok(line) = std::str::from_utf8(&buf[..n]) else { continue };
        let Some(rest) = line.strip_prefix("RBIX0!") else { continue };
        let mut words = rest.splitn(3, ' ');
        if let (Some(port), Some(pin), Some(title)) = (words.next(), words.next(), words.next()) {
            let link = format!("rubrix://join/{}:{port}/{pin}", from.ip());
            if from.port() == target.port()
                && Source::parse(&link).is_ok()
                && title.len() <= 100
                && !title.chars().any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
            {
                result.insert(link, title.to_owned());
            }
        }
    }
    Ok(result.into_iter().collect())
}
struct Shared {
    release: Release,
    offer: String,
    objects: PathBuf,
    active: AtomicUsize,
    stop: AtomicBool,
    speed: u64,
}
impl Shared {
    fn answer(&self, mut stream: TcpStream) -> Result<()> {
        // Windows inherits nonblocking mode from the listener. Backpressure must wait.
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let began = Instant::now();
        let mut text = String::new();
        let mut reader = BufReader::new(&stream);
        while text.len() < 100 {
            if began.elapsed() > Duration::from_secs(3) {
                return Err("Request expired".into());
            }
            let mut one = [0];
            reader.read_exact(&mut one)?;
            if one[0] == b'\n' {
                break;
            }
            if !one[0].is_ascii_graphic() && one[0] != b' ' {
                return Err("Bad request".into());
            }
            text.push(char::from(one[0]));
        }
        if text.len() >= 100 {
            return Err("Request too long".into());
        }
        let words = text.split(' ').collect::<Vec<_>>();
        let mut send = |bytes: &[u8]| -> Result<()> {
            stream.write_all(&(bytes.len() as u32).to_le_bytes())?;
            stream.write_all(bytes)?;
            Ok(())
        };
        match words.as_slice() {
            ["RBIX0", "OFFER"] => send(self.offer.as_bytes()),
            ["RBIX0", "MANIFEST"] => send(&self.release.bytes),
            ["RBIX0", "GET", name, start] => {
                let file = self.release.game.files.iter().find(|f| f.0 == *name).ok_or("Unknown object")?;
                let start = start.parse::<u32>()?;
                let left = file.1.checked_sub(start).ok_or("Invalid offset")?;
                let mut f = local(&self.objects.join(&file.0))?;
                f.seek(SeekFrom::Start(start.into()))?;
                stream.write_all(&left.to_le_bytes())?;
                let mut buf = [0; 32768];
                let mut sent = 0;
                let start = Instant::now();
                while sent < left && !self.stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(180) {
                    let n = buf.len().min((left - sent) as usize);
                    f.read_exact(&mut buf[..n])?;
                    sent += n as u32;
                    if self.speed != 0 {
                        let due = Duration::from_secs_f64(sent as f64 / self.speed as f64);
                        thread::sleep(due.saturating_sub(start.elapsed()).min(Duration::from_millis(200)));
                    }
                    stream.write_all(&buf[..n])?;
                }
                Ok(())
            }
            _ => Err("Unknown request".into()),
        }
    }
}
pub struct Server {
    pub link: String,
    pub discovery: Option<u16>,
    shared: Arc<Shared>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Server {
    pub(crate) fn open(lib: &Library, release: &Release, host: &Host, invite: &str) -> Result<Self> {
        let (addr, cert) = invite.split_once('#').ok_or("Missing session fingerprint")?;
        let port = addr.parse::<SocketAddrV4>()?.port();
        if !digest(cert) {
            return Err("Missing server certificate".into());
        }
        let listener = TcpListener::bind((host.bind, host.port))?;
        let tcp = listener.local_addr()?.port();
        let offer = format!("RBIX0 {port} {cert} {} {} {}", host.rooms, host.capacity, hash(&release.bytes));
        let pin = hash(offer.as_bytes());
        let reply = format!("RBIX0!{tcp} {pin} {}", release.game.title);
        let udp = host.discovery.and_then(|p| UdpSocket::bind((host.bind, p)).ok());
        let discovery = udp.as_ref().and_then(|s| Some(s.local_addr().ok()?.port()));
        if let Some(s) = &udp {
            s.set_nonblocking(true)?;
        }
        listener.set_nonblocking(true)?;
        let shared = Arc::new(Shared {
            release: release.clone(),
            offer,
            objects: lib.objects(),
            active: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
            speed: host.speed,
        });
        let state = shared.clone();
        let worker = thread::spawn(move || {
            let mut buf = [0; 32];
            let mut last = None;
            while !state.stop.load(Ordering::Relaxed) {
                if let Some(udp) = &udp
                    && let Ok((6, SocketAddr::V4(from))) = udp.recv_from(&mut buf)
                    && &buf[..6] == b"RBIX0?"
                    && (from.ip().is_loopback() || from.ip().is_private() || from.ip().is_link_local())
                    && last.is_none_or(|t: Instant| t.elapsed() > Duration::from_millis(30))
                {
                    last = Some(Instant::now());
                    let _ = udp.send_to(reply.as_bytes(), from);
                }
                if let Ok((s, _)) = listener.accept() {
                    if state.active.load(Ordering::Relaxed) < 12 {
                        let shared = state.clone();
                        shared.active.fetch_add(1, Ordering::Relaxed);
                        if thread::Builder::new()
                            .spawn(move || {
                                let _ = shared.answer(s);
                                shared.active.fetch_sub(1, Ordering::Relaxed);
                            })
                            .is_err()
                        {
                            state.active.fetch_sub(1, Ordering::Relaxed);
                        }
                    }
                } else {
                    thread::sleep(Duration::from_millis(4))
                }
            }
        });
        let ip = if host.bind.is_unspecified() {
            // Connecting a datagram socket selects an interface. No packet is sent.
            UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
                .and_then(|s| {
                    s.set_broadcast(true)?;
                    s.connect((Ipv4Addr::BROADCAST, DISCOVERY))?;
                    s.local_addr()
                })
                .ok()
                .and_then(|a| match a {
                    SocketAddr::V4(v) if !v.ip().is_unspecified() => Some(*v.ip()),
                    _ => None,
                })
                .unwrap_or(Ipv4Addr::LOCALHOST)
        } else {
            host.bind
        };
        Ok(Self { link: format!("rubrix://join/{ip}:{tcp}/{pin}"), discovery, shared, worker: Some(worker) })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
