//! Console frontend and dedicated host, for operators and unattended tests.
use delivery::{DISCOVERY, Host, Library, Play, Result, Source, Transfer, discover, slot};
use serde_json::json;
use std::{
    io::Write,
    net::{Ipv4Addr, SocketAddrV4},
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

const HELP: &str = "rubrix inspect PACKAGE | install PACKAGE --yes | list | storage | clear | remove ID --yes
rubrix play ID [--ticks N] | host ID [--lan | --bind IP] [--port N] [--seats N] [--rooms N]
rubrix serve PACKAGE --yes [host options] | discover [--local] | join INVITATION --yes [--room N]
PACKAGE may be a .rbix, directory or HTTPS installation link. --data DIR chooses the library.
For unattended tests use --ticks N without a window or add --away for silent offscreen play.
The host defaults to loopback. --seconds N ends it after the interval.";
fn run() -> Result<()> {
    let start = Instant::now();
    let mut args = std::env::args().skip(1);
    let Some(action) = args.next() else {
        println!("{HELP}");
        return Ok(());
    };
    if action == "--help" {
        println!("{HELP}");
        return Ok(());
    }
    let mut play = Play::default();
    let mut host = Host::default();
    let (mut value, mut data, mut yes, mut seconds, mut local) = (None, None, false, 0u64, false);
    let mut after = None;
    while let Some(a) = args.next() {
        let mut next = || args.next().ok_or("Missing option value");
        match a.as_str() {
            "--data" => data = Some(PathBuf::from(next()?)),
            "--yes" => yes = true,
            "--bind" => host.bind = next()?.parse()?,
            "--lan" => host.bind = Ipv4Addr::UNSPECIFIED,
            "--local" => local = true,
            "--quiet" => host.discovery = None,
            "--discovery" => host.discovery = Some(next()?.parse()?),
            "--port" => host.port = next()?.parse()?,
            "--seats" => host.capacity = next()?.parse()?,
            "--rooms" => host.rooms = next()?.parse()?,
            "--room" => play.room = next()?.parse()?,
            "--bytes-per-second" => host.speed = next()?.parse()?,
            "--seconds" => seconds = next()?.parse()?,
            "--ticks" => play.ticks = next()?.parse()?,
            "--away" => play.away = true,
            "--capture" => play.capture = Some(next()?.into()),
            "--pause-after" => after = Some(next()?.parse::<u64>()?),
            _ if !a.starts_with('-') && value.is_none() => value = Some(a),
            _ => return Err(format!("Unknown option {a}").into()),
        }
    }
    let lib = Library::standard(data)?;
    let arg = || value.as_deref().ok_or("Specify a file, link or installed game ID.");
    let consent = || if yes { Ok(()) } else { Err("Review with inspect first. Add --yes to confirm.") };
    let mut room = None;
    let r = match action.as_str() {
        "list" => {
            for r in lib.list()? {
                println!("{}", json!({"slot":slot(&r),"game":r.game,"signer":r.signer}))
            }
            return Ok(());
        }
        "clear" => return lib.clear(),
        "storage" => {
            let (live, cache) = lib.storage()?;
            println!("{}", json!({"installed":live,"cache":cache}));
            return Ok(());
        }
        "discover" => {
            let target = if local { Ipv4Addr::LOCALHOST } else { Ipv4Addr::BROADCAST };
            println!("{}", json!(discover(SocketAddrV4::new(target, host.discovery.unwrap_or(DISCOVERY)))?));
            return Ok(());
        }
        "inspect" | "serve" | "join" | "install" => {
            let preview = Source::parse(arg()?)?.inspect()?;
            let r = &preview.release;
            println!(
                "{}",
                json!({"title":r.game.title,"creator":r.game.creator,"version":r.game.version,"signer":r.signer,"slot":slot(r),"bytes":r.total(),"missing":lib.missing(r),"ms":start.elapsed().as_millis()})
            );
            if action == "inspect" {
                return Ok(());
            }
            consent()?;
            if action == "join" && preview.room.is_none() {
                return Err("Expected a join invitation.".into());
            }
            let transfer = Transfer {
                graphics: action == "join" && (play.ticks == 0 || play.away || play.capture.is_some()),
                joining: action == "join",
                ..Default::default()
            };
            let p = lib.install(&preview, &transfer, |p| {
                if after.is_some_and(|n| p.fetched >= n) {
                    transfer.cancel()
                }
            })?;
            println!(
                "{}",
                json!({"installed":slot(r),"fetched":p.fetched,"resumed":p.resumed,"install_ms":start.elapsed().as_secs_f64()*1000.})
            );
            if action == "install" {
                return Ok(());
            }
            room = preview.room;
            preview.release
        }
        "remove" => {
            consent()?;
            return lib.remove(&lib.select(arg()?)?);
        }
        "host" | "play" => lib.select(arg()?)?,
        _ => return Err(HELP.into()),
    };
    if matches!(action.as_str(), "host" | "serve") {
        let mut server = lib.host(&r, &host)?;
        let info = server.server.as_ref().ok_or("Missing server")?;
        println!(
            "{}",
            json!({"link":info.link,"discovery":info.discovery,"rooms":host.rooms,"seats":host.capacity,"ready_ms":start.elapsed().as_millis()})
        );
        std::io::stdout().flush()?;
        let ready = Instant::now();
        while seconds == 0 || ready.elapsed().as_secs() < seconds {
            if server.ended()? {
                return Err("The session ended early.".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    } else {
        let at = start.elapsed().as_secs_f64() * 1000.;
        let mut child = lib.play(&r, room.as_ref(), &play)?;
        child.finish(Duration::from_secs(if play.ticks > 0 { 120 + play.ticks.min(86400) } else { 604800 }), None)?;
        println!(
            "{}",
            json!({"events":child.events,"before_play_ms":at,"total_ms":start.elapsed().as_secs_f64()*1000.})
        );
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", json!({"error":e.to_string()}));
            ExitCode::FAILURE
        }
    }
}
