//! Runs the FTP code and the engine against a real FTP server.
//!
//! Skipped unless `LARNAX_TEST_FTP=host:port` is set; the server must accept
//! user `xbox`, password `xbox`, and allow writes. Any FTP server will do,
//! e.g. Python's pyftpdlib or a softmodded Xbox.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use larnax_core::engine::{Engine, EngineConfig, Event, FsOp, FtpServer, JobState, Loc, Remote};
use larnax_core::fatx;
use larnax_core::ftp::{EntryKind, Outcome, Session};
use tokio::sync::mpsc;

fn server() -> Option<(String, u16)> {
    let v = std::env::var("LARNAX_TEST_FTP").ok()?;
    let (host, port) = v.rsplit_once(':')?;
    Some((host.to_string(), port.parse().ok()?))
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("larnax-{tag}-{}", fastrand::u64(..)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(path: &Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let data: Vec<u8> = (0..bytes).map(|i| (i * 31 % 251) as u8).collect();
    std::fs::write(path, data).unwrap();
}

#[tokio::test]
async fn session_uploads_renames_downloads_and_deletes() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let base = format!("/session-{}", fastrand::u32(..));
    let dir = scratch("session");
    let src = dir.join("in.bin");
    write(&src, 300_000);

    let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
    let stop = AtomicBool::new(false);
    let remote = format!("{base}/a/b/in.bin");
    let up = s.upload(&src, &remote, &stop, |_, _| {}).await.unwrap();
    assert_eq!(up, Outcome::Complete(300_000));

    let moved = format!("{base}/a/b/renamed.bin");
    s.rename(&remote, &moved).await.unwrap();
    let names: Vec<String> = s
        .list(&format!("{base}/a/b"))
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["renamed.bin"]);

    let back = dir.join("out.bin");
    let down = s.download(&moved, &back, &stop, |_, _| {}).await.unwrap();
    assert_eq!(down, Outcome::Complete(300_000));
    assert_eq!(std::fs::read(&src).unwrap(), std::fs::read(&back).unwrap());

    s.delete_dir_all(&base).await.unwrap();
    let root = s.list("/").await.unwrap();
    assert!(!root.iter().any(|e| format!("/{}", e.name) == base));
    s.quit().await;
    let _ = std::fs::remove_dir_all(dir);
}

