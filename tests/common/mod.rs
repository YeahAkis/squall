#![allow(dead_code)]

use anyhow::{anyhow, Result};
use squall::net::{Http, PostError, StatusError};
use std::collections::HashMap;
use std::sync::Mutex;

pub enum Reply {
    Body(Vec<u8>),
    TooLarge,
}

#[derive(Default)]
pub struct FakeHttp {
    pages: Mutex<HashMap<String, Vec<u8>>>,
    replies: Mutex<HashMap<String, Reply>>,
    statuses: Mutex<HashMap<String, u16>>,
    gets: Mutex<Vec<String>>,
    posts: Mutex<Vec<(String, Vec<u8>)>>,
}

impl FakeHttp {
    pub fn new() -> FakeHttp {
        FakeHttp::default()
    }

    pub fn with_page(self, url: &str, body: impl Into<Vec<u8>>) -> FakeHttp {
        self.set_page(url, body);
        self
    }

    pub fn set_page(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.pages
            .lock()
            .unwrap()
            .insert(url.to_string(), body.into());
    }

    pub fn remove_page(&self, url: &str) {
        self.pages.lock().unwrap().remove(url);
    }

    pub fn with_status(self, url: &str, status: u16) -> FakeHttp {
        self.statuses
            .lock()
            .unwrap()
            .insert(url.to_string(), status);
        self
    }

    pub fn with_reply(self, url: &str, reply: Reply) -> FakeHttp {
        self.replies.lock().unwrap().insert(url.to_string(), reply);
        self
    }

    pub fn gets(&self) -> Vec<String> {
        self.gets.lock().unwrap().clone()
    }

    pub fn posts(&self) -> Vec<(String, Vec<u8>)> {
        self.posts.lock().unwrap().clone()
    }
}

impl Http for FakeHttp {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.gets.lock().unwrap().push(url.to_string());
        if let Some(status) = self.statuses.lock().unwrap().get(url) {
            return Err(StatusError(*status).into());
        }
        self.pages
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or_else(|| anyhow!("no page for {url}"))
    }

    fn post(&self, url: &str, _content_type: &str, body: &[u8]) -> Result<Vec<u8>, PostError> {
        self.posts
            .lock()
            .unwrap()
            .push((url.to_string(), body.to_vec()));
        match self.replies.lock().unwrap().get(url) {
            Some(Reply::Body(bytes)) => Ok(bytes.clone()),
            Some(Reply::TooLarge) => Err(PostError::TooLarge),
            None => Err(PostError::Other(anyhow!("no reply for {url}"))),
        }
    }
}

pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

pub fn game(slug: &str) -> squall::ecosystem::Game {
    squall::ecosystem::Game {
        slug: slug.to_string(),
        name: slug.to_string(),
        folder: slug.to_string(),
        steam_id: 1,
        steam_folder: slug.to_string(),
        exe_names: Vec::new(),
        index_url: format!("https://thunderstore.io/c/{slug}/api/v1/package-listing-index/"),
        rules: squall::ecosystem::default_rules(),
        cover: None,
        hero: None,
    }
}

pub fn raw_package(
    owner: &str,
    name: &str,
    description: &str,
    versions: &[(&str, &[&str], u64)],
    downloads_extra: &[(&str, &str)],
) -> serde_json::Value {
    let versions: Vec<serde_json::Value> = versions
        .iter()
        .map(|(number, dependencies, downloads)| {
            serde_json::json!({
                "version_number": number,
                "dependencies": dependencies,
                "file_size": 1000,
                "downloads": downloads,
                "description": description,
                "website_url": "https://example.test"
            })
        })
        .collect();
    let mut value = serde_json::json!({
        "name": name,
        "full_name": format!("{owner}-{name}"),
        "owner": owner,
        "date_created": "2024-01-01T00:00:00.000000Z",
        "date_updated": "2024-02-01T00:00:00.000000Z",
        "rating_score": 1,
        "is_pinned": false,
        "is_deprecated": false,
        "has_nsfw_content": false,
        "categories": ["Mods"],
        "versions": versions
    });
    for (key, text) in downloads_extra {
        value[*key] = serde_json::Value::String(text.to_string());
    }
    value
}

pub fn package(owner: &str, name: &str, versions: &[(&str, &[&str])]) -> squall::catalog::Package {
    use squall::catalog::{Package, Release};
    use squall::ident::PackageId;

    Package {
        id: PackageId(format!("{owner}-{name}")),
        name: name.to_string(),
        owner: owner.to_string(),
        description: String::new(),
        categories: vec!["Mods".to_string()],
        rating: 0,
        updated: 0,
        created: 0,
        deprecated: false,
        nsfw: false,
        pinned: false,
        website: String::new(),
        releases: versions
            .iter()
            .map(|(number, dependencies)| Release {
                version: number.parse().unwrap(),
                dependencies: dependencies
                    .iter()
                    .map(|text| text.parse().unwrap())
                    .collect(),
                size: 100,
                downloads: 1,
            })
            .collect(),
    }
}

pub fn catalog_of(packages: Vec<squall::catalog::Package>) -> squall::catalog::Catalog {
    squall::catalog::Catalog::from_packages(packages)
}

pub fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .unwrap();
        writer.write_all(body).unwrap();
    }
    writer.finish().unwrap().into_inner()
}
