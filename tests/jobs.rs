mod common;

use common::{game, gzip, raw_package, zip_bytes, FakeHttp};
use serde_json::json;
use squall::catalog::download_url;
use squall::ident::{PackageId, VersionId};
use squall::jobs::{Event, Job, Jobs};
use squall::paths::Paths;
use squall::profile;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn run(jobs: &Jobs, job: Job) -> Vec<Event> {
    jobs.submit(job);
    let started = Instant::now();
    let mut events = Vec::new();
    while !events.iter().any(|event| matches!(event, Event::Idle(_))) {
        assert!(started.elapsed() < Duration::from_secs(10));
        thread::sleep(Duration::from_millis(5));
        events.extend(jobs.poll());
    }
    events
}

#[test]
fn idle_names_the_profile() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let profile = profile::create(&paths, "lc", "P").unwrap();
    let jobs = Jobs::start(paths, Arc::new(FakeHttp::new()), Arc::new(|| {}));
    let events = run(
        &jobs,
        Job::Remove {
            profile: profile.dir.clone(),
            game: game("lc"),
            id: PackageId("Some-Mod".to_string()),
        },
    );
    assert!(events
        .iter()
        .any(|event| matches!(event, Event::Idle(Some(dir)) if *dir == profile.dir)));
}

#[test]
fn profiles_belong_to_one_game() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let profile = profile::create(&paths, "lc", "Default").unwrap();
    assert!(profile::belongs_to(&paths, "lc", &profile.dir));
    assert!(!profile::belongs_to(&paths, "valheim", &profile.dir));
}

#[test]
fn installing_enables_disabled_dependencies() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let game = game("lc");
    let chunk = "https://example.test/chunk";
    let listing = json!([
        raw_package("A", "Mod", "", &[("1.0.0", &["B-Lib-1.0.0"], 1)], &[]),
        raw_package("B", "Lib", "", &[("1.0.0", &["C-Deep-1.0.0"], 1)], &[]),
        raw_package("C", "Deep", "", &[("1.0.0", &[], 1)], &[]),
    ]);
    let http = FakeHttp::new()
        .with_page(&game.index_url, gzip(json!([chunk]).to_string().as_bytes()))
        .with_page(chunk, gzip(listing.to_string().as_bytes()));
    for (owner, name) in [("A", "Mod"), ("B", "Lib"), ("C", "Deep")] {
        let id: VersionId = format!("{owner}-{name}-1.0.0").parse().unwrap();
        http.set_page(
            &download_url(&id, owner, name),
            zip_bytes(&[("plugin.dll", b"dll")]),
        );
    }
    let profile = profile::create(&paths, "lc", "P").unwrap();
    let jobs = Jobs::start(paths, Arc::new(http), Arc::new(|| {}));
    run(&jobs, Job::Sync { game: game.clone() });
    let install = |wanted: &str| {
        run(
            &jobs,
            Job::Install {
                profile: profile.dir.clone(),
                game: game.clone(),
                wanted: vec![wanted.parse().unwrap()],
            },
        )
    };
    install("B-Lib-1.0.0");
    for name in ["B-Lib", "C-Deep"] {
        run(
            &jobs,
            Job::SetEnabled {
                profile: profile.dir.clone(),
                game: game.clone(),
                id: PackageId(name.to_string()),
                enabled: false,
            },
        );
    }
    install("A-Mod-1.0.0");
    let mods = profile::load(&profile.dir).unwrap().mods;
    assert_eq!(mods.len(), 3);
    assert!(mods.iter().all(|installed| installed.enabled));
}
