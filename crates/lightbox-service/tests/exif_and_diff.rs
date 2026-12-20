//! In-process integration tests for EXIF-rotated JPEG dimensions, upright
//! annotations, upright pixel diffs, and bounded difference measurement without
//! stranded `.claim` files.

use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use agent_cli_runtime::File;
use image::{ImageFormat, Rgb, RgbImage};
use lightbox_core::{
    Answer, Batch, Geometry, Image, Judged, Remark, Request, Review, difference::Area,
};
use lightbox_service::{Process, answer, inbox};

/// A directory of one test's own, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let name = format!(
            "{}-exif-diff-{test}-{}",
            env!("CARGO_PKG_NAME"),
            std::process::id()
        );
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn process(&self) -> Process {
        let mut process = Process::new(Some(self.0.join("lightbox.db")));
        process.tracker = Some(self.0.join("factorium").display().to_string());
        process
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn batch(images: &[(&str, Vec<u8>)]) -> Batch {
    let image = |(path, bytes): &(&str, Vec<u8>)| Image {
        path: (*path).into(),
        file: File {
            part: "image".into(),
            name: (*path).into(),
            content_type: "image/jpeg".into(),
            bytes: bytes.clone(),
        },
        shot: None,
    };
    Batch {
        worktree: "/w".into(),
        origin: "https://example.test/app.git".into(),
        branch: None,
        commit: None,
        ancestors: Vec::new(),
        told: Vec::new(),
        misplaced: Vec::new(),
        dirty: false,
        directories: Vec::new(),
        submitter: "t".into(),
        images: images.iter().map(image).collect(),
        declared: lightbox_core::Declared::default(),
    }
}

fn jpeg_exif(width: u32, height: u32, orientation: u8) -> Vec<u8> {
    let img = RgbImage::from_pixel(width, height, Rgb([200, 210, 220]));
    let mut raw = Cursor::new(Vec::new());
    img.write_to(&mut raw, ImageFormat::Jpeg).unwrap();
    let raw = raw.into_inner();
    // APP1 EXIF segment: little-endian TIFF header + 1 IFD0 Orientation entry.
    let app1: [u8; 32] = [
        0xff,
        0xe1,
        0x00,
        0x1e,
        b'E',
        b'x',
        b'i',
        b'f',
        0,
        0,
        b'I',
        b'I',
        42,
        0,
        8,
        0,
        0,
        0,
        1,
        0,
        0x12,
        0x01,
        3,
        0,
        1,
        0,
        0,
        0,
        orientation,
        0,
        0,
        0,
    ];
    [&raw[..2], &app1, &raw[2..]].concat()
}

fn png_drawn(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let img = RgbImage::from_fn(width, height, |x, y| Rgb(at(x, y)));
    let mut raw = Cursor::new(Vec::new());
    img.write_to(&mut raw, ImageFormat::Png).unwrap();
    raw.into_inner()
}

fn pics(desk: lightbox_core::desk::Desk) -> Vec<lightbox_core::desk::Pic> {
    desk.open
        .unwrap()
        .cards
        .into_iter()
        .flat_map(|c| c.steps)
        .flat_map(|s| s.states)
        .flat_map(|d| d.pictures)
        .collect()
}

fn claims_in(dir: &std::path::Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().ends_with(".claim"))
        .collect()
}

