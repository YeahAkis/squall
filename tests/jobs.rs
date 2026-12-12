mod common;

use common::{game, FakeHttp};
use squall::ident::PackageId;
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
