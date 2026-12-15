use super::*;
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;

#[test]
fn passive_ports() {
    assert_eq!(
        pasv_port(227, "227 Entering Passive Mode (10,0,0,1,195,80)."),
        Some(195 * 256 + 80)
    );
    assert_eq!(pasv_port(227, "227 =10,0,0,1,4,1"), Some(1025));
    assert_eq!(pasv_port(227, "227 Passive v2 (10,0,0,1,4,1)"), Some(1025));
    assert_eq!(
        pasv_port(229, "229 Entering Extended Passive Mode (|||6446|)"),
        Some(6446)
    );
    assert_eq!(pasv_port(500, "500 nope"), None);
}

#[test]
fn ascii_line_endings() {
    let (mut cr, mut out) = (false, Vec::new());
    to_crlf(b"a\nb\r", &mut cr, &mut out);
    assert_eq!(out, b"a\r\nb\r");
    to_crlf(b"\nc\n", &mut cr, &mut out);
    assert_eq!(out, b"\nc\r\n", "a CRLF split across two chunks stays CRLF");
}

#[test]
fn wildcard_patterns() {
    assert!(
        wildcard_match(b"*.TXT", b"a.txt")
            && wildcard_match(b"f?o*", b"foo.bar")
            && !wildcard_match(b"*.txt", b"a.txt.bak")
    );
}

#[test]
fn console_accepts_invalid_utf8() {
    assert_eq!(Console.write(b"B\xfccher\n").unwrap(), 7);
}

#[test]
fn script_lines() {
    let script = b"\xef\xbb\xbfopen h\r\nput B\xfccher.txt\r\nbye";
    let mut f = Ftp::new(Box::new(io::Cursor::new(script.to_vec())), false);
    assert_eq!(
        f.ask("").as_deref(),
        Some("open h"),
        "BOM and CRLF are stripped"
    );
    let line = f.ask("").expect("a non-UTF-8 line must not end the script");
    assert!(line.starts_with("put B"), "got {line:?}");
    assert_eq!(
        f.ask("").as_deref(),
        Some("bye"),
        "last line without newline"
    );
    assert_eq!(f.ask(""), None);
}

#[test]
fn flags() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut f = Ftp::new(Box::new(io::empty()), false);
    let CommandLine { script, host } = f
        .parse_args(args(&[
            "-inv",
            "-a",
            "-s:x y.txt",
            "-w:10",
            "-x:1",
            "host",
            "21",
        ]))
        .unwrap();
    assert_eq!(
        (script.as_deref(), host),
        (Some("x y.txt"), args(&["host", "21"]))
    );
    assert!(!f.prompt && !f.autologin && !f.verbose && f.buffer_size == 10);
    assert!(
        Ftp::new(Box::new(io::empty()), false)
            .parse_args(args(&["-?"]))
            .is_none()
    );
    let unknown = Ftp::new(Box::new(io::empty()), false).parse_args(args(&["-p", "host"]));
    assert!(
        unknown.is_none(),
        "like ftp.exe, unknown flags such as -p show the usage"
    );
}

/// Ftp wired to a local socket; returns the server end. `input` feeds prompts.
fn connected(input: &str) -> (Ftp, TcpStream) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let c = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let mut f = Ftp::new(Box::new(io::Cursor::new(input.to_string())), false);
    f.control = Some(BufReader::new(c));
    (f, l.accept().unwrap().0)
}

