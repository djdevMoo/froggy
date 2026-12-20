//! Last.fm and LRCLIB against a local stand-in server; nothing leaves the PC.

use froggy_lib::lastfm::{self, Account, Play};
use froggy_lib::library::{db, lyrics, models::Track};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver};

/// Answers one request per entry and reports "<request line>\n<body>".
fn server(replies: Vec<(u16, &'static str)>) -> (String, Receiver<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for (status, body) in replies {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut first, mut len) = (String::new(), 0);
            r.read_line(&mut first).unwrap();
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut b = vec![0; len];
            r.read_exact(&mut b).unwrap();
            tx.send(format!("{first}{}", String::from_utf8_lossy(&b))).unwrap();
            write!(s, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    (base, rx)
}

#[test]
fn lastfm_sign_in_and_offline_queue() {
    let (base, seen) = server(vec![
        (200, r#"{"token":"tok123"}"#),
        (403, r#"{"error":14,"message":"This token has not been authorized"}"#),
        (200, r#"{"session":{"name":"me","key":"sess","subscriber":0}}"#),
        (200, r#"{"error":11,"message":"Service Offline"}"#),
        (200, r#"{"scrobbles":{}}"#),
        (200, r#"{"scrobbles":{}}"#),
    ]);
    let mut acc = Account { api_key: "key".into(), secret: "shh".into(), ..Default::default() };
    let (token, url) = lastfm::begin(&base, &acc).ok().unwrap();
    assert_eq!(url, "https://www.last.fm/api/auth/?api_key=key&token=tok123");
    acc.token = token;
    assert!(lastfm::finish(&base, &acc).err().unwrap().message().contains("not been authorized"));
    let (key, name) = lastfm::finish(&base, &acc).ok().unwrap();
    assert_eq!((key.as_str(), name.as_str()), ("sess", "me"));
    acc.session_key = key;

    let conn = rusqlite::Connection::open_in_memory().unwrap();
    db::init(&conn).unwrap();
    for i in 1..=2 {
        let p = Play { artist: "Björk & Co".into(), title: format!("T{i}"), album: "A".into(), duration: 200, timestamp: i };
        db::queue_scrobble(&conn, &p).unwrap();
    }
    assert!(!lastfm::flush(&conn, &base, &acc), "service offline");
    assert_eq!(db::pending_scrobbles(&conn).unwrap().len(), 2, "nothing lost");
    assert!(lastfm::flush(&conn, &base, &acc));
    assert!(db::pending_scrobbles(&conn).unwrap().is_empty());

    let requests: Vec<String> = seen.try_iter().collect();
    let scrobble = &requests[4];
    for part in ["method=track.scrobble", "Bj%C3%B6rk", "%26", "track=T1", "timestamp=1", "sk=sess", "api_sig=", "format=json"] {
        assert!(scrobble.contains(part), "{part} missing in {scrobble}");
    }
    assert!(requests.iter().all(|r| !r.contains("shh")), "the secret is never sent");
}

#[test]
fn lyrics_lookup() {
    let (base, seen) = server(vec![
        (200, r#"{"syncedLyrics":"[00:01.00]Hi","plainLyrics":"Hi"}"#),
        (404, r#"{"code":404}"#),
        (404, r#"{"code":404}"#),
        (200, r#"{"syncedLyrics":null,"plainLyrics":"Found"}"#),
    ]);
    let mut t = Track {
        id: 1, path: r"C:\x.mp3".into(), title: "A & B".into(), artist: "Ö".into(), album: "C".into(), album_id: 1,
        track_no: None, disc_no: None, duration_ms: 61_900, codec: "MP3".into(), cover_path: None,
    };
    assert_eq!(lyrics::online(&base, &t).unwrap().as_deref(), Some("[00:01.00]Hi"));
    assert_eq!(lyrics::online(&base, &t).unwrap(), None);
    t.artist = "Daft; Guest".into();
    assert_eq!(lyrics::online(&base, &t).unwrap().as_deref(), Some("Found"));
    let all: Vec<String> = seen.try_iter().collect();
    assert!(all[2].contains("artist_name=Daft&") && all[3].contains("artist_name=Daft%2C%20Guest&"), "{all:?}");
    let r = &all[0];
    assert!(r.contains("track_name=A%20%26%20B") && r.contains("duration=61"), "{r}");
}
