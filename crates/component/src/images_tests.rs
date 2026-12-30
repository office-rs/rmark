//! Unit tests for the shared image inbox (appendix D-6): the synchronous
//! file-reading loader both native adapter lines share.

use crate::images::{ImageInbox, ImageLoader, InboxImageLoader};
use std::io::Cursor;
use std::sync::{Arc, Mutex};

/// A real 2×2 red PNG, generated through the image crate.
fn png_2x2() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255u8, 0, 0, 255]));
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

fn tempdir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("rmark-images-test-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn request_pushes_file_bytes_into_the_inbox() {
    let dir = tempdir("read");
    std::fs::write(dir.join("a.png"), png_2x2()).unwrap();

    let inbox: ImageInbox = Arc::new(Mutex::new(Vec::new()));
    let loader = InboxImageLoader::new(inbox.clone());
    loader.set_base(dir.clone());
    loader.request("a.png");

    let mut got = inbox.lock().unwrap();
    assert_eq!(got.len(), 1, "one request, one inbox entry");
    let (url, res) = got.remove(0);
    assert_eq!(url, "a.png");
    let bytes = res.expect("existing file reads Ok");
    assert_eq!(&bytes[0..4], &[0x89, b'P', b'N', b'G']);
    drop(got);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn missing_file_reports_err_not_panic() {
    let dir = tempdir("missing");
    let inbox: ImageInbox = Arc::new(Mutex::new(Vec::new()));
    let loader = InboxImageLoader::new(inbox.clone());
    loader.set_base(dir);
    loader.request("nope.png");

    let mut got = inbox.lock().unwrap();
    let (url, res) = got.remove(0);
    assert_eq!(url, "nope.png");
    assert!(res.is_err());
}