/// Minimal FTP server: passive data, `files` as (name, content).
/// `RETR stall` opens the data connection but never sends data or a final reply.
fn fake(s: TcpStream, files: Vec<(&'static str, &'static str)>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut r = BufReader::new(s);
        let mut data = None;
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                return;
            }
            let line = line.trim_end();
            let (command, arg) = line.split_once(' ').unwrap_or((line, ""));
            let reply = match command {
                "PASV" => {
                    let l = TcpListener::bind("127.0.0.1:0").unwrap();
                    let p = l.local_addr().unwrap().port();
                    data = Some(l);
                    format!("227 ok (127,0,0,1,{},{})", p >> 8, p & 255)
                }
                "RETR" if arg == "stall" => {
                    r.get_mut().write_all(b"150 ok\r\n").unwrap();
                    let _data = data.take().unwrap().accept().unwrap();
                    // Hold everything open until the client gives up.
                    r.read_line(&mut String::new()).ok();
                    return;
                }
                "RETR" | "NLST" => match files.iter().find(|f| f.0 == arg) {
                    Some((_, body)) => {
                        r.get_mut().write_all(b"150 ok\r\n").unwrap();
                        let (mut d, _) = data.take().unwrap().accept().unwrap();
                        d.write_all(body.as_bytes()).unwrap();
                        "226 done".into()
                    }
                    None => "550 not found".into(),
                },
                _ => "200 ok".into(),
            };
            r.get_mut()
                .write_all(format!("{reply}\r\n").as_bytes())
                .unwrap();
        }
    })
}

fn tmpdir(name: &str) -> PathBuf {
    let d = env::temp_dir().join(format!("ftp-test-{name}-{}", process::id()));
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn downloads() {
    let (mut f, s) = connected("");
    let files = vec![
        ("a", "new"),
        (
            "*",
            "../evil.txt\r\n/abs.txt\r\nC:\\evil\\drive.txt\r\nsub/ok.txt\r\n",
        ),
        ("C:\\evil\\drive.txt", "drive"),
        ("../evil.txt", "evil"),
        ("/abs.txt", "abs"),
        ("sub/ok.txt", "ok"),
    ];
    let srv = fake(s, files);
    f.prompt = false;
    let dir = tmpdir("get");
    let work = dir.join("work");
    fs::create_dir_all(work.join("sub")).unwrap();
    let x = work.join("x");
    fs::write(&x, "keep").unwrap();
    fs::write(work.join("x.part"), "mine").unwrap();

    f.get("RETR missing".into(), x.to_str().unwrap());
    let after_550 = fs::read_to_string(&x).unwrap();
    assert_eq!(
        after_550, "keep",
        "a failed get must not touch the local file"
    );
    f.get("RETR a".into(), x.to_str().unwrap());
    assert_eq!(fs::read_to_string(&x).unwrap(), "new");
    assert_eq!(fs::read_to_string(work.join("x.part")).unwrap(), "mine");

    env::set_current_dir(&work).unwrap(); // Only this test depends on the cwd.
    f.exec("mget *");
    assert_eq!(fs::read_to_string(work.join("evil.txt")).unwrap(), "evil");
    assert_eq!(fs::read_to_string(work.join("abs.txt")).unwrap(), "abs");
    assert_eq!(fs::read_to_string(work.join("drive.txt")).unwrap(), "drive");
    let kept = fs::read_to_string(work.join("sub/ok.txt")).unwrap();
    assert_eq!(
        kept, "ok",
        "names inside the cwd keep their directory, like ftp.exe"
    );
    assert!(
        !dir.join("evil.txt").exists(),
        "server names must not escape the cwd"
    );
    drop(f);
    srv.join().unwrap();
}

#[test]
fn stalled_transfer_times_out() {
    let (mut f, s) = connected("");
    let srv = fake(s, vec![]);
    f.timeout = Duration::from_millis(300);
    let control = f.control.as_ref().unwrap().get_ref();
    control.set_read_timeout(Some(f.timeout)).unwrap(); // As `open` does.
    let local = tmpdir("stall").join("x");
    f.get("RETR stall".into(), local.to_str().unwrap());
    assert!(
        f.control.is_none(),
        "a silent server must not block forever"
    );
    srv.join().unwrap();
}

#[test]
fn replies() {
    let (mut f, mut s) = connected("");
    s.write_all(
        b"junk line\r\n\r\n220 ready\r\n230-multi\r\n 230 not the end\r\n230\r\n331 next\r\n",
    )
    .unwrap();
    let ready = Reply {
        code: 220,
        text: "220 ready\n".into(),
    };
    assert_eq!(f.reply(), ready);
    assert_eq!(f.reply().code, 230);
    assert_eq!(f.reply().code, 331);
}