/// Waits until every job the engine has reported is finished or failed.
async fn settle(events: &mut mpsc::UnboundedReceiver<Event>) -> Vec<String> {
    let mut jobs = std::collections::HashMap::new();
    let mut failures = Vec::new();
    loop {
        let e = tokio::time::timeout(Duration::from_secs(30), events.recv())
            .await
            .expect("engine went quiet")
            .expect("engine stopped");
        if let Event::Job(j) = e {
            if let JobState::Failed(err) | JobState::Retrying { error: err, .. } = &j.state {
                failures.push(format!("{}: {err}", j.src.name()));
            }
            jobs.insert(j.id, j.state.clone());
            if !jobs.is_empty()
                && jobs
                    .values()
                    .all(|s| s.is_finished() || matches!(s, JobState::Failed(_)))
            {
                return failures;
            }
        }
    }
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let rel = p
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if p.is_dir() {
                out.push((format!("{rel}/"), Vec::new()));
                stack.push(p);
            } else {
                out.push((rel, std::fs::read(&p).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn engine_uploads_downloads_and_copies_between_servers() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let base = format!("/engine-{}", fastrand::u32(..));
    let work = scratch("engine");
    let src = work.join("pack");
    write(&src.join("one.bin"), 70_000);
    write(&src.join("sub/two.bin"), 1_000);
    std::fs::create_dir_all(src.join("empty")).unwrap();
    let long = "a_very_long_file_name_that_will_not_fit_on_fatx.bin";
    write(&src.join("sub").join(long), 2_000);

    // Two saved servers pointing at the same place, so a server-to-server
    // copy goes through staging. The second one is treated as an Xbox.
    let srv = |id: &str, fatx: bool| FtpServer {
        id: id.into(),
        name: id.into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx,
    };
    let (engine, mut events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: work.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![srv("a", false), srv("b", true)]);
    let a = Remote::Ftp("a".into());
    let b = Remote::Ftp("b".into());

    engine
        .op(a.clone(), FsOp::Mkdir(base.clone()))
        .await
        .unwrap();

    // Local → FTP.
    engine.enqueue(
        Loc::Local(src.clone()),
        true,
        0,
        Loc::Remote(a.clone(), base.clone()),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());
    let listed = engine
        .list(a.clone(), &format!("{base}/pack"))
        .await
        .unwrap();
    let mut names: Vec<_> = listed.iter().map(|e| (e.name.clone(), e.kind)).collect();
    names.sort_by(|x, y| x.0.cmp(&y.0));
    assert_eq!(
        names,
        [
            ("empty".to_string(), EntryKind::Dir),
            ("one.bin".to_string(), EntryKind::File),
            ("sub".to_string(), EntryKind::Dir),
        ]
    );

    // FTP → FTP (server a to server b), through staging.
    engine.enqueue(
        Loc::Remote(a.clone(), format!("{base}/pack")),
        true,
        0,
        Loc::Remote(b.clone(), format!("{base}/copied")),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());

    // FTP → local, from the copy, and compare with the original.
    let back = work.join("back");
    engine.enqueue(
        Loc::Remote(b.clone(), format!("{base}/copied/pack")),
        true,
        0,
        Loc::Local(back.clone()),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());
    // Everything came back, with the long name cut down to fit FATX.
    let short = fatx::name(long);
    assert_ne!(short, long);
    let mut expected: Vec<_> = tree(&src)
        .into_iter()
        .map(|(p, d)| (p.replace(long, &short), d))
        .collect();
    expected.sort();
    assert_eq!(expected, tree(&back.join("pack")));
    let staged: Vec<_> = std::fs::read_dir(work.join("staging"))
        .map(|r| r.collect())
        .unwrap_or_default();
    assert!(staged.is_empty(), "staging files are cleaned up");

    engine
        .op(
            a.clone(),
            FsOp::Delete {
                path: base.clone(),
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(work);
}

fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, data) in files {
        w.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap();
}

#[tokio::test]
async fn archives_unpack_on_the_way() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let base = format!("/unpack-{}", fastrand::u32(..));
    let work = scratch("unpack");
    let zip_path = work.join("Cool App v2.zip");
    make_zip(
        &zip_path,
        &[
            ("Cool App/default.xbe", b"xbe!"),
            ("Cool App/skin/a.png", b"png"),
        ],
    );

    let srv = |id: &str, fatx: bool| FtpServer {
        id: id.into(),
        name: id.into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx,
    };
    let (engine, mut events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: work.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![srv("a", false), srv("box", true)]);
    let a = Remote::Ftp("a".into());
    let xbox = Remote::Ftp("box".into());

    // Put the archive on server a, as it is (uploads never unpack).
    engine.enqueue(
        Loc::Local(zip_path.clone()),
        false,
        0,
        Loc::Remote(a.clone(), base.clone()),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());

    // Download it: it unpacks next to itself, keeping the archive.
    let down = work.join("down");
    std::fs::create_dir_all(&down).unwrap();
    engine.enqueue(
        Loc::Remote(a.clone(), format!("{base}/Cool App v2.zip")),
        false,
        0,
        Loc::Local(down.clone()),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());
    assert_eq!(
        std::fs::read(down.join("Cool App").join("default.xbe")).unwrap(),
        b"xbe!"
    );
    assert!(down.join("Cool App v2.zip").is_file());

    // Server to "Xbox": the unpacked folder arrives, not the archive.
    engine.enqueue(
        Loc::Remote(a.clone(), format!("{base}/Cool App v2.zip")),
        false,
        0,
        Loc::Remote(xbox.clone(), format!("{base}/E")),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());
    let on_box: Vec<String> = engine
        .list(xbox.clone(), &format!("{base}/E"))
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(on_box, ["Cool App"]);
    let inside: Vec<String> = engine
        .list(xbox.clone(), &format!("{base}/E/Cool App"))
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(inside, ["skin", "default.xbe"]);

    // Staging empties once the folder has been sent (checked each second).
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let left: Vec<_> = std::fs::read_dir(work.join("staging"))
        .map(|r| r.collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "staging cleaned up: {left:?}");

    engine
        .op(
            a.clone(),
            FsOp::Delete {
                path: base.clone(),
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(work);
}

/// An upload left in the queue runs when Larnax starts again: the engine
/// knows the saved servers from the start, so it doesn't decide the server
/// has gone.
#[tokio::test]
async fn queued_uploads_run_after_a_restart() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let base = format!("/restart-{}", fastrand::u32(..));
    let work = scratch("restart");
    let file = work.join("pending.bin");
    write(&file, 10_000);
    let queue = work.join("queue.json");
    let a = Remote::Ftp("a".into());
    let server = FtpServer {
        id: "a".into(),
        name: "a".into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx: false,
    };

    // First run: queue the upload while paused, then stop.
    let (engine, _events) = Engine::start(EngineConfig {
        queue_file: Some(queue.clone()),
        staging_dir: work.join("staging"),
        servers: vec![server.clone()],
        ..EngineConfig::default()
    });
    engine.set_paused(true);
    engine.enqueue(
        Loc::Local(file.clone()),
        false,
        10_000,
        Loc::Remote(a.clone(), base.clone()),
    );
    engine.shutdown().await;
    assert!(
        std::fs::read_to_string(&queue)
            .unwrap()
            .contains("pending.bin")
    );

    // Second run: it goes straight away.
    let (engine, mut events) = Engine::start(EngineConfig {
        queue_file: Some(queue),
        staging_dir: work.join("staging"),
        servers: vec![server],
        ..EngineConfig::default()
    });
    assert_eq!(settle(&mut events).await, Vec::<String>::new());
    let names: Vec<String> = engine
        .list(a.clone(), &base)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["pending.bin"]);
    engine
        .op(
            a,
            FsOp::Delete {
                path: base,
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(work);
}

#[tokio::test]
async fn reads_xbe_titles_from_the_start_of_files() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let base = format!("/xbe-{}", fastrand::u32(..));
    let dir = scratch("xbe");
    // A 2 MB "XBE": the title in the headers, then filler, so reading the
    // head has to stop a transfer part-way.
    let image = larnax_core::xbe::sample_xpr(128, 128, [0x10, 0x7C, 0x10], false);
    let mut data = larnax_core::xbe::sample_with_image("Halo 2", 0x4D53_0064, Some(&image));
    data.resize(2_000_000, 0x5A);
    let src = dir.join("default.xbe");
    std::fs::write(&src, &data).unwrap();
    let small = dir.join("small.xbe");
    std::fs::write(&small, larnax_core::xbe::sample("Tiny", 1)).unwrap();

    let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
    let stop = AtomicBool::new(false);
    let remote = format!("{base}/HALO2/default.xbe");
    s.upload(&src, &remote, &stop, |_, _| {}).await.unwrap();
    let tiny = format!("{base}/tiny.xbe");
    s.upload(&small, &tiny, &stop, |_, _| {}).await.unwrap();

    let head = s
        .read_head(&remote, larnax_core::xbe::HEAD_BYTES)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(head.len(), larnax_core::xbe::HEAD_BYTES);
    let info = larnax_core::xbe::parse(&head).unwrap();
    assert_eq!(info.title, "Halo 2");
    // The title image, read from partway in (REST), then aborted.
    let span = info.image.unwrap();
    let img = s
        .read_range(&remote, span.offset, span.len as usize)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(img, image);
    let icon = larnax_core::xbe::decode_image(&img).unwrap();
    assert_eq!((icon.width, icon.height), (128, 128));
    // In a real XBE the image is the last thing in the file, so reading it
    // reaches the end and the server finishes the transfer itself: there's
    // nothing left to abort, and the session must stay in step.
    let end = dir.join("end.xbe");
    let at_end = larnax_core::xbe::sample_with_image("End", 2, Some(&image));
    std::fs::write(&end, &at_end).unwrap();
    let end_remote = format!("{base}/END/default.xbe");
    s.upload(&end, &end_remote, &stop, |_, _| {}).await.unwrap();
    for _ in 0..3 {
        let span = larnax_core::xbe::parse(&at_end).unwrap().image.unwrap();
        let img = s
            .read_range(&end_remote, span.offset, span.len as usize)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(img, image);
    }
    // Likewise a head read of a file exactly as long as asked for.
    let exact = s
        .read_head(&end_remote, at_end.len())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(exact.len(), at_end.len());
    // A little padding after the image: the server sends it all at once and
    // has finished before the ABOR arrives, so it answers twice.
    let padded = dir.join("padded.xbe");
    let mut with_pad = at_end.clone();
    with_pad.extend(std::iter::repeat_n(0u8, 3000));
    std::fs::write(&padded, &with_pad).unwrap();
    let padded_remote = format!("{base}/PAD/default.xbe");
    s.upload(&padded, &padded_remote, &stop, |_, _| {})
        .await
        .unwrap();
    for _ in 0..3 {
        let img = s
            .read_range(&padded_remote, 0x2000, image.len())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(img, image);
    }
    // Shorter than asked for: the whole file.
    let head = s.read_head(&tiny, 16 * 1024).await.unwrap().unwrap();
    assert_eq!(head.len(), 0x1000);
    assert!(
        s.read_head(&format!("{base}/nope/default.xbe"), 1024)
            .await
            .unwrap()
            .is_none()
    );
    // The session is still in step after the aborted transfer.
    assert_eq!(s.list(&base).await.unwrap().len(), 4);
    s.quit().await;

    // Through the engine (the server's browse lane).
    let (engine, _events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: dir.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![FtpServer {
        id: "x".into(),
        name: "x".into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx: true,
    }]);
    let at = Remote::Ftp("x".into());
    for _ in 0..3 {
        let head = engine
            .read_head(at.clone(), &remote, larnax_core::xbe::HEAD_BYTES)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(larnax_core::xbe::parse(&head).unwrap().title, "Halo 2");
        let img = engine
            .read_range(at.clone(), &remote, 0x2000, image.len())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(img, image);
    }
    assert!(engine.read_head(Remote::Xbins, "/x.xbe", 16).await.is_err());
    engine
        .op(
            at,
            FsOp::Delete {
                path: base,
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn downloads_are_checked_against_checksum_files() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let base = format!("/sums-{}", fastrand::u32(..));
    let work = scratch("sums");
    let src = work.join("src");
    write(&src.join("good.bin"), 50_000);
    write(&src.join("bad.bin"), 50_000);
    write(&src.join("plain.bin"), 10);
    let crc = |p: &Path| {
        larnax_core::checksum::hash_file(p, larnax_core::checksum::Algo::Crc32, |_, _| {}).unwrap()
    };
    // "zz" sorts after the files: the engine must fetch it first anyway.
    std::fs::write(
        src.join("zz.sfv"),
        format!(
            "good.bin {}\r\nbad.bin 00000000\r\n",
            crc(&src.join("good.bin"))
        ),
    )
    .unwrap();

    let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
    let stop = AtomicBool::new(false);
    for name in ["good.bin", "bad.bin", "plain.bin", "zz.sfv"] {
        s.upload(
            &src.join(name),
            &format!("{base}/pack/{name}"),
            &stop,
            |_, _| {},
        )
        .await
        .unwrap();
    }
    s.quit().await;

    let (engine, mut events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: work.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![FtpServer {
        id: "a".into(),
        name: "a".into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx: false,
    }]);
    let at = Remote::Ftp("a".into());
    let out = work.join("out");
    std::fs::create_dir_all(&out).unwrap();
    engine.enqueue(
        Loc::Remote(at.clone(), format!("{base}/pack")),
        true,
        0,
        Loc::Local(out.clone()),
    );

    // Watch every job to the end, noting how each was checked.
    let mut checks = std::collections::HashMap::new();
    let mut states = std::collections::HashMap::new();
    let mut downloads_of_bad = 0;
    loop {
        let e = tokio::time::timeout(Duration::from_secs(30), events.recv())
            .await
            .expect("engine went quiet")
            .expect("engine stopped");
        let Event::Job(j) = e else { continue };
        let name = j.src.name();
        if name == "bad.bin"
            && matches!(j.state, JobState::Active { .. })
            && states
                .get(&name)
                .is_none_or(|s| !matches!(s, JobState::Active { .. }))
        {
            downloads_of_bad += 1;
        }
        checks.insert(name.clone(), j.check.clone());
        states.insert(name, j.state.clone());
        if states.len() == 5
            && states
                .values()
                .all(|s| s.is_finished() || matches!(s, JobState::Failed(_)))
        {
            break;
        }
    }
    use larnax_core::engine::Check;
    assert!(matches!(&checks["good.bin"], Check::Passed(how) if how == "CRC32 from zz.sfv"));
    assert_eq!(checks["plain.bin"], Check::Unlisted);
    assert!(matches!(states["good.bin"], JobState::Done(_)));
    assert!(
        matches!(&checks["bad.bin"], Check::Failed(_)),
        "{:?}",
        checks["bad.bin"]
    );
    assert!(matches!(&states["bad.bin"], JobState::Failed(e) if e.starts_with("checksum")));
    assert_eq!(downloads_of_bad, 2, "a mismatch is downloaded once more");
    // Kept, in case it's wanted anyway.
    assert!(out.join("pack/bad.bin").is_file());

    // A list fetched after the file it lists: the file is checked then.
    let md5 = larnax_core::checksum::hash_file(
        &src.join("plain.bin"),
        larnax_core::checksum::Algo::Md5,
        |_, _| {},
    )
    .unwrap();
    std::fs::write(
        src.join("late.md5"),
        format!(
            "{md5} *plain.bin
"
        ),
    )
    .unwrap();
    let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
    s.upload(
        &src.join("late.md5"),
        &format!("{base}/late.md5"),
        &stop,
        |_, _| {},
    )
    .await
    .unwrap();
    s.quit().await;
    engine.enqueue(
        Loc::Remote(at.clone(), format!("{base}/late.md5")),
        false,
        0,
        Loc::Local(out.join("pack")),
    );
    let rechecked = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(Event::Job(j)) = events.recv().await
                && j.src.name() == "plain.bin"
                && let Check::Passed(how) = &j.check
            {
                return how.clone();
            }
        }
    })
    .await
    .expect("plain.bin wasn't checked again");
    assert_eq!(rechecked, "MD5 from late.md5");

    engine
        .op(
            at,
            FsOp::Delete {
                path: base,
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(work);
}

#[tokio::test]
async fn finds_game_and_app_folders_on_the_drives() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let dir = scratch("folders");
    // Drive W: nobody keeps real data there.
    let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
    if s.list("/").await.unwrap().iter().any(|e| e.name == "W") {
        eprintln!("the server already has a W folder; skipped");
        return;
    }
    let stop = AtomicBool::new(false);
    let xbe = dir.join("default.xbe");
    write(&xbe, 64);
    s.mkdir_all("/W/Apps").await.unwrap();
    s.mkdir_all("/W/UDATA").await.unwrap();
    s.upload(&xbe, "/W/Roms/Halo/default.xbe", &stop, |_, _| {})
        .await
        .unwrap();
    s.quit().await;

    let (engine, _events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: dir.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![FtpServer {
        id: "x".into(),
        name: "x".into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx: true,
    }]);
    let at = Remote::Ftp("x".into());
    let found = engine.find_folders(at.clone()).await.unwrap();
    let mine: Vec<(&str, larnax_core::folders::Kind, bool)> = found
        .folders
        .iter()
        .filter(|f| f.path.starts_with("/W/"))
        .map(|f| (f.path.as_str(), f.kind, f.exists))
        .collect();
    use larnax_core::folders::Kind;
    // No "Games" folder: it is suggested. UDATA is never offered.
    assert_eq!(
        mine,
        [
            ("/W/Games", Kind::Games, false),
            ("/W/Apps", Kind::Apps, true),
            ("/W/Roms", Kind::Other, true),
        ]
    );
    assert!(engine.find_folders(Remote::Xbins).await.is_err());
    engine
        .op(
            at,
            FsOp::Delete {
                path: "/W".into(),
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(dir);
}

/// One directory entry of a disc image table, chained left to right.
fn xdvdfs_table(entries: &[(&str, u32, u32, bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut starts = Vec::new();
    for (name, ..) in entries {
        starts.push(out.len());
        out.resize(out.len() + (14 + name.len()).div_ceil(4) * 4, 0);
    }
    for (i, (name, sector, len, dir)) in entries.iter().enumerate() {
        let at = starts[i];
        let right = starts.get(i + 1).map_or(0, |s| (s / 4) as u16);
        out[at + 2..at + 4].copy_from_slice(&right.to_le_bytes());
        out[at + 4..at + 8].copy_from_slice(&sector.to_le_bytes());
        out[at + 8..at + 12].copy_from_slice(&len.to_le_bytes());
        out[at + 12] = if *dir { 0x10 } else { 0x20 };
        out[at + 13] = name.len() as u8;
        out[at + 14..at + 14 + name.len()].copy_from_slice(name.as_bytes());
    }
    out.resize(out.len().div_ceil(2048) * 2048, 0xFF);
    out
}

#[tokio::test]
async fn disc_images_are_sent_as_game_folders() {
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    // An image with default.xbe and Media/clip.bin, whose contents are
    // recognisable and not a multiple of a sector.
    let work = scratch("iso");
    let xbe: Vec<u8> = (0..5_000).map(|i| (i * 7 % 253) as u8).collect();
    let clip: Vec<u8> = (0..70_001).map(|i| (i * 13 % 251) as u8).collect();
    let image = work.join("Test Game.iso");
    let mut bytes = vec![0u8; 200 * 2048];
    let mut put = |sector: usize, data: &[u8]| {
        bytes[sector * 2048..sector * 2048 + data.len()].copy_from_slice(data);
    };
    let mut volume = vec![0u8; 2048];
    volume[..20].copy_from_slice(b"MICROSOFT*XBOX*MEDIA");
    let root = xdvdfs_table(&[
        ("Media", 60, 2048, true),
        ("default.xbe", 40, xbe.len() as u32, false),
    ]);
    volume[20..24].copy_from_slice(&30u32.to_le_bytes());
    volume[24..28].copy_from_slice(&(root.len() as u32).to_le_bytes());
    put(32, &volume);
    put(30, &root);
    put(40, &xbe);
    put(
        60,
        &xdvdfs_table(&[("clip.bin", 70, clip.len() as u32, false)]),
    );
    put(70, &clip);
    std::fs::write(&image, &bytes).unwrap();

    let base = format!("/iso-{}", fastrand::u32(..));
    let srv = |id: &str, fatx: bool| FtpServer {
        id: id.into(),
        name: id.into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx,
    };
    let (engine, mut events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: work.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![srv("box", true)]);
    let at = Remote::Ftp("box".into());
    engine
        .op(at.clone(), FsOp::Mkdir(base.clone()))
        .await
        .unwrap();
    engine.enqueue(
        Loc::Local(image.clone()),
        false,
        bytes.len() as u64,
        Loc::Remote(at.clone(), base.clone()),
    );
    assert_eq!(settle(&mut events).await, Vec::<String>::new());

    let back = work.join("back");
    for (remote, want) in [
        (format!("{base}/Test Game/default.xbe"), &xbe),
        (format!("{base}/Test Game/Media/clip.bin"), &clip),
    ] {
        let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
        let stop = AtomicBool::new(false);
        let out = back.join(remote.rsplit('/').next().unwrap());
        std::fs::create_dir_all(&back).unwrap();
        s.download(&remote, &out, &stop, |_, _| {}).await.unwrap();
        assert_eq!(&std::fs::read(&out).unwrap(), want, "{remote}");
        s.quit().await;
    }
    engine
        .op(
            at,
            FsOp::Delete {
                path: base,
                is_dir: true,
            },
        )
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(work);
}

#[tokio::test]
async fn saves_go_to_the_xbox_and_come_back_with_their_names() {
    use larnax_core::saves::{self, Cache, RemoteSource, SaveRef};
    let Some((host, port)) = server() else {
        eprintln!("LARNAX_TEST_FTP not set; skipped");
        return;
    };
    let work = scratch("saves");
    let title = format!("{:08X}", fastrand::u32(..));
    let save = "0123456789AB";
    let text = |s: &str| -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE];
        v.extend(s.encode_utf16().flat_map(|u| u.to_le_bytes()));
        v
    };
    // A library with one save of one game.
    let lib = work.join("library");
    let put = |p: &str, data: &[u8]| {
        let f = lib.join(&title).join(p);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, data).unwrap();
    };
    put("TitleMeta.xbx", &text("TitleName=Test Game\r\n"));
    put("TitleImage.xbx", &larnax_core::xbe::sample_xpr(64, 64, [200, 0, 0], false));
    put(&format!("{save}/SaveMeta.xbx"), &text("Name=Level 3\r\n"));
    put(&format!("{save}/SaveImage.xbx"), &larnax_core::xbe::sample_xpr(64, 64, [0, 200, 0], false));
    put(&format!("{save}/game.sav"), &[7u8; 5000]);
    put(&format!("{save}/sub/more.dat"), &[9u8; 300]);

    let (engine, mut events) = Engine::start(EngineConfig {
        queue_file: None,
        staging_dir: work.join("staging"),
        ..EngineConfig::default()
    });
    engine.set_servers(vec![FtpServer {
        id: "x".into(),
        name: "x".into(),
        host: host.clone(),
        port,
        user: "xbox".into(),
        password: "xbox".into(),
        fatx: true,
    }]);
    let at = Remote::Ftp("x".into());
    // Make sure there is an E drive, and remember whether it was ours.
    let mut s = Session::connect(&host, port, "xbox", "xbox").await.unwrap();
    let had_e = s.list("/").await.unwrap().iter().any(|e| e.name == "E");
    s.mkdir_all("/E").await.unwrap();
    s.quit().await;

    let udata = saves::find_udata(&engine, &at).await.unwrap();
    let item = [SaveRef { title: title.clone(), save: save.into() }];
    assert_eq!(saves::send(&engine, &at, &udata, &lib, &item).await.unwrap(), 1);
    assert_eq!(settle(&mut events).await, Vec::<String>::new());

    let udata = saves::find_udata(&engine, &at).await.unwrap();
    assert!(udata.exists, "sending made UDATA");
    let mut src = RemoteSource::new(engine.clone(), at.clone(), udata.path.clone());
    let titles = saves::load(&mut src, &Cache::default(), |_, _| {}).await.unwrap();
    let mine = titles.iter().find(|t| t.id == title).expect("the game is listed");
    assert_eq!(mine.name, "Test Game");
    assert!(mine.image.is_some());
    assert_eq!(mine.saves.len(), 1);
    assert_eq!(mine.saves[0].name, "Level 3");
    assert_eq!(mine.saves[0].size, 5000 + 300 + std::fs::metadata(lib.join(&title).join(save).join("SaveMeta.xbx")).unwrap().len() + std::fs::metadata(lib.join(&title).join(save).join("SaveImage.xbx")).unwrap().len());

    // Back to another folder on this computer.
    let back = work.join("back");
    assert_eq!(saves::fetch(&engine, &at, &udata, &back, &item).await.unwrap(), 1);
    assert_eq!(settle(&mut events).await, Vec::<String>::new());
    assert_eq!(tree(&back.join(&title)), tree(&lib.join(&title)));

    // Sending again doesn't resend the game's name and picture, and
    // deleting takes the save away.
    saves::delete_on_xbox(&engine, &at, &udata, &item).await.unwrap();
    let after = saves::load(&mut src, &Cache::default(), |_, _| {}).await.unwrap();
    assert!(after.iter().all(|t| t.id != title), "a game with no saves isn't listed");
    // Clean up what is left of the game's folder (or the whole E drive).
    let path = if had_e { format!("{}/{title}", udata.path) } else { "/E".into() };
    engine
        .op(at, FsOp::Delete { path, is_dir: true })
        .await
        .unwrap();
    engine.shutdown().await;
    let _ = std::fs::remove_dir_all(work);
}