#[test]
fn exif_rotated_jpeg_records_upright_size_allows_upright_annotations_and_diffs_without_resize() {
    let scratch = Scratch::new("exif");
    let process = scratch.process().serving();

    // Raw 60x40 JPEGs with EXIF orientations 6 (90° CW) and 8 (270° CW) display as 40x60.
    let Answer::Added(added1) = answer(
        &process,
        Request::Add {
            batch: batch(&[
                ("rot90.jpg", jpeg_exif(60, 40, 6)),
                ("rot270.jpg", jpeg_exif(60, 40, 8)),
            ]),
            dry_run: false,
        },
    ) else {
        panic!("expected Added");
    };
    for seen in &added1.images {
        assert_eq!((seen.width, seen.height), (40, 60), "{}", seen.path);
    }

    let desk1 = inbox::desk(
        &process,
        inbox::Asked::Batch {
            id: added1.batch,
            all: true,
            image: None,
        },
    )
    .unwrap()
    .unwrap();
    let rot90_id = pics(desk1)
        .into_iter()
        .find(|p| p.path == "rot90.jpg")
        .unwrap()
        .image;

    // Point (10, 55) is inside upright 40x60 (outside raw 60x40): accepted.
    let review_ok = Review {
        batch: None,
        summary: String::new(),
        images: vec![Judged {
            image: rot90_id,
            version: 1,
            verdict: None,
            comments: vec![Remark {
                geometry: Geometry::Point { x: 10, y: 55 },
                text: String::from("bottom edge"),
            }],
        }],
        texts: Vec::new(),
    };
    assert!(matches!(
        answer(&process, Request::Submit { review: review_ok }),
        Answer::Submitted(_)
    ));

    // Point (55, 10) is outside upright 40x60 (inside raw 60x40): refused.
    let review_out = Review {
        batch: None,
        summary: String::new(),
        images: vec![Judged {
            image: rot90_id,
            version: 1,
            verdict: None,
            comments: vec![Remark {
                geometry: Geometry::Point { x: 55, y: 10 },
                text: String::from("past right edge"),
            }],
        }],
        texts: Vec::new(),
    };
    let Answer::Refused { faults, .. } = answer(&process, Request::Submit { review: review_out })
    else {
        panic!("expected Refused for out-of-bounds upright coordinate");
    };
    assert_eq!(faults[0].code, lightbox_core::Refusal::BadReview);

    // Replace both with upright 40x60 PNGs: neither may trigger Difference::Resized;
    // rot270, drawn the same upright, differs by no visible pixel, so is unchanged.
    let Answer::Added(added2) = answer(
        &process,
        Request::Add {
            batch: batch(&[
                (
                    "rot90.jpg",
                    png_drawn(40, 60, |x, y| {
                        if x >= 30 && y >= 54 {
                            [0, 0, 0]
                        } else {
                            [200, 210, 220]
                        }
                    }),
                ),
                ("rot270.jpg", png_drawn(40, 60, |_, _| [200, 210, 220])),
            ]),
            dry_run: false,
        },
    ) else {
        panic!("expected Added");
    };
    let outcomes: Vec<_> = added2.images.iter().map(|one| one.outcome).collect();
    assert_eq!(
        outcomes,
        [
            lightbox_core::Change::Changed,
            lightbox_core::Change::Unchanged
        ]
    );

    let read = || {
        let desk = inbox::desk(
            &process,
            inbox::Asked::Batch {
                id: added2.batch,
                all: true,
                image: None,
            },
        )
        .unwrap()
        .unwrap();
        let pics = pics(desk);
        let of = |path: &str| {
            let p = pics.iter().find(|p| p.path == path).unwrap();
            (p.said.clone(), p.outline)
        };
        [of("rot90.jpg"), of("rot270.jpg")]
    };
    let mut known = read();
    for _ in 0..100 {
        if known[0].0.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
        known = read();
    }
    assert_eq!(
        known,
        [
            (
                Some(String::from("2.5% changed")),
                Some(Area {
                    x: 30,
                    y: 54,
                    width: 10,
                    height: 6,
                })
            ),
            (None, None),
        ]
    );
    process.stop();
}

