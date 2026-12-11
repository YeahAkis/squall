use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use anyhow::{Context as _, Result};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::{self, FilterType};

use crate::fsutil::write_atomic;
use crate::net::Http;
use crate::palette::{from_rgba, Palette};
use crate::paths::Paths;

const WORKERS: usize = 4;
const MAX_TEXTURES: usize = 700;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    url: String,
    width: u32,
}

struct Request {
    key: Key,
    palette: bool,
}

struct Loaded {
    key: Key,
    result: Result<Decoded, String>,
}

struct Decoded {
    size: [usize; 2],
    rgba: Vec<u8>,
    palette: Option<Palette>,
}

struct Queue {
    stack: Mutex<Vec<Request>>,
    wake: Condvar,
}

struct Slot {
    texture: Option<TextureHandle>,
    used: u64,
}

pub struct Images {
    queue: Arc<Queue>,
    results: Receiver<Loaded>,
    slots: HashMap<Key, Slot>,
    pending: HashMap<Key, bool>,
    palettes: HashMap<String, Palette>,
    frame: u64,
}

impl Images {
    pub fn new(paths: Paths, http: Arc<dyn Http>, ctx: Context) -> Images {
        let queue = Arc::new(Queue {
            stack: Mutex::new(Vec::new()),
            wake: Condvar::new(),
        });
        let (sender, results) = channel();
        for _ in 0..WORKERS {
            let queue = queue.clone();
            let sender = sender.clone();
            let paths = paths.clone();
            let http = http.clone();
            let ctx = ctx.clone();
            thread::spawn(move || loop {
                let request = {
                    let mut stack = queue.stack.lock().unwrap();
                    loop {
                        if let Some(request) = stack.pop() {
                            break request;
                        }
                        stack = queue.wake.wait(stack).unwrap();
                    }
                };
                let result =
                    load(&paths, http.as_ref(), &request).map_err(|error| format!("{error:#}"));
                let _ = sender.send(Loaded {
                    key: request.key,
                    result,
                });
                ctx.request_repaint();
            });
        }
        Images {
            queue,
            results,
            slots: HashMap::new(),
            pending: HashMap::new(),
            palettes: HashMap::new(),
            frame: 0,
        }
    }

    pub fn begin_frame(&mut self, ctx: &Context) {
        self.frame += 1;
        while let Ok(loaded) = self.results.try_recv() {
            self.pending.remove(&loaded.key);
            let slot = match loaded.result {
                Ok(decoded) => {
                    if let Some(palette) = decoded.palette {
                        self.palettes.insert(loaded.key.url.clone(), palette);
                    }
                    let image = ColorImage::from_rgba_unmultiplied(decoded.size, &decoded.rgba);
                    let name = format!("{}@{}", loaded.key.url, loaded.key.width);
                    Slot {
                        texture: Some(ctx.load_texture(name, image, TextureOptions::LINEAR)),
                        used: self.frame,
                    }
                }
                Err(_) => Slot {
                    texture: None,
                    used: self.frame,
                },
            };
            self.slots.insert(loaded.key, slot);
        }
        if self.slots.len() > MAX_TEXTURES {
            let mut ages: Vec<u64> = self.slots.values().map(|slot| slot.used).collect();
            ages.sort_unstable();
            let cutoff = ages[ages.len() / 4];
            self.slots.retain(|_, slot| slot.used > cutoff);
        }
    }

    pub fn get(&mut self, url: &str, width: u32) -> Option<TextureHandle> {
        self.request(url, width, false)
    }

    pub fn get_with_palette(&mut self, url: &str, width: u32) -> Option<TextureHandle> {
        self.request(url, width, true)
    }

    fn request(&mut self, url: &str, width: u32, palette: bool) -> Option<TextureHandle> {
        let key = Key {
            url: url.to_string(),
            width,
        };
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.used = self.frame;
            let has_palette = !palette || self.palettes.contains_key(url);
            if has_palette {
                return slot.texture.clone();
            }
        }
        if !self.pending.contains_key(&key) && !self.slots.contains_key(&key) {
            self.pending.insert(key.clone(), palette);
            self.queue
                .stack
                .lock()
                .unwrap()
                .push(Request { key, palette });
            self.queue.wake.notify_one();
        }
        None
    }

    pub fn palette(&self, url: &str) -> Option<Palette> {
        self.palettes.get(url).copied()
    }
}

fn cache_file(paths: &Paths, url: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    paths
        .cache
        .join("images")
        .join(format!("{:016x}", hasher.finish()))
}

fn load(paths: &Paths, http: &dyn Http, request: &Request) -> Result<Decoded> {
    let file = cache_file(paths, &request.key.url);
    let bytes = match fs::read(&file) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        _ => {
            let bytes = http.get(&request.key.url)?;
            let _ = write_atomic(&file, &bytes);
            bytes
        }
    };
    let image = image::load_from_memory(&bytes).context("decoding the image")?;
    let width = request.key.width.min(image.width()).max(1);
    let height = ((image.height() as f32) * (width as f32 / image.width() as f32))
        .round()
        .max(1.0) as u32;
    let resized = if width == image.width() {
        image.to_rgba8()
    } else {
        imageops::resize(&image.to_rgba8(), width, height, FilterType::Triangle)
    };
    let (w, h) = (resized.width() as usize, resized.height() as usize);
    let rgba = resized.into_raw();
    let palette = request.palette.then(|| from_rgba(&rgba, w, h));
    Ok(Decoded {
        size: [w, h],
        rgba,
        palette,
    })
}
