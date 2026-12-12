mod common;

use common::{game, gzip, raw_package, FakeHttp};
use serde_json::{json, Value};
use squall::catalog::Catalog;
use squall::paths::Paths;
use tempfile::tempdir;

const CHUNK_A: &str = "https://example.test/chunk-a";

const CHUNK_B: &str = "https://example.test/chunk-b";

fn serve(http: &FakeHttp, slug: &str, chunks: &[(&str, Value)]) {
    let urls: Vec<&str> = chunks.iter().map(|(url, _)| *url).collect();
    http.set_page(
        &game(slug).index_url,
        gzip(serde_json::to_string(&urls).unwrap().as_bytes()),
    );
    for (url, body) in chunks {
        http.set_page(url, gzip(body.to_string().as_bytes()));
    }
}

fn two_chunks() -> Vec<(&'static str, Value)> {
    vec![
        (
            CHUNK_A,
            json!([raw_package(
                "Evaisa",
                "LethalLib",
                "Tools for modding",
                &[
                    ("1.0.0", &[], 5),
                    ("1.2.0", &["BepInEx-BepInExPack-5.4.2100"], 20),
                    ("1.1.0", &[], 10)
                ],
                &[],
            )]),
        ),
        (
            CHUNK_B,
            json!([raw_package(
                "BepInEx",
                "BepInExPack",
                "Mod loader",
                &[("5.4.2100", &[], 100)],
                &[]
            )]),
        ),
    ]
}

#[test]
fn unchanged_index() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let http = FakeHttp::new();
    serve(&http, "lc", &two_chunks());
    assert!(Catalog::sync(&http, &paths, &game("lc")).unwrap().is_some());
    let before = http.gets().len();
    assert!(Catalog::sync(&http, &paths, &game("lc")).unwrap().is_none());
    let new_requests = &http.gets()[before..];
    assert_eq!(new_requests, [game("lc").index_url]);
    assert_eq!(Catalog::open(&paths, "lc").unwrap().len(), 2);
}

#[test]
fn failed_sync_keeps_cache() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let http = FakeHttp::new();
    serve(&http, "lc", &two_chunks());
    Catalog::sync(&http, &paths, &game("lc")).unwrap();

    let updated = FakeHttp::new();
    serve(
        &updated,
        "lc",
        &[
            (CHUNK_A, two_chunks().remove(0).1),
            ("https://example.test/chunk-c", json!([])),
        ],
    );
    updated.remove_page("https://example.test/chunk-c");
    assert!(Catalog::sync(&updated, &paths, &game("lc")).is_err());
    let kept = Catalog::open(&paths, "lc").unwrap();
    assert_eq!(kept.len(), 2);

    let retry = FakeHttp::new();
    serve(&retry, "lc", &two_chunks());
    assert!(Catalog::sync(&retry, &paths, &game("lc"))
        .unwrap()
        .is_none());
}

#[test]
fn corrupt_cache_is_fetched_again() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let http = FakeHttp::new();
    serve(&http, "lc", &two_chunks());
    Catalog::sync(&http, &paths, &game("lc")).unwrap();
    std::fs::write(paths.cache.join("catalog/lc.bin"), "garbage").unwrap();
    assert!(Catalog::sync(&http, &paths, &game("lc")).unwrap().is_some());
    assert_eq!(Catalog::open(&paths, "lc").unwrap().len(), 2);
}
