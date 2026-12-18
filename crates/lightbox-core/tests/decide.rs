//! What the core decides, at its public functions: each expected value
//! worked by hand.

use lightbox_core::difference::{Area, Difference, Pixels, measure};
use lightbox_core::thumbnail::Width;
use lightbox_core::{
    Answer, Change, Fault, Refusal, alternates, apart, change, dimensions, is_image, is_page,
    media_type, port, project,
};

#[test]
fn an_origin_s_project_drops_scheme_user_port_and_dot_git() {
    let one = Some(String::from("github.com/sunfmin/todo"));
    for origin in [
        "git@github.com:sunfmin/todo.git",
        "https://github.com/sunfmin/todo",
        "https://github.com/sunfmin/todo.git",
        "https://user:token@GitHub.com/sunfmin/todo/",
        "ssh://git@github.com:22/sunfmin/todo.git",
        "git://github.com/sunfmin/todo.git\n",
    ] {
        assert_eq!(project(origin), one, "{origin}");
    }
    assert_eq!(
        project("/srv/git/todo.git"),
        Some(String::from("/srv/git/todo"))
    );
    assert_eq!(
        project("file:///srv/git/todo"),
        Some(String::from("/srv/git/todo"))
    );
    let host = Some(String::from("git.example.test"));
    assert_eq!(project("ssh://git@Git.example.test:22"), host, "no path");
    assert_eq!(project("  "), None);
}

#[test]
fn a_new_version_only_when_the_content_differs_from_the_one_measured_against() {
    assert_eq!(change(None, 0, "aa", false, false), Some((Change::New, 1)));
    assert_eq!(
        change(Some((3, "aa")), 3, "aa", false, false),
        Some((Change::Unchanged, 3))
    );
    assert_eq!(
        change(Some((3, "aa")), 3, "bb", false, false),
        Some((Change::Changed, 4))
    );
    // Measured against an earlier version than the latest, another
    // branch's: unchanged is that version, and a change comes after the
    // latest.
    assert_eq!(
        change(Some((1, "aa")), 5, "aa", false, false),
        Some((Change::Unchanged, 1))
    );
    assert_eq!(
        change(Some((1, "aa")), 5, "bb", false, false),
        Some((Change::Changed, 6))
    );
    assert_eq!(change(Some((1, "aa")), i64::MAX, "bb", false, false), None);
}

#[test]
fn content_that_differs_from_the_one_measured_against_by_no_visible_pixel_is_unchanged() {
    // Kept as that version: later ones are measured against it again.
    assert_eq!(
        change(Some((3, "aa")), 7, "bb", false, true),
        Some((Change::Unchanged, 3))
    );
    assert_eq!(
        change(Some((3, "aa")), 7, "bb", true, true),
        Some((Change::Unchanged, 3))
    );
    // Nothing to measure a new image against.
    assert_eq!(change(None, 0, "bb", false, true), Some((Change::New, 1)));
}