#[test]
fn cli_inbox_leaves_no_claims_and_concurrent_desk_requests_measure_cleanly() {
    let scratch = Scratch::new("claims");
    let cli = scratch.process();
    let names: Vec<String> = (0..6).map(|i| format!("pic-{i}.png")).collect();
    let v1: Vec<(&str, Vec<u8>)> = names
        .iter()
        .map(|n| (n.as_str(), png_drawn(40, 30, |_, _| [200, 200, 200])))
        .collect();
    let Answer::Added(added1) = answer(
        &cli,
        Request::Add {
            batch: batch(&v1),
            dry_run: false,
        },
    ) else {
        panic!("expected Added");
    };
    let desk1 = inbox::desk(
        &cli,
        inbox::Asked::Batch {
            id: added1.batch,
            all: true,
            image: None,
        },
    )
    .unwrap()
    .unwrap();
    for pic in pics(desk1) {
        assert!(matches!(
            answer(
                &cli,
                Request::Look {
                    image: pic.image,
                    version: 1,
                    at: Some(1_000),
                }
            ),
            Answer::Looked(_)
        ));
    }
    let v2: Vec<(&str, Vec<u8>)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            (
                n.as_str(),
                png_drawn(40, 30, move |_, _| [10 + i as u8 * 20, 40, 80]),
            )
        })
        .collect();
    assert!(matches!(
        answer(
            &cli,
            Request::Add {
                batch: batch(&v2),
                dry_run: false,
            }
        ),
        Answer::Added(_)
    ));

    // Clear the cache that `add`'s synchronous undescribed check wrote so the
    // pairs are unmeasured; short-lived CLI inbox must not recreate it or strand
    // `.claim` files.
    let diff_dir = scratch.0.join("differences");
    let _ = std::fs::remove_dir_all(&diff_dir);
    for _ in 0..3 {
        assert!(matches!(answer(&cli, Request::Inbox), Answer::Inbox(_)));
        assert!(claims_in(&diff_dir).is_empty());
        assert!(!diff_dir.exists());
    }

    // Serving process handles concurrent desk requests through its bounded worker cleanly.
    let serving = scratch.process().serving();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            let serving = serving.clone();
            scope.spawn(move || {
                let desk = inbox::desk(&serving, inbox::Asked::Project(None))
                    .unwrap()
                    .unwrap();
                assert!(desk.open.is_some());
            });
        }
    });
    let mut done = false;
    for _ in 0..100 {
        let desk = inbox::desk(&serving, inbox::Asked::Project(None))
            .unwrap()
            .unwrap();
        let pics = pics(desk);
        if pics.len() == names.len() && pics.iter().all(|p| p.said.is_some()) {
            done = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    serving.stop();
    assert!(done, "all pairs measured by serving worker");
    assert!(claims_in(&diff_dir).is_empty());
}

#[test]
fn resized_picture_is_undescribed_without_caching_a_pixel_diff() {
    let scratch = Scratch::new("resized-apart");
    let process = scratch.process();

    let Answer::Added(_) = answer(
        &process,
        Request::Add {
            batch: batch(&[
                ("wide.png", png_drawn(8, 4, |_, _| [100, 100, 100])),
                ("tall.png", png_drawn(4, 8, |_, _| [100, 100, 100])),
            ]),
            dry_run: false,
        },
    ) else {
        panic!("expected Added");
    };

    // Change only width on one picture and only height on the other.
    let Answer::Added(added) = answer(
        &process,
        Request::Add {
            batch: batch(&[
                ("wide.png", png_drawn(12, 4, |_, _| [100, 100, 100])),
                ("tall.png", png_drawn(4, 12, |_, _| [100, 100, 100])),
            ]),
            dry_run: false,
        },
    ) else {
        panic!("expected Added");
    };

    assert_eq!(added.undescribed, ["tall.png", "wide.png"]);
    assert!(
        !scratch.0.join("differences").exists(),
        "size mismatches must be decided from dimensions without caching a pixel diff"
    );
}

#[test]
fn aligned_redraw_checks_only_its_ancestor_and_the_version_last_looked_at() {
    let scratch = Scratch::new("aligned-redrawn");
    let process = scratch.process();

    let at = |commit: &str, ancestors: &[&str], shade: u8| {
        let mut batch = batch(&[("pic.png", png_drawn(4, 4, |_, _| [shade, shade, shade]))]);
        batch.commit = Some(commit.into());
        batch.ancestors = ancestors.iter().map(|one| (*one).into()).collect();
        batch
    };
    let add_at = |commit: &str, ancestors: &[&str], shade: u8, dry_run: bool| {
        let Answer::Added(added) = answer(
            &process,
            Request::Add {
                batch: at(commit, ancestors, shade),
                dry_run,
            },
        ) else {
            panic!("expected Added at {commit}");
        };
        added
    };

    let v1 = add_at("c1", &["c1"], 100, false);
    let _v2 = add_at("c2", &["c2", "c1"], 200, false);
    let v3 = add_at("c3", &["c3", "c2", "c1"], 100, false);
    assert_eq!(v3.images[0].version, 3);

    let desk = inbox::desk(
        &process,
        inbox::Asked::Batch {
            id: v1.batch,
            all: true,
            image: None,
        },
    )
    .unwrap()
    .unwrap();
    let image = pics(desk)[0].image;
    for at in [1_000, 4_000, 7_000] {
        assert!(matches!(
            answer(
                &process,
                Request::Look {
                    image,
                    version: 3,
                    at: Some(at),
                }
            ),
            Answer::Looked(_)
        ));
    }

    // A branch descending from c2 (v2, shade 200) redraws the picture within
    // VISIBLE of v3 (shade 100, last looked at): changed against c2, yet back
    // as the person agreed, so `aligned` stays empty.
    let reverted = add_at("c4", &["c4", "c2", "c1"], 110, true);
    assert_eq!(reverted.images[0].outcome, lightbox_core::Change::Changed);
    assert_eq!(reverted.images[0].against, Some(2));
    assert!(reverted.aligned.is_empty(), "{:?}", reverted.aligned);

    // A commit descending from c3 (v3, shade 100) redraws the picture back to
    // v2's shade 200: it differs from both its ancestor and what was looked at
    // (v3), even though an older version (v2) had those bytes.
    let changed = add_at("c5", &["c5", "c3", "c2", "c1"], 200, false);
    assert_eq!(changed.images[0].outcome, lightbox_core::Change::Changed);
    assert_eq!(changed.images[0].against, Some(3));
    assert_eq!(changed.aligned, ["pic.png"]);
}