#[test]
fn a_new_version_of_another_variant_set_is_a_clash_and_only_one_named_by_two_manifests() {
    let (a, b) = (r#"{"device":"a"}"#, r#"{"device":"b"}"#);
    assert!(apart(Some(a), Some(b)));
    assert!(!apart(Some(a), Some(a)));
    // A picture no manifest named, then or now, behaves as before.
    assert!(!apart(None, Some(a)) && !apart(Some(a), None) && !apart(None, None));
    assert_eq!(
        change(Some((3, "aa")), 3, "bb", true, false),
        Some((Change::Clash, 4))
    );
    // The same content is the same picture, whatever its manifest says.
    assert_eq!(
        change(Some((3, "aa")), 3, "aa", true, false),
        Some((Change::Unchanged, 3))
    );
    assert_eq!(change(None, 0, "aa", true, false), Some((Change::New, 1)));
}

#[test]
fn variant_sets_alternate_when_they_move_twice_not_once() {
    let sets = |sets: &[&str]| sets.iter().map(|set| set.to_string()).collect::<Vec<_>>();
    assert!(alternates(&sets(&["a", "b", "a"])));
    assert!(alternates(&sets(&["a", "a", "b", "b", "c"])));
    assert!(!alternates(&sets(&["a", "a", "b", "b"])));
    assert!(!alternates(&sets(&["a"])) && !alternates(&[]));
}

#[test]
fn an_image_is_known_by_its_extension_in_any_case() {
    for name in ["a.png", "b.JPG", "c.jpeg", "d.webp", "e.Gif", "dir.d/f.png"] {
        assert!(is_image(name), "{name}");
    }
    for name in ["a.txt", "png", "a.png.bak", "a.svg"] {
        assert!(!is_image(name), "{name}");
    }
}

#[test]
fn each_format_s_header_gives_its_width_and_height() {
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x01\x2c\0\0\0\xc8\x08\x06\0\0\0";
    assert_eq!(dimensions(png), Some((300, 200)));
    let gif = b"GIF89a\x2c\x01\xc8\x00\x00\x00";
    assert_eq!(dimensions(gif), Some((300, 200)));
    // An APP0 segment of 16 bytes, then a baseline frame header: height
    // 200, width 300.
    let mut jpeg = b"\xff\xd8\xff\xe0\x00\x10".to_vec();
    jpeg.extend([0; 14]);
    jpeg.extend(b"\xff\xc0\x00\x11\x08\x00\xc8\x01\x2c\x03");
    assert_eq!(dimensions(&jpeg), Some((300, 200)));
    // Markers that stand alone, without a length, before the frame header.
    let jpeg = b"\xff\xd8\xff\x01\xff\xd0\xff\xc0\x00\x11\x08\x00\xc8\x01\x2c\x03";
    assert_eq!(dimensions(jpeg), Some((300, 200)));
    // A fill byte before a marker.
    let jpeg = b"\xff\xd8\xff\xff\xc0\x00\x11\x08\x00\xc8\x01\x2c\x03";
    assert_eq!(dimensions(jpeg), Some((300, 200)));
    let riff = |chunk: &[u8], body: &[u8]| {
        let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
        bytes.extend(chunk);
        bytes.extend(body);
        bytes
    };
    // Lossy: a frame tag of 3 bytes, the start code, then 14 bits each.
    let lossy = riff(b"VP8 ", b"\0\0\0\0\0\0\0\x9d\x01\x2a\x2c\x01\xc8\x00");
    assert_eq!(dimensions(&lossy), Some((300, 200)));
    // Lossless: the signature 0x2f, then width-1 (299) and height-1 (199)
    // in 14 bits each: 299 | 199 << 14 = 0x0031c12b.
    let lossless = riff(b"VP8L", b"\0\0\0\0\x2f\x2b\xc1\x31\x00");
    assert_eq!(dimensions(&lossless), Some((300, 200)));
    // Extended: flags, then width-1 and height-1 in 24 bits each.
    let extended = riff(b"VP8X", b"\0\0\0\0\0\0\0\0\x2b\x01\x00\xc7\x00\x00");
    assert_eq!(dimensions(&extended), Some((300, 200)));
}

#[test]
fn a_header_cut_short_or_of_another_format_has_no_size() {
    assert_eq!(dimensions(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0"), None);
    assert_eq!(dimensions(b"\xff\xd8\xff\xe0\x00\x10"), None);
    // A frame header where a marker's 0xff is not; a WebP that begins with
    // a chunk of no size.
    let unmarked = b"\xff\xd8\x00\xc0\x00\x11\x08\x00\xc8\x01\x2c\x03";
    assert_eq!(dimensions(unmarked), None);
    assert_eq!(
        dimensions(b"RIFF\0\0\0\0WEBPEXIF\0\0\0\0\0\0\0\0\x2b\x01\x00\xc7\x00\x00"),
        None
    );
    assert_eq!(dimensions(b"<svg/>"), None);
    assert_eq!(dimensions(b""), None);
}

#[test]
fn a_zero_dimension_header_or_png_without_ihdr_has_no_size() {
    let png = |chunk: &[u8; 4], w: u32, h: u32| {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0d".to_vec();
        bytes.extend_from_slice(chunk);
        bytes.extend_from_slice(&w.to_be_bytes());
        bytes.extend_from_slice(&h.to_be_bytes());
        bytes
    };
    assert_eq!(dimensions(&png(b"IHDR", 0, 200)), None);
    assert_eq!(dimensions(&png(b"IHDR", 300, 0)), None);
    assert_eq!(dimensions(&png(b"IHDR", 0, 0)), None);
    // Non-IHDR first chunk is refused even when bytes 16..24 are non-zero.
    assert_eq!(dimensions(&png(b"tEXt", 300, 200)), None);
    assert_eq!(dimensions(&png(b"IDAT", 300, 200)), None);

    // GIF: 0 width or 0 height.
    assert_eq!(dimensions(b"GIF89a\x00\x00\xc8\x00\x00\x00"), None);
    assert_eq!(dimensions(b"GIF89a\x2c\x01\x00\x00\x00\x00"), None);
    assert_eq!(dimensions(b"GIF87a\x00\x00\x00\x00\x00\x00"), None);

    // JPEG SOF0: 0 width or 0 height (height at +3, width at +5).
    assert_eq!(
        dimensions(b"\xff\xd8\xff\xc0\x00\x11\x08\x00\x00\x01\x2c\x03"),
        None
    );
    assert_eq!(
        dimensions(b"\xff\xd8\xff\xc0\x00\x11\x08\x00\xc8\x00\x00\x03"),
        None
    );

    // WebP VP8 (lossy): 0 width or 0 height.
    let vp8 = |w: u16, h: u16| {
        let mut bytes = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9d\x01\x2a".to_vec();
        bytes.extend_from_slice(&w.to_le_bytes());
        bytes.extend_from_slice(&h.to_le_bytes());
        bytes
    };
    assert_eq!(dimensions(&vp8(0, 200)), None);
    assert_eq!(dimensions(&vp8(300, 0)), None);
    assert_eq!(dimensions(&vp8(0, 0)), None);
}

#[test]
fn jpeg_exif_orientation_swaps_dimensions_for_quarter_turns() {
    let app1 = |payload: &[u8]| -> Vec<u8> {
        let len = u16::try_from(payload.len() + 2).unwrap();
        [&[0xff, 0xe1][..], &len.to_be_bytes(), payload].concat()
    };
    let app1_exif = |little: bool, orientation: u16| -> Vec<u8> {
        let u16_b = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u32_b = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let mut payload = b"Exif\0\0".to_vec();
        payload.extend_from_slice(if little { b"II" } else { b"MM" });
        payload.extend_from_slice(&u16_b(42));
        payload.extend_from_slice(&u32_b(8));
        payload.extend_from_slice(&u16_b(2));
        // Unrelated Make tag (0x010f) before Orientation tag (0x0112).
        payload.extend_from_slice(&u16_b(0x010f));
        payload.extend_from_slice(&u16_b(2));
        payload.extend_from_slice(&u32_b(1));
        payload.extend_from_slice(&[0; 4]);
        payload.extend_from_slice(&u16_b(0x0112));
        payload.extend_from_slice(&u16_b(3));
        payload.extend_from_slice(&u32_b(1));
        payload.extend_from_slice(&u16_b(orientation));
        payload.extend_from_slice(&[0, 0]);
        app1(&payload)
    };

    // Raw SOF0: height 200 (0x00c8), width 300 (0x012c).
    let sof = b"\xff\xc0\x00\x11\x08\x00\xc8\x01\x2c\x03";
    for little in [true, false] {
        for orientation in 1u16..=8 {
            let jpeg = [&b"\xff\xd8"[..], &app1_exif(little, orientation), sof].concat();
            let expected = match orientation {
                5..=8 => Some((200, 300)),
                _ => Some((300, 200)),
            };
            assert_eq!(
                dimensions(&jpeg),
                expected,
                "little={little} orientation={orientation}"
            );
        }
    }

    // XMP APP1 before EXIF APP1 does not shadow EXIF orientation.
    let xmp = app1(b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>");
    let jpeg = [&b"\xff\xd8"[..], &xmp, &app1_exif(true, 6), sof].concat();
    assert_eq!(dimensions(&jpeg), Some((200, 300)));

    // Malformed EXIF APP1 (bad byte order, wrong TIFF magic, or no orientation
    // tag) falls back to raw SOF dimensions; a segment shorter than 2 bytes is invalid.
    for payload in [
        &b"Exif\0\0bad!"[..],
        &b"Exif\0\0II\x2b\x00\x08\x00\x00\x00"[..],
        &b"Exif\0\0II\x2a\x00\x08\x00\x00\x00\x00\x00"[..],
    ] {
        let jpeg = [&b"\xff\xd8"[..], &app1(payload), sof].concat();
        assert_eq!(dimensions(&jpeg), Some((300, 200)));
    }
    assert_eq!(dimensions(b"\xff\xd8\xff\xe0\x00\x01\xff\xc0"), None);

    // A SHORT entry of another tag (ImageWidth, 0x0100) whose value reads as a
    // quarter turn is not taken for the orientation that follows it.
    let mut payload = b"Exif\0\0II\x2a\x00\x08\x00\x00\x00\x02\x00".to_vec();
    payload.extend_from_slice(b"\x00\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00");
    payload.extend_from_slice(b"\x12\x01\x03\x00\x01\x00\x00\x00\x01\x00\x00\x00");
    let jpeg = [&b"\xff\xd8"[..], &app1(&payload), sof].concat();
    assert_eq!(dimensions(&jpeg), Some((300, 200)));

    // A segment of length 2, only its length, is empty, not malformed.
    let jpeg = [&b"\xff\xd8\xff\xe0\x00\x02"[..], sof].concat();
    assert_eq!(dimensions(&jpeg), Some((300, 200)));
}

#[test]
fn a_header_names_its_media_type() {
    assert_eq!(media_type(b"\x89PNG\r\n\x1a\n\0"), Some("image/png"));
    assert_eq!(media_type(b"GIF89a\x01"), Some("image/gif"));
    assert_eq!(media_type(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
    assert_eq!(media_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
    assert_eq!(media_type(b"<svg/>"), None);
}

#[test]
fn the_port_is_dev_port_base_plus_95_and_none_without_a_base() {
    assert_eq!(port(Some("20200")), Some(20295));
    assert_eq!(port(Some(" 8000\n")), Some(8095));
    assert_eq!(port(Some("65441")), None, "past the last port");
    assert_eq!(port(Some("x")), None);
    assert_eq!(port(None), None);
}

#[test]
fn a_browser_s_get_is_a_page_and_anything_else_a_command() {
    assert!(is_page(b"GET / HTTP/1.1\r\n"));
    assert!(is_page(b"GET /?batch=3&all=1 HTTP/1.1"));
    assert!(is_page(b"HEAD /blobs/ab HTTP/1.1"));
    assert!(!is_page(b"POST /doctor HTTP/1.1"));
    // A review the page submits is the pages', which a browser only speaks to.
    assert!(is_page(b"POST /api/submit HTTP/1.1"));
    assert!(is_page(b"POST /api/languages HTTP/1.1"));
    assert!(is_page(b"POST /api/display HTTP/1.1"));
    assert!(is_page(b"POST /api/look HTTP/1.1"));
    assert!(!is_page(b"POST /languages HTTP/1.1"));
    assert!(
        !is_page(b"POST /api/submitted HTTP/1.1"),
        "only the path itself"
    );
    assert!(!is_page(b"POST /submit HTTP/1.1"));
    assert!(!is_page(b"GET /healthz HTTP/1.1"));
    assert!(!is_page(b"GET /readyz HTTP/1.1"));
    assert!(!is_page(b"GE"));
}

#[test]
fn only_loopback_hosts_origins_and_expected_content_types_are_admitted() {
    use lightbox_core::view::{
        BodyKind, body_kind, command_accepts, is_cross_site, is_json, is_loopback_host,
        is_loopback_origin,
    };
    for host in [
        "127.0.0.1",
        "127.0.0.1:7878",
        "localhost",
        "LOCALHOST:8080",
        "[::1]",
        "[::1]:9000",
    ] {
        assert!(is_loopback_host(host), "should accept Host {host}");
    }
    for host in [
        "",
        "evil.example",
        "evil.example:7878",
        "localhost.evil.example",
        "127.0.0.1.evil.example",
        "evil.example@127.0.0.1",
        "127.0.0.1:",
        "127.0.0.1:0",
        "127.0.0.1:abc",
        "127.0.0.1:99999",
        "127.0.0.1:+80",
        "[::1]:",
        "[::1]:0",
        "[::1].evil.example",
        "0.0.0.0:7878",
    ] {
        assert!(!is_loopback_host(host), "should reject Host {host}");
    }
    for origin in [
        "http://127.0.0.1",
        "http://127.0.0.1:7878",
        "http://localhost:7878",
        "http://[::1]:7878",
        "https://localhost:7878",
    ] {
        assert!(is_loopback_origin(origin), "should accept Origin {origin}");
    }
    for origin in [
        "",
        "null",
        "http://evil.example",
        "https://evil.example:7878",
        "http://127.0.0.1:7878/path",
        "http://127.0.0.1/path",
        "file://",
    ] {
        assert!(!is_loopback_origin(origin), "should reject Origin {origin}");
    }
    assert!(is_cross_site("cross-site"));
    assert!(is_cross_site(" Cross-Site "));
    assert!(!is_cross_site("same-origin"));
    assert!(!is_cross_site("same-site"));
    assert!(!is_cross_site("none"));

    assert!(is_json("application/json"));
    assert!(is_json("Application/JSON; charset=utf-8"));
    assert!(!is_json("text/plain"));
    assert!(!is_json("application/x-www-form-urlencoded"));
    assert!(!is_json("multipart/form-data; boundary=abc"));

    assert_eq!(
        body_kind("application/json; charset=utf-8"),
        Some(BodyKind::Json)
    );
    assert_eq!(body_kind("application/x-ndjson"), Some(BodyKind::Ndjson));
    assert_eq!(
        body_kind("multipart/form-data; boundary=abc"),
        Some(BodyKind::Multipart)
    );
    assert_eq!(body_kind("text/plain"), None);
    assert_eq!(body_kind("application/x-www-form-urlencoded"), None);

    assert!(command_accepts("/feedback", BodyKind::Json));
    assert!(!command_accepts("/feedback", BodyKind::Multipart));
    assert!(!command_accepts("/feedback", BodyKind::Ndjson));
    assert!(command_accepts("/add", BodyKind::Multipart));
    assert!(command_accepts("/add", BodyKind::Json));
    assert!(command_accepts("/review", BodyKind::Multipart));
    assert!(command_accepts("/review", BodyKind::Json));
    assert!(command_accepts("/changes", BodyKind::Ndjson));
    assert!(command_accepts("/changes", BodyKind::Json));
    assert!(!command_accepts("/changes", BodyKind::Multipart));
}

#[test]
fn an_answer_exits_0_a_refusal_by_its_first_fault_and_the_runtime_s_1() {
    let serving = Answer::Serving {
        serving: String::from("http://127.0.0.1:7878"),
    };
    assert_eq!(serving.exit_code().get(), 0);
    // A usage refusal exits 2; one of what was given, 1.
    assert_eq!(
        Answer::usage(String::from("no command")).exit_code().get(),
        2
    );
    assert_eq!(Answer::no_server().exit_code().get(), 2);
    assert_eq!(
        Answer::refused(vec![Fault::no_images()]).exit_code().get(),
        1
    );
    // The first fault decides.
    let usage = Fault::new(
        Refusal::Usage,
        String::from("no command"),
        String::from("run lightbox --help"),
    );
    let first_usage = vec![usage.clone(), Fault::no_images()];
    assert_eq!(Answer::refused(first_usage).exit_code().get(), 2);
    let first_images = vec![Fault::no_images(), usage];
    assert_eq!(Answer::refused(first_images).exit_code().get(), 1);
    // A refusal naming no fault still exits as one.
    let unnamed = Answer::refused(Vec::new());
    assert_eq!(unnamed.exit_code().get(), 1);
    assert_eq!(agent_cli_runtime::Outcome::http_status(&unnamed), 500);
    // The runtime's refusal exits with the runtime's code, 1.
    let runtime = Answer::from(agent_cli_runtime::Refusal::BadListen {
        listen: String::from("nowhere"),
    });
    assert_eq!(runtime.exit_code().get(), 1);
}

#[test]
fn a_comment_is_on_the_image_only_on_its_pixels() {
    use lightbox_core::Geometry::{Point, Region};
    use lightbox_core::review::inside;
    assert!(inside(Point { x: 0, y: 0 }, 1, 1));
    assert!(inside(Point { x: 39, y: 29 }, 40, 30));
    assert!(!inside(Point { x: 40, y: 0 }, 40, 30));
    assert!(!inside(Point { x: 0, y: 30 }, 40, 30));
    let region = |x, width| Region {
        x,
        y: 0,
        width,
        height: 30,
    };
    assert!(inside(region(0, 40), 40, 30));
    assert!(!inside(region(1, 40), 40, 30));
    assert!(!inside(region(0, 0), 40, 30));
    let flat = Region {
        x: 0,
        y: 0,
        width: 40,
        height: 0,
    };
    assert!(!inside(flat, 40, 30), "a region of no rows is no pixel");
    let far = Region {
        x: u32::MAX,
        y: 0,
        width: u32::MAX,
        height: 1,
    };
    assert!(!inside(far, u32::MAX, 1), "no overflow past the edge");
}

#[test]
fn a_review_is_refused_for_each_thing_no_store_can_take() {
    use lightbox_core::review::faults;
    use lightbox_core::{Geometry, Judged, Remark, Review, Verdict};
    let remark = |text: &str| Remark {
        geometry: Geometry::Point { x: 1, y: 2 },
        text: text.to_owned(),
    };
    let judged = |image, verdict, comments| Judged {
        image,
        version: 1,
        verdict,
        comments,
    };
    let review = |summary: &str, images| Review {
        batch: None,
        summary: summary.to_owned(),
        images,
        texts: Vec::new(),
    };
    let fine = review("", vec![judged(1, Some(Verdict::Pass), vec![remark("ok")])]);
    assert_eq!(faults(&fine), []);
    assert_eq!(faults(&review("all good", vec![])), []);
    assert_eq!(faults(&review(" ", vec![])).len(), 1);
    let unfit = review(
        "",
        vec![
            judged(1, None, vec![remark("a"), remark("\n")]),
            judged(1, Some(Verdict::NeedsChange), vec![]),
            judged(2, None, vec![]),
        ],
    );
    let messages: Vec<String> = faults(&unfit).into_iter().map(|f| f.message).collect();
    assert_eq!(
        messages,
        [
            "a comment on image 1 version 1 has no text",
            "image 1 version 1 is judged twice",
            "image 2 version 1 has neither a verdict nor a comment",
        ]
    );
}

#[test]
fn a_timeout_is_a_whole_number_of_seconds_minutes_or_hours_never_zero() {
    use lightbox_core::seconds;
    assert_eq!(seconds("30m"), Some(1800));
    assert_eq!(seconds("1s"), Some(1));
    assert_eq!(seconds("2h"), Some(7200));
    for refused in [
        "",
        "m",
        "30",
        "0s",
        "-1s",
        "+1s",
        "1.5m",
        "1d",
        " 1s",
        "99999999999999999999s",
    ] {
        assert_eq!(seconds(refused), None, "{refused}");
    }
    assert_eq!(seconds(&format!("{}h", u64::MAX / 3600 + 1)), None);
}

#[test]
fn a_review_that_times_out_names_itself_and_exits_with_its_own_code() {
    let answer = Answer::timed_out(12, "30m");
    let Answer::Refused { error, faults } = &answer else {
        panic!("{answer:?}");
    };
    assert!(
        error.contains("review 12") && error.contains("30m"),
        "{error}"
    );
    assert_eq!(faults[0].code, Refusal::TimedOut);
    assert!(faults[0].fix.contains("lightbox feedback 12"), "{faults:?}");
    assert_eq!(answer.exit_code().get(), 3);
}

#[test]
fn a_runtime_refused_answer_keeps_its_exit_code_status_and_json_shape() {
    use agent_cli_runtime::{Outcome, Refusal, Refused};
    let refused = Refused::from(Refusal::BadRequest {
        message: String::from("bad cursor"),
    });
    let expected_exit = refused.exit_code();
    let expected_status = refused.http_status();
    let expected_json = serde_json::to_value(&refused).unwrap();
    let answer = Answer::from(refused);
    assert_eq!(Outcome::exit_code(&answer), expected_exit);
    assert_eq!(Outcome::http_status(&answer), expected_status);
    assert_eq!(serde_json::to_value(&answer).unwrap(), expected_json);
}

#[test]
fn a_review_goes_to_the_first_checkout_of_its_project_else_nowhere_with_why() {
    use lightbox_core::Delivery;
    use lightbox_core::delivery::{self, Checkout, Route, route};
    let checkout = |name: &str, origin: Option<&str>| Checkout {
        name: name.to_owned(),
        path: format!("/checkouts/{name}"),
        proving: None,
        origin: origin.map(str::to_owned),
    };
    let checkouts = [
        checkout("bare", None),
        checkout("other", Some("https://github.com/sunfmin/other")),
        checkout("todo", Some("git@github.com:sunfmin/todo.git")),
        checkout("todo-too", Some("https://github.com/sunfmin/todo")),
    ];
    let todo = Some("github.com/sunfmin/todo");
    let issue = Route::Issue {
        checkout: String::from("todo"),
    };
    assert_eq!(route(todo, false, true, &checkouts), issue);
    // One that only passes goes nowhere, but to an agent that waits.
    assert_eq!(route(todo, false, false, &checkouts), Route::Nothing);
    assert_eq!(route(todo, true, false, &checkouts), Route::Awaited);
    assert_eq!(route(todo, true, true, &checkouts), Route::Awaited);
    let Route::Undelivered { reason } =
        route(Some("github.com/sunfmin/gone"), false, true, &checkouts)
    else {
        panic!("no checkout is of it");
    };
    assert!(reason.contains("github.com/sunfmin/gone"), "{reason}");
    assert!(matches!(
        route(None, false, true, &checkouts),
        Route::Undelivered { .. }
    ));
    let text = delivery::issue(12, "github.com/sunfmin/todo").body;
    assert!(text.contains("`lightbox feedback 12`") && text.contains("`lightbox done <id>"));
    assert!(text.contains("`lightbox done --summary 12"), "{text}");

    let undelivered = Delivery::Undelivered {
        reason: String::from("why"),
    };
    assert_eq!(undelivered.parts(), ("undelivered", None, Some("why")));
    let delivered = Delivery::Delivered {
        issue: Some(String::from("todo#3")),
        joined: false,
    };
    let joined = Delivery::Delivered {
        issue: Some(String::from("todo#3")),
        joined: true,
    };
    assert_eq!(delivered.parts(), ("delivered", Some("todo#3"), None));
    assert_eq!(Delivery::Pending.parts(), ("pending", None, None));
    for (delivery, asked) in [
        (undelivered, true),
        (delivered, false),
        (joined, true),
        (Delivery::Pending, false),
        (Delivery::NothingToActOn, false),
    ] {
        let (state, issue, reason) = delivery.parts();
        let (issue, reason) = (issue.map(str::to_owned), reason.map(str::to_owned));
        let read = Delivery::of(state, issue, reason, asked);
        assert_eq!(read, Some(delivery));
    }
    assert_eq!(Delivery::of("lost", None, None, false), None);
}

#[test]
fn an_issue_add_answered_without_a_number_leaves_the_review_undelivered_quoting_it() {
    use lightbox_core::Delivery;
    use lightbox_core::delivery::added;
    let filed = added("todo", &serde_json::json!({"number": 7}), "{\"number\":7}");
    let issue = Some(String::from("todo#7"));
    assert_eq!(
        filed,
        Delivery::Delivered {
            issue,
            joined: false
        }
    );
    let said = "  {\"title\":\"t\"}\n";
    let Delivery::Undelivered { reason } = added("todo", &serde_json::json!({"title": "t"}), said)
    else {
        panic!("an answer without a number names no issue");
    };
    assert_eq!(
        reason,
        "`factorium issue add todo` answered no number: {\"title\":\"t\"}"
    );
}

#[test]
fn a_delivery_that_changed_answers_it_cannot_be_undone_and_why_and_one_that_did_not_no_undo() {
    use agent_cli_runtime::Undo;
    use lightbox_core::Delivery;
    use lightbox_core::delivery::Redelivered;
    let filed = Delivery::Delivered {
        issue: Some(String::from("todo#7")),
        joined: false,
    };
    let sent = Redelivered::of(3, filed.clone(), &Delivery::Pending);
    assert!(sent.changed);
    assert_eq!(sent.undo, Undo::Irreversible);
    let why = sent.irreversible.unwrap_or_default();
    assert!(why.contains("todo#7"), "{why}");
    let printed = serde_json::to_value(Redelivered::of(3, filed.clone(), &Delivery::Pending));
    let printed = printed.unwrap();
    assert!(
        printed["undo"].is_null() && printed.get("undo").is_some(),
        "{printed}"
    );
    // Only the store moved: still no command sets a delivery back.
    let reason = String::from("no checkout");
    let undelivered = Redelivered::of(3, Delivery::Undelivered { reason }, &Delivery::Pending);
    assert_eq!(undelivered.undo, Undo::Irreversible);
    let why = undelivered.irreversible.unwrap_or_default();
    assert!(why.contains("sets it back"), "{why}");
    // Already delivered: nothing changed, no undo printed.
    let again = Redelivered::of(3, filed.clone(), &filed);
    assert!(!again.changed);
    assert_eq!(
        (again.undo.clone(), again.irreversible.clone()),
        (Undo::Unchanged, None)
    );
    let printed = serde_json::to_value(&again).unwrap();
    assert_eq!(
        printed,
        serde_json::json!({"review": 3, "delivery": serde_json::to_value(&filed).unwrap(), "changed": false})
    );
}

#[test]
fn a_manifest_of_another_kind_or_with_a_blank_screen_is_faulted_once_each() {
    let manifest: lightbox_core::Manifest = serde_json::from_str(
        r#"{"kind": "x", "version": 2, "images": {"a.png": {"screen": " ", "state": "s"},
            "b.png": {"screen": "s", "state": "s", "variants": {"language": "ar"}}}}"#,
    )
    .unwrap();
    let faults = manifest.faults("m");
    let codes: Vec<Refusal> = faults.iter().map(|fault| fault.code).collect();
    assert_eq!(
        codes,
        [Refusal::BadManifest, Refusal::BadManifest],
        "{faults:?}"
    );
    assert!(faults[1].message.contains("a.png"));
}

#[test]
fn a_flow_file_of_another_kind_a_twice_named_flow_or_a_blank_step_is_faulted_once_each() {
    let flows: lightbox_core::FlowFile = serde_json::from_str(
        r#"{"kind": "x", "version": 2, "flows": [
            {"name": "a", "description": "d", "steps": [{"name": "s", "description": "d", "screen": "x", "state": "y"}]},
            {"name": "a", "description": "two\nlines", "steps": [{"name": "s", "description": "d", "screen": " ", "state": "y"}]}]}"#,
    )
    .unwrap();
    let faults = flows.faults("f");
    let codes: Vec<Refusal> = faults.iter().map(|fault| fault.code).collect();
    assert_eq!(codes, [Refusal::BadFlows; 4], "{faults:?}");
    assert_eq!(
        faults[0].message,
        "f is of the kind `x`, version 2: lightbox reads `lightbox.flows`, version 1"
    );
    let fine: lightbox_core::FlowFile = serde_json::from_str(
        r#"{"kind": "lightbox.flows", "version": 1, "flows": [{"name": "a", "description": "d", "steps": [{"name": "s", "description": "d", "screen": "x", "state": "y"}]}]}"#,
    )
    .unwrap();
    assert!(fine.faults("f").is_empty());
}

#[test]
fn a_flow_s_common_variant_is_the_one_most_steps_have_then_the_most_used_and_each_step_shows_it() {
    use lightbox_core::view::{Compared, Shown, Variant, Version, commons, shown};
    use std::collections::BTreeMap;
    let variant = |size: &str| Variant {
        variant: BTreeMap::from([(String::from("size"), String::from(size))]),
        shown: Shown {
            image: 1,
            path: format!("{size}.png"),
            compared: Compared {
                version: Version {
                    seq: 1,
                    sha256: String::new(),
                    width: 1,
                    height: 1,
                    scale: 1,
                    batch: 1,
                    created_at: 0,
                    previous: None,
                    verdict: None,
                    texts: Vec::new(),
                },
                baseline: None,
                difference: None,
            },
        },
    };
    let key = |size: &str| format!("{{\"size\":\"{size}\"}}");
    let (l, ax3) = (variant("l"), variant("ax3"));
    let common = |steps: &[Vec<Variant>], used: &BTreeMap<String, u32>| {
        let steps: Vec<&[Variant]> = steps.iter().map(Vec::as_slice).collect();
        commons(&steps, used, &[])
    };
    let size = |found: Vec<BTreeMap<String, String>>| {
        assert!(
            found.len() < 2,
            "no language chosen, one variant: {found:?}"
        );
        found.first().map(|found| found["size"].clone())
    };
    // `ax3`, though the project uses it most, is in fewer steps than `l`;
    // a step's two pictures in one variant count once.
    let steps = [
        vec![ax3.clone(), l.clone()],
        vec![l.clone(), l.clone()],
        vec![l.clone()],
        vec![ax3.clone()],
    ];
    let used = BTreeMap::from([(key("ax3"), 9), (key("l"), 1)]);
    let found = common(&steps, &used);
    assert_eq!(size(found.clone()), Some(String::from("l")));
    assert_eq!(shown(&steps[0], &found, &used, &[]), [1]);
    // A step without it shows its own representative.
    assert_eq!(shown(&steps[3], &found, &used, &[]), [0]);
    // Tied in a state, as common and as used: the first of them.
    assert_eq!(shown(&steps[1], &found, &used, &[]), [0]);
    let unused = BTreeMap::new();
    assert_eq!(shown(&steps[0], &[], &unused, &[]), [0]);
    // Tied in steps: the one used most, else the first met.
    let tied = [vec![ax3.clone()], vec![l.clone()]];
    assert_eq!(size(common(&tied, &used)), Some(String::from("ax3")));
    let first_l = [vec![l.clone()], vec![ax3.clone()]];
    assert_eq!(size(common(&first_l, &unused)), Some(String::from("l")));
    // A step's two pictures in one variant count once: tied in steps and
    // unused, the first met wins, not the one a step has twice.
    let twice = [vec![l.clone()], vec![ax3.clone(), ax3.clone()]];
    assert_eq!(size(common(&twice, &unused)), Some(String::from("l")));
    let empty: [Vec<Variant>; 1] = [Vec::new()];
    assert!(common(&empty, &used).is_empty());
}

/// Version `seq` of an image, made at `at`, measured against `previous`,
/// judged `verdict`.
fn version(
    seq: i64,
    at: i64,
    previous: Option<i64>,
    verdict: Option<lightbox_core::Verdict>,
) -> lightbox_core::view::Version {
    lightbox_core::view::Version {
        seq,
        sha256: format!("{seq}"),
        width: 1,
        height: 1,
        scale: 1,
        batch: seq,
        created_at: at,
        previous,
        verdict,
        texts: Vec::new(),
    }
}

#[test]
fn an_image_is_unjudged_since_the_first_version_after_the_latest_one_judged() {
    use lightbox_core::Verdict::{NeedsChange, Pass};
    use lightbox_core::view::unjudged;
    assert_eq!(unjudged(&[]), None);
    let never = [version(1, 10, None, None), version(2, 20, Some(1), None)];
    assert_eq!(unjudged(&never), Some(10));
    for verdict in [Pass, NeedsChange] {
        let judged = [never[0].clone(), version(2, 20, Some(1), Some(verdict))];
        assert_eq!(unjudged(&judged), None);
        let [first, second] = judged;
        let since = [
            first,
            second,
            version(3, 30, Some(2), None),
            version(4, 40, Some(3), None),
        ];
        assert_eq!(unjudged(&since), Some(30));
    }
}

#[test]
fn a_chosen_language_holds_its_narrower_ones_and_a_picture_in_none_chosen_folds() {
    use lightbox_core::language::{Languages, choice, folds, speaks};
    let texts = |texts: &[&str]| -> Vec<String> { texts.iter().map(|&text| text.into()).collect() };
    let rendered = |language: &str| {
        std::collections::BTreeMap::from([(String::from("language"), String::from(language))])
    };
    assert!(speaks(&rendered("zh-Hans"), "zh"));
    assert!(speaks(&rendered("zh-Hans"), "ZH-hans"));
    assert!(!speaks(&rendered("zh"), "zh-Hans"), "a wider one is not it");
    assert!(!speaks(&rendered("fil"), "fi"), "another language's tag");

    let chosen = texts(&["zh", "en"]);
    assert!(!folds(&rendered("zh-Hant"), &chosen));
    assert!(folds(&rendered("ar"), &chosen));
    assert!(!folds(&rendered("ar"), &[]), "none chosen: every language");
    let unnamed = std::collections::BTreeMap::new();
    assert!(!folds(&unnamed, &chosen), "a picture that names none");
    assert!(!speaks(&unnamed, "zh"), "nor is it in any one");

    assert_eq!(choice(texts(&["zh", "en", "ZH"])), Ok(chosen.clone()));
    for wrong in ["", "zh-", "zh Hans", "<b>"] {
        assert_eq!(choice(texts(&["en", wrong])), Err(String::from(wrong)));
    }
    let offered = Languages::new(chosen, &texts(&["zh-Hans", "en", "ar"])).offered;
    assert_eq!(offered, ["zh", "en", "ar", "zh-Hans"]);
    assert!(
        Languages::new(Vec::new(), &[]).is_empty(),
        "no picture names one"
    );
    assert!(!Languages::new(Vec::new(), &texts(&["ar"])).is_empty());
}

#[test]
fn a_state_shows_the_width_and_appearance_chosen_else_the_nearest_it_has() {
    use lightbox_core::Display;
    use lightbox_core::display::{Appearance, Width, beyond};
    let variant = |pairs: &[(&str, &str)]| -> std::collections::BTreeMap<String, String> {
        let owned = |&(name, value): &(&str, &str)| (name.to_owned(), value.to_owned());
        pairs.iter().map(owned).collect()
    };
    let drawn =
        |width: &str, appearance: &str| variant(&[("width", width), ("appearance", appearance)]);
    let chosen = Display::default();
    assert_eq!(
        (chosen.width, chosen.appearance),
        (Width::Wide, Appearance::Light)
    );
    let said = |variant| chosen.astray(&variant).said();
    assert_eq!(said(drawn("wide", "light")), None);
    assert_eq!(said(drawn("wide", "dark")).as_deref(), Some("dark"));
    assert_eq!(said(drawn("narrow", "light")).as_deref(), Some("narrow"));
    assert_eq!(
        said(drawn("narrow", "dark")).as_deref(),
        Some("narrow, dark")
    );
    assert_eq!(said(drawn("phone", "sepia")), None, "other values");
    assert_eq!(said(variant(&[])), None, "names neither");

    let shows = |display: Display, pictures: &[(Option<&str>, (&str, &str))]| -> Vec<bool> {
        let variants: Vec<_> = (pictures.iter())
            .map(|(state, (width, appearance))| (*state, drawn(width, appearance)))
            .collect();
        let pictures: Vec<_> = (variants.iter())
            .map(|(state, variant)| (*state, variant))
            .collect();
        display.shows(&pictures)
    };
    let pictures = [
        (Some("all"), ("narrow", "dark")),
        (Some("all"), ("narrow", "light")),
        (Some("all"), ("wide", "dark")),
        (Some("all"), ("wide", "light")),
        // With neither chosen together, the width is kept.
        (Some("split"), ("narrow", "light")),
        (Some("split"), ("wide", "dark")),
        (Some("split"), ("wide", "dark")),
        (Some("far"), ("narrow", "dark")),
        (None, ("narrow", "dark")),
    ];
    assert_eq!(
        shows(chosen, &pictures),
        [false, false, false, true, false, true, true, true, true]
    );
    let narrow = Display {
        width: Width::Narrow,
        ..chosen
    };
    assert_eq!(
        shows(narrow, &pictures),
        [false, true, false, false, true, false, false, true, true]
    );

    // What tells the pictures shown apart: neither of the two, but a value
    // there is no choosing.
    let mut large = drawn("wide", "dark");
    large.insert(String::from("text"), String::from("large"));
    assert_eq!(beyond(&large), ["large"]);
    assert_eq!(beyond(&drawn("phone", "dark")), ["phone"]);
    for width in Width::ALL {
        assert_eq!(Width::named(width.name()), Some(width));
    }
    for appearance in Appearance::ALL {
        assert_eq!(Appearance::named(appearance.name()), Some(appearance));
    }
}

#[test]
fn a_text_item_needs_a_one_line_title_and_an_ignore_a_note() {
    use lightbox_core::text::{faults, judged_faults};
    use lightbox_core::{Text, TextJudged, TextVerdict};
    let text = |title: &str| Text {
        worktree: String::from("/w"),
        origin: String::from("git@host:a/b.git"),
        branch: None,
        commit: None,
        submitter: String::from("trot"),
        title: title.to_owned(),
        body: String::new(),
        image: None,
    };
    assert_eq!(faults(&text("The export says how many meals it holds")), []);
    for refused in ["", "  ", "two\nlines", "a\r\nb"] {
        let codes: Vec<Refusal> = faults(&text(refused)).iter().map(|f| f.code).collect();
        assert_eq!(codes, [Refusal::BadText], "{refused:?}");
    }

    let judged = |text, verdict, note: &str| TextJudged {
        text,
        verdict,
        note: note.to_owned(),
    };
    let fine = [
        judged(1, TextVerdict::Accept, ""),
        judged(2, TextVerdict::Ignore, "not a promise"),
    ];
    assert_eq!(judged_faults(&fine), []);
    let unfit = [
        judged(1, TextVerdict::Ignore, " "),
        judged(1, TextVerdict::Accept, ""),
    ];
    let messages: Vec<String> = judged_faults(&unfit)
        .into_iter()
        .map(|f| f.message)
        .collect();
    assert_eq!(
        messages,
        ["text 1 is ignored with no note", "text 1 is judged twice"]
    );
}

#[test]
fn a_state_lies_on_the_first_flow_with_it_as_a_step_else_under_its_screen_s_first_step_else_on_its_screen_s_card()
 {
    use lightbox_core::card::{Home, home};
    use lightbox_core::{Flow, Step};
    let step = |screen: &str, state: &str| Step {
        name: state.into(),
        description: String::new(),
        screen: screen.into(),
        state: state.into(),
    };
    let flow = |steps: Vec<Step>| Flow {
        name: String::from("a flow"),
        description: String::new(),
        steps,
    };
    let flows = [
        flow(vec![
            step("home", "start"),
            step("search", "empty"),
            step("search", "results"),
        ]),
        flow(vec![step("search", "results"), step("settings", "default")]),
    ];
    assert_eq!(
        home(&flows, "search", "results"),
        Home::Step { flow: 0, step: 2 }
    );
    assert_eq!(
        home(&flows, "settings", "default"),
        Home::Step { flow: 1, step: 1 }
    );
    assert_eq!(
        home(&flows, "search", "error"),
        Home::Under { flow: 0, step: 1 }
    );
    assert_eq!(
        home(&flows, "settings", "dark"),
        Home::Under { flow: 1, step: 1 }
    );
    assert_eq!(home(&flows, "help", "faq"), Home::Screen);
    assert_eq!(home(&[], "home", "start"), Home::Screen);

    // What a picture is called: its flow's step, else its screen and state
    // in words, else its file.
    let mut flows = flows;
    flows[0].name = String::from("Find a song");
    flows[0].steps[2].name = String::from("See what matches");
    let title = |shows, path| lightbox_core::card::title(&flows, shows, path);
    for (shows, path, called) in [
        (
            Some(("search", "results")),
            "out/a.png",
            "Find a song, See what matches",
        ),
        (
            Some(("search", "no-query")),
            "out/b.png",
            "Search, No query",
        ),
        (Some(("help", "faq")), "out/c.png", "Help, Faq"),
        (None, "out/ja/d.png", "d.png"),
        (None, "e.png", "e.png"),
    ] {
        assert_eq!(title(shows, path), called);
    }
}

#[test]
fn a_state_s_slug_reads_as_words() {
    use lightbox_core::card::words;
    for (slug, said) in [
        ("no-query", "No query"),
        ("noQuery", "No query"),
        ("no_query", "No query"),
        ("signed-in.dark", "Signed in dark"),
        ("error", "Error"),
        ("step2-done", "Step2 done"),
        ("--edge--", "Edge"),
        ("", ""),
    ] {
        assert_eq!(words(slug), said, "{slug}");
    }
}

#[test]
fn a_path_is_under_a_directory_by_whole_parts_and_every_path_under_the_root() {
    use lightbox_core::deleted::under;
    assert!(under("out/mac/a.png", "out"));
    assert!(under("out/a.png", "out/a.png"));
    assert!(under("a.png", ""));
    assert!(!under("out-mac/a.png", "out"));
    assert!(!under("out/a.png", "out/mac"));
}

#[test]
fn the_steps_a_later_flow_file_lacks_are_deleted_together_and_kept_from_a_flow_that_stays() {
    use lightbox_core::deleted::{Moment, Run, flows, kept};
    use lightbox_core::{Flow, Step};
    let flow = |name: &str, states: &[&str]| Flow {
        name: name.into(),
        description: "d".into(),
        steps: (states.iter())
            .map(|&state| Step {
                name: state.into(),
                description: "d".into(),
                screen: "shop".into(),
                state: state.into(),
            })
            .collect(),
    };
    let run = |batch: i64, descends: &[i64], flows: &[Flow]| Run {
        moment: Moment {
            batch,
            commit: None,
            at: batch * 10,
        },
        directories: Vec::new(),
        descends: descends.to_vec(),
        flows: Some(flows.to_vec()),
    };
    let first = [
        flow("buy", &["cart", "gift", "pay"]),
        flow("old", &["cart"]),
    ];
    let first_run = run(1, &[], &first);

    // The second run's code comes after the first's: one entry holds both
    // steps of `buy` it lacks, another the whole of `old`.
    let deleted = flows(&[first_run.clone(), run(2, &[1], &[flow("buy", &["cart"])])]);
    let mut told: Vec<(Flow, bool, i64)> = (deleted.iter())
        .map(|entry| (entry.flow.clone(), entry.whole, entry.gone.dropped.batch))
        .collect();
    told.sort_by_key(|(_, whole, _)| *whole);
    assert_eq!(
        told,
        [
            (flow("buy", &["gift", "pay"]), false, 2),
            (flow("old", &["cart"]), true, 2)
        ]
    );
    assert_eq!(kept(first.to_vec(), &deleted), [flow("buy", &["cart"])]);
    // Declared with none but deleted steps, a flow goes too.
    assert_eq!(kept(vec![flow("buy", &["pay"])], &deleted), []);

    // A sibling's flow file, whose code does not come after the first's,
    // deletes nothing of it.
    let sibling = run(2, &[], &[flow("buy", &["cart"])]);
    assert_eq!(flows(&[first_run, sibling]), []);
}

#[test]
fn an_installed_agent_not_loaded_and_a_serve_that_names_no_release_are_each_found() {
    let mut agent = lightbox_core::agent::AgentReport {
        plist: "/agents/lightbox.plist".into(),
        installed: true,
        loaded: false,
        url: Some("http://127.0.0.1:8095".into()),
        answers: true,
        version: None,
        factorium: Some("/bin/factorium".into()),
    };
    let findings = agent.findings();
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(
        findings[0].finding,
        "the LaunchAgent /agents/lightbox.plist is installed but not loaded"
    );
    assert_eq!(findings[0].fix, "lightbox install");
    let outdated = "`serve` at http://127.0.0.1:8095 runs a release that names none, ";
    assert!(findings[1].finding.starts_with(outdated), "{findings:?}");
    agent.installed = false;
    assert_eq!(agent.findings(), [], "the person's choice");
}

#[test]
fn a_word_the_store_never_writes_reads_as_none() {
    use lightbox_core::{State, TextVerdict, Verdict};
    assert_eq!(Change::parse("New"), None);
    assert_eq!(Verdict::parse("passed"), None);
    assert_eq!(State::parse(""), None);
    assert_eq!(TextVerdict::parse("pass"), None);
}

#[test]
fn a_picture_scaled_down_keeps_its_ratio_and_is_never_enlarged() {
    let width = Width::asked("560").unwrap();
    assert_eq!(width.scaled((1200, 600)), Some((560, 280)));
    // 2622 × 560 / 1206 = 1217.5, rounded.
    assert_eq!(width.scaled((1206, 2622)), Some((560, 1218)));
    assert_eq!(width.scaled((20000, 1)), Some((560, 1)), "never no height");
    assert_eq!(width.scaled((560, 100)), None);
    assert_eq!(width.scaled((200, 100)), None);
    assert_eq!(Width::asked("561"), None);
    assert_eq!(Width::asked("wide"), None);
}

/// A picture `width` by `height` of one colour, its pixels RGBA.
fn plain(width: u32, height: u32) -> Vec<u8> {
    [200, 210, 220, 255].repeat((width * height) as usize)
}

/// Pixel `(x, y)` of `picture`, `width` wide, set to `rgba`.
fn painted(mut picture: Vec<u8>, width: u32, (x, y): (u32, u32), rgba: [u8; 4]) -> Vec<u8> {
    let at = ((y * width + x) * 4) as usize;
    picture[at..at + 4].copy_from_slice(&rgba);
    picture
}

#[test]
fn equal_pictures_but_for_one_faint_pixel_are_no_visible_change() {
    let before = Pixels::new((40, 30), plain(40, 30));
    // 24 of 255 off in one channel: no eye finds it.
    let after = Pixels::new(
        (40, 30),
        painted(plain(40, 30), 40, (7, 9), [224, 210, 220, 255]),
    );
    let difference = measure(&before, &after);
    assert_eq!(difference, Difference::Unseen);
    assert_eq!(difference.said((40, 30)), "No visible change");
    assert_eq!(difference.outline((40, 30)), None);
    assert_eq!(measure(&before, &before), Difference::Unseen);
}

#[test]
fn a_changed_corner_gives_its_box_and_share() {
    let (width, height) = (100, 50);
    let mut after = plain(width, height);
    // A 10 by 5 corner at the bottom right, its last pixel off in alpha alone.
    for y in 45..50 {
        for x in 90..100 {
            after = painted(after, width, (x, y), [0, 0, 0, 255]);
        }
    }
    after = painted(after, width, (99, 49), [200, 210, 220, 200]);
    let before = Pixels::new((width, height), plain(width, height));
    let difference = measure(&before, &Pixels::new((width, height), after));
    let corner = Area {
        x: 90,
        y: 45,
        width: 10,
        height: 5,
    };
    assert_eq!(
        difference,
        Difference::Seen {
            pixels: 50,
            area: corner
        }
    );
    // 50 of 5000 pixels.
    assert_eq!(difference.said((width, height)), "1.0% changed");
    assert_eq!(difference.outline((width, height)), Some(corner));
}

#[test]
fn a_share_is_said_to_a_tenth_of_a_percent_and_most_of_a_picture_is_not_outlined() {
    let seen = |pixels, area| Difference::Seen { pixels, area };
    let whole = Area {
        x: 0,
        y: 0,
        width: 100,
        height: 100,
    };
    let half = Area {
        x: 0,
        y: 0,
        width: 100,
        height: 50,
    };
    assert_eq!(seen(14, half).said((1206, 2622)), "Under 0.1% changed");
    assert_eq!(seen(280, half).said((100, 100)), "2.8% changed");
    assert_eq!(seen(3456, half).said((100, 100)), "34% changed");
    assert_eq!(seen(10000, whole).said((100, 100)), "100% changed");
    // Half of it is still outlined; past half it is most of it.
    assert_eq!(seen(10, half).outline((100, 100)), Some(half));
    assert_eq!(seen(10, whole).outline((100, 100)), None);
}

#[test]
fn a_picture_of_another_size_says_so_and_its_pixels_are_not_compared() {
    let before = Pixels::new((40, 30), plain(40, 30));
    let after = Pixels::new((30, 40), plain(30, 40));
    let difference = measure(&before, &after);
    assert_eq!(difference, Difference::Resized);
    assert_eq!(difference.said((30, 40)), "Changed size");
    assert_eq!(difference.outline((30, 40)), None);
}

/// Each image of the desk's tests, changed since the person looked at it.
fn changed() -> lightbox_core::desk::Stands {
    use lightbox_core::alignment::aligned;
    let one = lightbox_core::desk::Stand {
        alignment: aligned(Some(&looks(1, 1)), &[], true),
        ..Default::default()
    };
    (1..10).map(|image| (image, one)).collect()
}

/// A picture of `image` changed from version 1 to 2, `pixels` of it in
/// `area` differing visibly, in the variant `language`; or new, its first.
fn desk_shown(
    image: i64,
    change: Option<(u64, Area)>,
    language: &str,
) -> lightbox_core::view::Variant {
    use lightbox_core::view::{Compared, Shown, Variant, Version};
    let made = |seq: i64| Version {
        seq,
        sha256: format!("{image}-{seq}"),
        width: 100,
        height: 100,
        scale: 1,
        batch: seq,
        created_at: seq,
        previous: None,
        verdict: None,
        texts: Vec::new(),
    };
    let (baseline, difference) = match change {
        Some((pixels, area)) => (Some(made(1)), Some(Difference::Seen { pixels, area })),
        None => (None, None),
    };
    Variant {
        variant: std::collections::BTreeMap::from([(
            String::from("language"),
            String::from(language),
        )]),
        shown: Shown {
            image,
            path: format!("{language}/{image}.png"),
            compared: Compared {
                version: made(if change.is_some() { 2 } else { 1 }),
                baseline,
                difference,
            },
        },
    }
}

#[test]
fn a_card_on_the_desk_is_its_steps_states_and_pictures_told_apart_by_its_largest_change() {
    use lightbox_core::desk::{Telling, laid};
    use lightbox_core::view::{FlowShown, Gathers, Picture, ScreenState, StepShown};
    let small = Area {
        x: 10,
        y: 20,
        width: 5,
        height: 5,
    };
    let large = Area {
        x: 0,
        y: 50,
        width: 40,
        height: 40,
    };
    let state =
        |name: &str, variants: Vec<lightbox_core::view::Variant>, folded: Vec<usize>| ScreenState {
            state: name.to_owned(),
            representative: 1,
            beside: Vec::new(),
            folded,
            variants,
        };
    let step = |name: &str, picture: Picture, others: Vec<ScreenState>| StepShown {
        step: lightbox_core::Step {
            name: name.to_owned(),
            description: format!("{name}, described"),
            screen: String::from("s"),
            state: name.to_lowercase(),
        },
        picture,
        others,
    };
    let rendered = |rendered| Picture::Rendered { rendered };
    let card = Gathers::Flow {
        flow: FlowShown {
            name: String::from("Sign in"),
            description: String::from("A person signs in"),
            variant: None,
            beside: Vec::new(),
            steps: vec![
                step(
                    "Open",
                    rendered(state(
                        "open",
                        vec![desk_shown(1, None, "en"), desk_shown(2, None, "ja")],
                        Vec::new(),
                    )),
                    Vec::new(),
                ),
                step(
                    "Signed in",
                    rendered(state(
                        "signed-in",
                        vec![
                            desk_shown(3, Some((20, small)), "de"),
                            desk_shown(4, Some((20, small)), "en"),
                        ],
                        vec![0],
                    )),
                    vec![state(
                        "noAccount",
                        vec![
                            desk_shown(5, None, "de"),
                            desk_shown(6, Some((900, large)), "en"),
                        ],
                        Vec::new(),
                    )],
                ),
                step("Search", Picture::Gap, Vec::new()),
            ],
        },
    };
    let laid = laid(&card, lightbox_core::Display::default(), &changed());
    assert_eq!(laid.key, "flow:Sign in");
    let names: Vec<(Option<usize>, &str, usize)> = (laid.steps.iter())
        .map(|step| (step.number, step.name.as_str(), step.states.len()))
        .collect();
    // A step no test draws has no state.
    assert_eq!(
        names,
        [
            (Some(1), "Open", 1),
            (Some(2), "Signed in", 2),
            (Some(3), "Search", 0)
        ]
    );
    let signed_in = &laid.steps[1];
    // The representative first, the language not chosen folded.
    let first: Vec<&str> = (signed_in.states[0].pictures.iter())
        .map(|pic| pic.variant.as_str())
        .collect();
    assert_eq!(first, ["en"]);
    assert_eq!(signed_in.states[0].folded[0].variant, "de");
    assert_eq!(signed_in.states[1].state, "No account");
    assert_eq!(
        signed_in.states[1].pictures[0].said.as_deref(),
        Some("9.0% changed")
    );
    assert_eq!(signed_in.states[1].pictures[0].outline, Some(large));
    // Told apart by the state that changed most, around where.
    assert_eq!(
        laid.telling,
        Some(Telling {
            step: 1,
            state: 1,
            picture: 0,
            area: Some(large)
        })
    );
}

#[test]
fn a_batch_s_card_keeps_only_the_steps_it_drew_numbered_as_they_were() {
    use lightbox_core::desk::{Stand, Telling, laid, narrowed};
    use lightbox_core::view::{FlowShown, Gathers, Picture, ScreenState, StepShown};
    let area = Area {
        x: 1,
        y: 2,
        width: 3,
        height: 4,
    };
    let state = |name: &str, shown| ScreenState {
        state: name.to_owned(),
        representative: 0,
        beside: Vec::new(),
        folded: Vec::new(),
        variants: vec![shown],
    };
    let step = |name: &str, others| StepShown {
        step: lightbox_core::Step {
            name: name.to_owned(),
            description: String::new(),
            screen: String::from("s"),
            state: name.to_lowercase(),
        },
        picture: Picture::Gap,
        others,
    };
    let mut drawn = step("Open", Vec::new());
    drawn.picture = Picture::Rendered {
        rendered: state("open", desk_shown(1, None, "en")),
    };
    let refused = state("wrongPassword", desk_shown(2, Some((9, area)), "en"));
    let card = Gathers::Flow {
        flow: FlowShown {
            name: String::from("Sign in"),
            description: String::new(),
            variant: None,
            beside: Vec::new(),
            steps: vec![
                step("Welcome", Vec::new()),
                drawn,
                step("Signed in", vec![refused]),
            ],
        },
    };
    let did = |outcome| Stand {
        outcome: Some(outcome),
        ..Stand::default()
    };
    let stands = [(1, did(Change::New)), (2, did(Change::Changed))].into();
    let card = narrowed(laid(&card, lightbox_core::Display::default(), &stands));
    let steps: Vec<_> = (card.steps.iter())
        .map(|step| (step.number, step.name.as_str(), step.gap))
        .collect();
    assert_eq!(
        steps,
        [
            (Some(2), "Open", false),
            (Some(3), "Signed in, Wrong password", false)
        ]
    );
    // Told by what the batch changed, though never looked at.
    let telling = Telling {
        step: 1,
        state: 0,
        picture: 0,
        area: Some(area),
    };
    assert_eq!(card.telling, Some(telling));
    let pic = |step: usize| &card.steps[step].states[0].pictures[0];
    assert_eq!(pic(0).outcome, Some(Change::New));
    assert!(pic(1).said.is_some(), "how much it changed");
}

#[test]
fn a_card_lies_in_the_first_group_one_of_its_pictures_puts_it_in_and_is_told_by_that_picture() {
    use lightbox_core::alignment::{Alignment, Group, Level, Mark};
    use lightbox_core::desk::{Drawn, Placed, Telling, group, laid};
    use lightbox_core::view::{Directory, Gathers};
    let loose = Gathers::Directory {
        directory: Directory {
            directory: String::new(),
            images: vec![desk_shown(7, None, "en").shown],
        },
    };
    let card = laid(
        &loose,
        lightbox_core::Display::default(),
        &Default::default(),
    );
    assert_eq!(card.name, "(the repo's root)");
    assert_eq!(card.steps[0].name, "7.png");
    let pic = |level, mark, seen| {
        let mut pic = card.steps[0].states[0].pictures[0].clone();
        pic.alignment = Alignment {
            level,
            mark,
            ..Alignment::default()
        };
        pic.seen = seen;
        pic
    };
    let state = |pictures| Drawn {
        state: String::from("s"),
        only: None,
        pictures,
        folded: Vec::new(),
    };
    let step = |states: Vec<Drawn>| Placed {
        number: None,
        name: String::new(),
        description: String::new(),
        gap: states.is_empty(),
        states,
    };
    let told = |step, state, picture| {
        Some(Telling {
            step,
            state,
            picture,
            area: None,
        })
    };
    let never = || pic(Level::Never, None, None);
    let looked = || pic(Level::Looked, None, None);
    let commented = || pic(Level::Commented, None, None);
    let aligned = || pic(Level::Aligned, None, None);
    let acted = || pic(Level::Commented, Some(Mark::Acted), None);
    let changed = |seen| pic(Level::Looked, Some(Mark::Changed), Some(seen));
    let gap = || step(Vec::new());
    let one = |pic| step(vec![state(vec![pic])]);
    let mut undrawn = step(vec![state(vec![never()])]);
    undrawn.gap = true;
    for (steps, group_, telling) in [
        // Acted on before changed, in any state and beside the main picture.
        (
            vec![
                one(changed(9)),
                step(vec![state(vec![aligned()]), state(vec![never(), acted()])]),
            ],
            Group::Acted,
            told(1, 1, 1),
        ),
        // The largest change, of two as large the first.
        (
            vec![
                one(never()),
                one(changed(3)),
                one(changed(8)),
                one(changed(8)),
            ],
            Group::Changed,
            told(2, 0, 0),
        ),
        (
            vec![one(aligned()), one(looked()), one(never()), one(never())],
            Group::Never,
            told(2, 0, 0),
        ),
        // Never looked at counts only of a step's main picture.
        (
            vec![step(vec![
                state(vec![aligned(), never()]),
                state(vec![never()]),
            ])],
            Group::Aligned,
            told(0, 0, 0),
        ),
        (
            vec![one(aligned()), one(commented()), one(looked())],
            Group::Looked,
            told(1, 0, 0),
        ),
        // A step no test draws holds no card back, whatever lies under it.
        (vec![gap(), one(aligned())], Group::Aligned, told(1, 0, 0)),
        (vec![undrawn], Group::Looked, told(0, 0, 0)),
        (vec![gap()], Group::Looked, None),
    ] {
        assert_eq!(group(&steps), (group_, telling), "{group_:?}");
    }
}

#[test]
fn projects_are_called_by_their_repo_s_name_and_switched_by_what_their_list_begins_with() {
    use lightbox_core::alignment::Group;
    use lightbox_core::desk::{News, Switched, short, switched};
    assert_eq!(
        short(&[
            "github.com/a/app",
            "github.com/b/app",
            "gitlab.com/c/site",
            "bare"
        ]),
        ["a/app", "b/app", "site", "bare"]
    );
    let project = |name: &str, awaited, texts, group| Switched {
        project: lightbox_core::view::Project {
            id: 1,
            project: name.to_owned(),
        },
        name: name.to_owned(),
        news: News {
            awaited,
            texts,
            group,
            ..News::default()
        },
    };
    let order: Vec<String> = switched(vec![
        project("aligned", 0, 0, Group::Aligned),
        project("looked", 0, 0, Group::Looked),
        project("never", 0, 0, Group::Never),
        project("changed-b", 0, 0, Group::Changed),
        project("changed-a", 0, 0, Group::Changed),
        project("acted", 0, 0, Group::Acted),
        project("texts", 0, 1, Group::Aligned),
        project("awaited", 1, 0, Group::Aligned),
    ])
    .into_iter()
    .map(|one| one.name)
    .collect();
    assert_eq!(
        order,
        [
            "awaited",
            "texts",
            "acted",
            "changed-a",
            "changed-b",
            "never",
            "looked",
            "aligned"
        ]
    );
}

#[test]
fn a_state_s_pictures_follow_its_chosen_order_and_a_tie_in_change_tells_the_card_by_the_first() {
    use lightbox_core::desk::{Telling, laid};
    use lightbox_core::view::{FlowShown, Gathers, Picture, ScreenState, StepShown};
    let small = Area {
        x: 10,
        y: 20,
        width: 5,
        height: 5,
    };
    let state = |name: &str, variants, beside| ScreenState {
        state: name.to_owned(),
        representative: 0,
        beside,
        folded: Vec::new(),
        variants,
    };
    let step = |name: &str, state| StepShown {
        step: lightbox_core::Step {
            name: name.to_owned(),
            description: String::new(),
            screen: String::from("s"),
            state: name.to_lowercase(),
        },
        picture: Picture::Rendered { rendered: state },
        others: Vec::new(),
    };
    let card = Gathers::Flow {
        flow: FlowShown {
            name: String::from("Tie"),
            description: String::new(),
            variant: None,
            beside: Vec::new(),
            steps: vec![
                // Beside the representative, chosen out of their order.
                step(
                    "First",
                    state(
                        "first",
                        vec![
                            desk_shown(1, Some((20, small)), "de"),
                            desk_shown(2, None, "en"),
                            desk_shown(3, None, "ja"),
                        ],
                        vec![2, 1],
                    ),
                ),
                step(
                    "Second",
                    state(
                        "second",
                        vec![desk_shown(4, Some((20, small)), "de")],
                        Vec::new(),
                    ),
                ),
            ],
        },
    };
    let laid = laid(&card, lightbox_core::Display::default(), &changed());
    let order: Vec<&str> = (laid.steps[0].states[0].pictures.iter())
        .map(|pic| pic.variant.as_str())
        .collect();
    assert_eq!(order, ["de", "ja", "en"]);
    // Two changes as large: the first tells the card.
    assert_eq!(
        laid.telling,
        Some(Telling {
            step: 0,
            state: 0,
            picture: 0,
            area: Some(small)
        })
    );
}

#[test]
fn a_look_within_half_an_hour_of_the_one_last_counted_is_not_counted_but_moves_the_version() {
    use lightbox_core::alignment::looked;
    const MINUTE: i64 = 60;
    let first = looked(None, 7, 1, 1000);
    assert_eq!((first.image, first.version, first.count), (7, 1, 1));
    assert_eq!((first.counted_at, first.looked_at), (1000, 1000));
    // Ten minutes later, at a new version: that one is the last looked at.
    let ten = looked(Some(&first), 7, 2, 1000 + 10 * MINUTE);
    assert_eq!((ten.version, ten.count, ten.counted_at), (2, 1, 1000));
    assert_eq!(ten.looked_at, 1000 + 10 * MINUTE);
    // Half an hour runs from the one counted, not from the one that was not.
    let half = looked(Some(&ten), 7, 2, 1000 + 30 * MINUTE);
    assert_eq!(half.count, 1);
    let next = looked(Some(&half), 7, 2, 1000 + 31 * MINUTE);
    assert_eq!((next.count, next.counted_at), (2, 1000 + 31 * MINUTE));
    // A clock set back counts none, and loses no time.
    let back = looked(Some(&next), 7, 2, 0);
    assert_eq!((back.count, back.looked_at), (2, next.looked_at));
}

/// `count` looks at image 1, the last at `at`, at the version of id 1.
fn looks(count: u32, at: i64) -> lightbox_core::changed::Look {
    lightbox_core::changed::Look {
        image: 1,
        count,
        version: 1,
        counted_at: at,
        looked_at: at,
    }
}

#[test]
fn a_picture_is_aligned_from_its_third_look_until_it_changes_visibly() {
    use lightbox_core::alignment::{Level, Mark, aligned};
    let of = |count, changed| {
        let alignment = aligned(Some(&looks(count, 1000)), &[], changed);
        (alignment.level, alignment.mark, alignment.looks)
    };
    let never = aligned(None, &[], true);
    assert_eq!(
        (never.level, never.mark, never.looks),
        (Level::Never, None, 0)
    );
    assert_eq!(of(1, false), (Level::Looked, None, 1));
    assert_eq!(of(2, false), (Level::Looked, None, 2));
    assert_eq!(of(3, false), (Level::Aligned, None, 3));
    // Changed visibly since: looked at again, it is aligned again.
    assert_eq!(of(5, true), (Level::Looked, Some(Mark::Changed), 5));
    assert!(aligned(Some(&looks(5, 1000)), &[], true).lapsed);
    assert!(!aligned(Some(&looks(2, 1000)), &[], true).lapsed);
    assert_eq!(of(6, false), (Level::Aligned, None, 6));
}

#[test]
fn a_comment_holds_a_picture_until_its_change_lands_and_its_looks_count_from_there() {
    use lightbox_core::alignment::{Done, Level, Mark, Remark, aligned};
    let done = |landed| Remark {
        comment: true,
        done: Some(Done {
            at: 2000,
            looks: 5,
            landed,
        }),
    };
    let open = Remark {
        comment: true,
        done: None,
    };
    let of = |look: &lightbox_core::changed::Look, remarks: &[Remark], changed| {
        let alignment = aligned(Some(look), remarks, changed);
        (alignment.level, alignment.mark, alignment.comments)
    };
    let five = looks(5, 1000);
    assert_eq!(of(&five, &[open], false), (Level::Commented, None, 1));
    // Done, and its change not landed: commented still, whatever moved.
    assert_eq!(
        of(&five, &[done(false)], false),
        (Level::Commented, None, 1)
    );
    assert_eq!(
        of(&five, &[open], true),
        (Level::Commented, Some(Mark::Changed), 1)
    );
    // Landed: looked at again from 0, changed before the eye or not.
    for changed in [false, true] {
        assert_eq!(
            of(&five, &[done(true)], changed),
            (Level::Never, Some(Mark::Acted), 1)
        );
    }
    // Looked at once, and from there as any other.
    assert_eq!(
        of(&looks(6, 3000), &[done(true)], false),
        (Level::Looked, None, 1)
    );
    assert_eq!(
        of(&looks(8, 3000), &[done(true)], false),
        (Level::Aligned, None, 1)
    );
    // Looked at within half an hour of the look counted before: not counted,
    // and looked at all the same.
    let soon = lightbox_core::changed::Look {
        looked_at: 2100,
        ..five
    };
    assert_eq!(of(&soon, &[done(true)], false), (Level::Looked, None, 1));
    // Another not done holds it; a verdict alone is no comment.
    assert_eq!(
        of(&five, &[done(true), open], false),
        (Level::Commented, None, 2)
    );
    let verdict = Remark {
        comment: false,
        ..open
    };
    assert_eq!(of(&five, &[verdict], false), (Level::Commented, None, 0));
    // Commented on and never looked at, then acted on.
    let acted = aligned(None, &[done(true)], false);
    assert_eq!((acted.level, acted.mark), (Level::Never, Some(Mark::Acted)));
}

#[test]
fn a_version_is_compared_with_the_one_last_looked_at_and_differs_when_an_eye_sees_it() {
    use lightbox_core::alignment::{against, differs};
    use lightbox_core::difference::Difference;
    use lightbox_core::view::{Compared, Version};
    let version = |seq: i64| Version {
        seq,
        sha256: format!("{seq}"),
        width: 10,
        height: 10,
        scale: 1,
        batch: seq,
        created_at: seq,
        previous: (seq > 1).then_some(seq - 1),
        verdict: None,
        texts: Vec::new(),
    };
    assert_eq!(against(&version(4), Some(1)), Some(1));
    assert_eq!(against(&version(4), None), Some(3));
    // The one shown is the one last looked at: the one before it.
    assert_eq!(against(&version(4), Some(4)), Some(3));
    assert_eq!(against(&version(1), None), None);
    let compared = |baseline: Option<Version>, difference| {
        differs(&Compared {
            version: version(2),
            baseline,
            difference,
        })
    };
    assert!(compared(Some(version(1)), Some(Difference::Resized)));
    assert!(!compared(Some(version(1)), Some(Difference::Unseen)));
    // Not measured yet, it counts as changed; the same bytes never do.
    assert!(compared(Some(version(1)), None));
    assert!(!compared(Some(version(2)), None));
    assert!(!compared(None, None));
}

#[test]
fn what_changed_is_said_of_each_version_between_two_and_never_of_another_branch_s() {
    use lightbox_core::described::{Said, since};
    let version = |seq: i64, previous: Option<i64>, texts: &[&str]| lightbox_core::view::Version {
        seq,
        sha256: format!("{seq}"),
        width: 10,
        height: 10,
        scale: 1,
        batch: seq,
        created_at: seq,
        previous,
        verdict: None,
        texts: (texts.iter())
            .map(|text| Said {
                commit: String::from("c"),
                text: (*text).to_owned(),
            })
            .collect(),
    };
    // 3 is another branch's, made from 1 as 2 was.
    let versions = [
        version(1, None, &["first"]),
        version(2, Some(1), &["larger"]),
        version(3, Some(1), &["elsewhere"]),
        version(4, Some(2), &["red", "larger"]),
        version(5, Some(4), &["blue"]),
    ];
    assert_eq!(since(&versions, 5, 1), ["blue", "red", "larger"]);
    assert_eq!(since(&versions, 2, 1), ["larger"]);
    assert_eq!(since(&versions, 5, 3), ["blue"], "its own alone");
    // One said to be made from a later one, or from itself, leads nowhere.
    let astray = [
        version(2, Some(3), &["larger"]),
        version(3, Some(1), &["elsewhere"]),
        version(4, Some(4), &["red"]),
    ];
    assert_eq!(since(&astray, 2, 1), ["larger"]);
    assert_eq!(since(&astray, 4, 1), ["red"]);
}

#[test]
fn a_trailer_says_what_changed_only_when_it_names_a_picture_and_says_something() {
    use lightbox_core::described::Told;
    let told = Told::parse("c", " people/list : Larger: by half ").expect("a trailer");
    assert_eq!(
        (told.commit.as_str(), told.of.as_str(), told.text.as_str()),
        ("c", "people/list", "Larger: by half")
    );
    for nothing in [": Larger", "people/list:  ", " :  ", "people/list"] {
        assert_eq!(Told::parse("c", nothing), None, "{nothing:?}");
    }
}
